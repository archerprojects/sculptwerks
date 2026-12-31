//! SculptWerks — resolving the crossings, in rounds | v0.0.40 | Wednesday 2 December 2026
//!
//! Runs the cut and the judging as one step (production notes §4.5), over
//! the whole mesh or only given boxes; for a Boolean, the first round
//! judges by the operation ([`resolve_operands`]):
//!
//! 1. **Cut** every crossing in, exactly (`crate::cut`); a mesh
//!    with holes is refused.
//! 2. **Classify** the pieces by winding number and remove all but the
//!    outer skin, turning any of it that faces inward
//!    (`crate::classify`). Faces whose cut points rounded onto each other
//!    (fewer than three places left) go, as Weld would take them.
//! 3. **Check** each group of linked crossings on its own: every edge round
//!    it of two faces, no bowtie. A group that would not come out whole (as
//!    where the surface crosses itself in an X, two solid wedges meeting
//!    along a line) is left as it was, counted, and the round run again
//!    without it (per group, not the whole step). Only a face's edges at a
//!    point are checked there, so a face of four or more corners touching
//!    a group is read rightly. Every piece the mesh had must still be there
//!    (a piece wholly wound the wrong way is not solid), except as a
//!    Boolean's operation removes it; otherwise the step is refused with
//!    the reason and nothing changes.
//! 4. **Round** the kept new points to `f32` (the mesh's storage), then cut
//!    and classify again where rounding made new crossings: at most
//!    [`MAX_ROUNDS`] rounds in all.
//!    Crossings still left are counted.
//! 5. **Tidy:** Weld and Degenerate at their distances, only inside the
//!    boxes of the changed areas, for the short edges and
//!    slivers left where crossing points fell close to others; not next to
//!    a group left as it was (its sheets still cross, closer than the Weld
//!    Distance, and Weld would join them), and dropped if what it touched
//!    would not be whole or would cross itself.
//!
//! **Local** ([`resolve_operands_local`], 0.0.40): the mesh is only the
//! part of operand A near the cutters, with the cutters; its open edges
//! (where it was taken from the rest of A) are allowed, and the rays count
//! the rest of A ([`Local::far`]): in the first round always, in the later
//! rounds when the operation keeps it ([`Local::far_after`]).
//!
//! The result is one [`Edit`] for the undo history.

use crate::classify::{Far, Operands, classify_operands_with, classify_with};
use crate::cut::{Cut, cut_open};
use crate::{degenerate, weld};
use std::collections::BTreeSet;
use werks_geom::DVec3;
use werks_mesh::history::{Edit, History};
use werks_mesh::raw::RawMesh;

/// Why a result is refused when a piece would vanish whole.
pub const WHOLE_PIECE: &str = "Would Remove A Whole Piece: A Part Faces Inward";

/// Most rounds of cutting and classifying.
pub const MAX_ROUNDS: usize = 3;
/// Most times a round is run again leaving out groups that would not come
/// out whole.
const MAX_ATTEMPTS: usize = 8;
/// How far round the crossing lines the tidy reaches, in mm.
const TIDY_MARGIN: f64 = 0.01;

/// What [`resolve`] did.
#[derive(Debug, Default)]
pub struct Resolved {
    /// The edit.
    pub edit: Edit,
    /// Crossing pairs cut, in the first round.
    pub pairs: usize,
    /// Faces removed as inside the solid (pieces, counted as faces of the
    /// cut surface).
    pub removed: usize,
    /// Faces turned round (a Difference's cutter faces).
    pub turned: usize,
    /// Rounds of cutting and classifying.
    pub rounds: usize,
    /// Crossing pairs left after the last round.
    pub left: usize,
    /// Groups of crossings left uncut as not all of them were selected.
    pub groups_left: usize,
    /// Groups of crossings left as they were, as they could not come out
    /// whole (in the first round).
    pub groups_skipped: usize,
    /// Groups left as they were in the later rounds, made by rounding the
    /// cut points to `f32` (a Boolean's count).
    pub rounding_groups: usize,
    /// The tidy was left out, as it would have left the mesh not whole.
    pub tidy_dropped: bool,
}

/// The rest of operand A, outside the mesh resolved (0.0.40).
pub struct Local<'a> {
    /// Its crossings along a ray.
    pub far: &'a dyn Far,
    /// The operation keeps it (Union, Difference), so the later rounds
    /// count it too.
    pub far_after: bool,
}

/// Union-find with path halving.
struct Sets(Vec<u32>);

impl Sets {
    fn find(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let up = self.0[self.0[i as usize] as usize];
            self.0[i as usize] = up;
            i = up;
        }
        i
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b) as usize] = a.min(b);
        }
    }
}

/// The boxes round each connected run of the cut's crossing lines, widened
/// by `margin`; points from `base` on are the cut's.
fn line_boxes(c: &Cut, mesh: &RawMesh, base: usize, margin: f64) -> Vec<(DVec3, DVec3)> {
    let at = |v: u32| -> DVec3 {
        if (v as usize) < base {
            DVec3::from_array(mesh.positions()[v as usize].map(f64::from))
        } else {
            DVec3::from_array(c.exact[v as usize - base].to_f64())
        }
    };
    let mut ends: Vec<u32> = c.lines.iter().flatten().copied().collect();
    ends.sort_unstable();
    ends.dedup();
    let index = |v: u32| ends.binary_search(&v).unwrap_or(0) as u32;
    let mut sets = Sets((0..ends.len() as u32).collect());
    for l in &c.lines {
        sets.join(index(l[0]), index(l[1]));
    }
    let mut boxes: std::collections::BTreeMap<u32, (DVec3, DVec3)> = Default::default();
    for (i, &v) in ends.iter().enumerate() {
        let p = at(v);
        let e = boxes.entry(sets.find(i as u32)).or_insert((p, p));
        e.0 = e.0.min(p);
        e.1 = e.1.max(p);
    }
    boxes
        .into_values()
        .map(|(lo, hi)| (lo - DVec3::splat(margin), hi + DVec3::splat(margin)))
        .collect()
}

/// The mesh's places, edges and faces round each place, built once, so
/// many groups can be checked for wholeness without sorting the whole mesh
/// for each.
struct Whole<'m> {
    mesh: &'m RawMesh,
    place: Vec<u32>,
    /// Each point's position, as bits, with its place, sorted.
    by_pos: Vec<([u32; 3], u32)>,
    /// Each side by its two places (lower first), with its face, sorted.
    sides: Vec<(u64, u32)>,
    /// Each live face at each place it has, sorted.
    around: Vec<(u32, u32)>,
}

fn key(a: u32, b: u32) -> u64 {
    (u64::from(a.min(b)) << 32) | u64::from(a.max(b))
}

impl<'m> Whole<'m> {
    fn new(mesh: &'m RawMesh) -> Self {
        let (place, _) = mesh.coincident_groups();
        let mut by_pos: Vec<([u32; 3], u32)> = place
            .iter()
            .enumerate()
            .map(|(i, &g)| (mesh.positions()[i].map(f32::to_bits), g))
            .collect();
        by_pos.sort_unstable();
        let mut sides: Vec<(u64, u32)> = Vec::new();
        let mut around: Vec<(u32, u32)> = Vec::new();
        for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
            let c: Vec<u32> = mesh.face(f).iter().map(|&v| place[v as usize]).collect();
            for k in 0..c.len() {
                let (a, b) = (c[k], c[(k + 1) % c.len()]);
                if a != b {
                    sides.push((key(a, b), f as u32));
                }
                around.push((c[k], f as u32));
            }
        }
        sides.sort_unstable();
        around.sort_unstable();
        around.dedup();
        Self {
            mesh,
            place,
            by_pos,
            sides,
            around,
        }
    }

    /// Whether the mesh is whole round the places of `points`: every edge
    /// of the faces there has exactly two faces, and no place's faces fall
    /// into more than one fan. Returns the reason if not.
    fn round(&self, points: &[DVec3]) -> Result<(), &'static str> {
        let mut watched: Vec<u32> = points
            .iter()
            .filter_map(|p| {
                let k = [p.x as f32, p.y as f32, p.z as f32].map(f32::to_bits);
                let first = self.by_pos.partition_point(|x| x.0 < k);
                self.by_pos.get(first).filter(|x| x.0 == k).map(|x| x.1)
            })
            .collect();
        watched.sort_unstable();
        watched.dedup();
        let on = |a: u32, b: u32| {
            let k = key(a, b);
            let first = self.sides.partition_point(|s| s.0 < k);
            self.sides[first..]
                .iter()
                .take_while(move |s| s.0 == k)
                .count()
        };
        // The places joined to `g` by an edge of face `f`: its corners
        // either side of `g` (a face of four or more corners has others that
        // are no edge of `g`'s).
        let neighbours = |f: u32, g: u32| -> Vec<u32> {
            let c: Vec<u32> = self
                .mesh
                .face(f as usize)
                .iter()
                .map(|&v| self.place[v as usize])
                .collect();
            let n = c.len();
            (0..n)
                .filter(|&k| c[k] == g)
                .flat_map(|k| [c[(k + n - 1) % n], c[(k + 1) % n]])
                .filter(|&x| x != g)
                .collect()
        };
        for g in watched {
            let first = self.around.partition_point(|x| x.0 < g);
            let faces: Vec<u32> = self.around[first..]
                .iter()
                .take_while(|x| x.0 == g)
                .map(|x| x.1)
                .collect();
            if faces.is_empty() {
                continue;
            }
            let mut fans = Sets((0..faces.len() as u32).collect());
            for (i, &f) in faces.iter().enumerate() {
                for x in neighbours(f, g) {
                    match on(g, x) {
                        1 => return Err("Would Leave A Hole Where The Pieces Meet"),
                        2 => {}
                        _ => return Err("Would Leave Over-Shared Edges Where The Pieces Meet"),
                    }
                    for (j, &h) in faces.iter().enumerate() {
                        if h != f && neighbours(h, g).contains(&x) {
                            fans.join(i as u32, j as u32);
                        }
                    }
                }
            }
            let first = fans.find(0);
            if (0..faces.len() as u32).any(|i| fans.find(i) != first) {
                return Err("Would Leave A Bowtie Where The Pieces Meet");
            }
        }
        Ok(())
    }
}

/// The boxes round each group of the cut's crossing lines (joined at shared
/// points) that is not whole in `mesh`, the cut applied and judged; points
/// from `base` on are the cut's.
fn failing_groups(mesh: &RawMesh, c: &Cut, base: usize) -> Vec<(DVec3, DVec3)> {
    let at = |v: u32| -> DVec3 {
        if (v as usize) < base {
            DVec3::from_array(mesh.positions()[v as usize].map(f64::from))
        } else {
            DVec3::from_array(c.exact[v as usize - base].to_f32().map(f64::from))
        }
    };
    let mut ends: Vec<u32> = c.lines.iter().flatten().copied().collect();
    ends.sort_unstable();
    ends.dedup();
    let index = |v: u32| ends.binary_search(&v).unwrap_or(0) as u32;
    let mut sets = Sets((0..ends.len() as u32).collect());
    for l in &c.lines {
        sets.join(index(l[0]), index(l[1]));
    }
    let mut groups: std::collections::BTreeMap<u32, Vec<DVec3>> = Default::default();
    for (i, &v) in ends.iter().enumerate() {
        groups.entry(sets.find(i as u32)).or_default().push(at(v));
    }
    let whole = Whole::new(mesh);
    groups
        .into_values()
        .filter(|points| whole.round(points).is_err())
        .map(|points| {
            let lo = points.iter().fold(DVec3::splat(f64::MAX), |a, p| a.min(*p));
            let hi = points.iter().fold(DVec3::splat(f64::MIN), |a, p| a.max(*p));
            let slack = DVec3::splat(1e-6 * (1.0 + (hi - lo).length()));
            (lo - slack, hi + slack)
        })
        .collect()
}

/// Each face's piece (faces joined through shared edges, points at one
/// place as one), by a number standing for it.
fn shells(mesh: &RawMesh) -> Vec<u32> {
    let (place, _) = mesh.coincident_groups();
    let key = |a: u32, b: u32| (u64::from(a.min(b)) << 32) | u64::from(a.max(b));
    let mut sides: Vec<(u64, u32)> = Vec::new();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c: Vec<u32> = mesh.face(f).iter().map(|&v| place[v as usize]).collect();
        for k in 0..c.len() {
            sides.push((key(c[k], c[(k + 1) % c.len()]), f as u32));
        }
    }
    sides.sort_unstable();
    let mut sets = Sets((0..mesh.face_count() as u32).collect());
    for run in sides.chunk_by(|x, y| x.0 == y.0) {
        for s in &run[1..] {
            sets.join(run[0].1, s.1);
        }
    }
    (0..mesh.face_count() as u32)
        .map(|f| sets.find(f))
        .collect()
}

/// The one edit that takes `before` to `after` (an edited copy of it).
fn difference(before: &RawMesh, after: &RawMesh) -> Edit {
    let mut edit = Edit::default();
    for (i, (b, a)) in before.positions().iter().zip(after.positions()).enumerate() {
        if b != a {
            edit.moved.push((i as u32, *b, *a));
        }
    }
    edit.removed = (0..before.face_count())
        .filter(|&f| before.is_live(f) && !after.is_live(f))
        .map(|f| f as u32)
        .collect();
    edit.added_points = after.positions()[before.vertex_count()..].to_vec();
    edit.added_faces = (before.face_count()..after.face_count())
        .filter(|&f| after.is_live(f))
        .map(|f| after.face(f).to_vec())
        .collect();
    edit
}

/// Resolves `mesh`'s self-intersections: everywhere with `None`, else only
/// groups of crossings wholly inside the boxes of `regions`; the tidy
/// welds at `weld_distance` and clears slivers under
/// `degenerate_distance`. Refused, with the reason, when the mesh has
/// holes or the result would not be whole.
pub fn resolve(
    mesh: &RawMesh,
    regions: Option<&[(DVec3, DVec3)]>,
    weld_distance: f64,
    degenerate_distance: f64,
) -> Result<Resolved, &'static str> {
    run(
        mesh,
        regions,
        weld_distance,
        degenerate_distance,
        None,
        None,
    )
}

/// As [`resolve`] over the whole mesh, for a Boolean of `operands`
/// (production notes §4.5): the first round judges every piece by the
/// operation ([`classify_operands`]), and may remove whole pieces, as the
/// operation asks; the rounds after it resolve the result's own crossings
/// left by rounding, as [`resolve`] does.
pub fn resolve_operands(
    mesh: &RawMesh,
    operands: Operands<'_>,
    weld_distance: f64,
    degenerate_distance: f64,
) -> Result<Resolved, &'static str> {
    run(
        mesh,
        None,
        weld_distance,
        degenerate_distance,
        Some(operands),
        None,
    )
}

/// As [`resolve_operands`] for a part of operand A near the cutters, with
/// `local` the rest of A (see the module notes).
pub fn resolve_operands_local(
    mesh: &RawMesh,
    operands: Operands<'_>,
    weld_distance: f64,
    degenerate_distance: f64,
    local: &Local<'_>,
) -> Result<Resolved, &'static str> {
    run(
        mesh,
        None,
        weld_distance,
        degenerate_distance,
        Some(operands),
        Some(local),
    )
}

fn run(
    mesh: &RawMesh,
    regions: Option<&[(DVec3, DVec3)]>,
    weld_distance: f64,
    degenerate_distance: f64,
    operands: Option<Operands<'_>>,
    local: Option<&Local<'_>>,
) -> Result<Resolved, &'static str> {
    let open_ok = local.is_some();
    let cut_in =
        |m: &RawMesh,
         r: Option<&[(DVec3, DVec3)]>,
         k: &[(DVec3, DVec3)],
         s: Option<&[(DVec3, DVec3)]>| cut_open(m, r, k, s, None, open_ok);
    let mut work = mesh.clone();
    // What the pieces are measured against: the mesh, or for a Boolean the
    // result of its first round.
    let mut measured = mesh.clone();
    let mut out = Resolved::default();
    let mut boxes: Vec<(DVec3, DVec3)> = Vec::new();
    let mut within: Option<Vec<(DVec3, DVec3)>> = regions.map(<[_]>::to_vec);
    // Groups of crossings that cannot come out whole, left as they were.
    let mut skip: Vec<(DVec3, DVec3)> = Vec::new();
    // Where retries and later rounds look: the whole mesh at first.
    let mut search: Option<Vec<(DVec3, DVec3)>> = None;
    // The boxes of groups left as they were in the first round.
    let mut first_round_skips: Option<usize> = None;
    'rounds: for round in 0..MAX_ROUNDS {
        if round == 1 {
            first_round_skips = Some(skip.len());
        }
        let start = work.clone();
        let mut attempt = 0;
        loop {
            work = start.clone();
            // Retries and re-cuts search only round the groups at hand.
            // A Boolean's first round seeks only crossings between the
            // operands.
            let c = match operands.filter(|_| round == 0) {
                Some(o) => cut_open(
                    &work,
                    within.as_deref(),
                    &skip,
                    search.as_deref(),
                    Some(o.labels),
                    open_ok,
                ),
                None => cut_in(&work, within.as_deref(), &skip, search.as_deref()),
            }
            .map_err(|r| r.reason())?;
            if round == 0 {
                out.pairs = c.pairs;
                out.groups_left = c.groups_left;
                out.groups_skipped = c.groups_skipped;
            }
            let operation = operands.filter(|_| round == 0);
            if c.pairs == 0 && operation.is_none() {
                break 'rounds;
            }
            let (base, first) = (work.vertex_count(), work.face_count());
            let changed = line_boxes(&c, &work, base, TIDY_MARGIN + weld_distance);
            History::default().apply(&mut work, c.edit.clone());
            let far = match (local, operation) {
                (Some(l), Some(_)) => Some(l.far),
                (Some(l), None) if l.far_after => Some(l.far),
                _ => None,
            };
            let judged = match operation {
                Some(o) => classify_operands_with(
                    &work,
                    base,
                    &c.exact,
                    &c.lines,
                    &c.left_faces,
                    first,
                    &c.added_from,
                    o,
                    far,
                ),
                None => classify_with(
                    &work,
                    base,
                    &c.exact,
                    &c.lines,
                    &c.left_faces,
                    first,
                    &c.added_from,
                    far,
                ),
            };
            for &f in &judged.removed {
                work.set_removed(f as usize, true);
            }
            for &f in &judged.turned {
                let mut k = work.face(f as usize).to_vec();
                k.reverse();
                work.set_removed(f as usize, true);
                work.add_face(&k);
            }
            // Faces whose cut points rounded onto each other, fewer than
            // three places left: slivers of no area, which go as Weld would
            // take them (else each makes its edges look shared three times).
            let (place, _) = work.coincident_groups();
            for f in first..work.face_count() {
                if work.is_live(f) {
                    let mut c: Vec<u32> = work.face(f).iter().map(|&v| place[v as usize]).collect();
                    c.sort_unstable();
                    c.dedup();
                    if c.len() < 3 {
                        work.set_removed(f, true);
                    }
                }
            }
            // Every piece the mesh had keeps some of its faces: a piece
            // wholly wound the wrong way is not solid (a Boolean's first
            // round may remove whole pieces, as its operation asks).
            let mut origin: Vec<u32> = (0..first as u32).collect();
            origin.extend(c.added_from.iter().copied());
            for &f in &judged.turned {
                origin.push(origin[f as usize]);
            }
            let shell = shells(&start);
            let had: BTreeSet<u32> = (0..first)
                .filter(|&f| start.is_live(f))
                .map(|f| shell[f])
                .collect();
            let has: BTreeSet<u32> = (0..work.face_count())
                .filter(|&f| work.is_live(f))
                .map(|f| shell[origin[f] as usize])
                .collect();
            if has.len() < had.len() && operation.is_none() {
                if round == 0 {
                    return Err(WHOLE_PIECE);
                }
                work = start;
                break 'rounds;
            }
            // Each group of crossings on its own: those that would not come
            // out whole are left as they were, and the round run again.
            let failed = failing_groups(&work, &c, base);
            if !failed.is_empty() {
                attempt += 1;
                if attempt > MAX_ATTEMPTS {
                    work = start;
                    break 'rounds;
                }
                skip.extend(failed);
                search = Some(changed);
                continue;
            }
            out.rounds += 1;
            out.removed += judged.removed.len();
            out.turned += judged.turned.len();
            if operation.is_some() {
                measured = work.clone();
                if c.pairs == 0 {
                    break 'rounds;
                }
            }
            boxes.extend(changed);
            within = Some(boxes.clone());
            search = Some(boxes.clone());
            if round + 1 == MAX_ROUNDS {
                out.left = cut_in(&work, Some(&boxes), &skip, Some(&boxes)).map_or(0, |c| c.pairs);
            }
            break;
        }
    }
    // The tidy: not next to a group left as it was (its sheets still cross,
    // and Weld would join them), and kept only if what it touched is whole.
    let meets =
        |a: &(DVec3, DVec3), b: &(DVec3, DVec3)| a.0.cmple(b.1).all() && b.0.cmple(a.1).all();
    let tidy: Vec<(DVec3, DVec3)> = boxes
        .iter()
        .filter(|b| !skip.iter().any(|s| meets(b, s)))
        .copied()
        .collect();
    if !tidy.is_empty() {
        let mut tidied = work.clone();
        let e = weld::weld(&tidied, weld_distance, Some(&tidy));
        History::default().apply(&mut tidied, e);
        let (e, _) = degenerate::degenerate(&tidied, degenerate_distance, Some(&tidy));
        History::default().apply(&mut tidied, e);
        let touched: Vec<DVec3> = tidied
            .positions()
            .iter()
            .map(|p| DVec3::from_array(p.map(f64::from)))
            .filter(|q| {
                tidy.iter()
                    .any(|(lo, hi)| q.cmpge(*lo).all() && q.cmple(*hi).all())
            })
            .collect();
        // Kept only if whole and crossing nothing: Weld moves points, which
        // can push a face through a near one.
        let crosses =
            cut_in(&tidied, Some(&tidy), &skip, Some(&tidy)).map_or(true, |c| c.pairs > 0);
        if Whole::new(&tidied).round(&touched).is_ok() && !crosses {
            work = tidied;
        } else {
            out.tidy_dropped = true;
        }
    }
    // A Boolean counts every crossing left round its cut lines, those of
    // groups left as they were in any round included (an operand's own
    // crossings elsewhere are not the Boolean's).
    if operands.is_some() {
        out.left = if boxes.is_empty() {
            0
        } else {
            cut_in(&work, None, &[], Some(&boxes)).map_or(0, |c| c.pairs)
        };
        out.rounding_groups = skip.len() - first_round_skips.unwrap_or(skip.len());
    }
    // The tidy can cancel a scrap left back to back; still every piece the
    // mesh had must be there, traced through its own points.
    let shell = shells(&measured);
    let mut point_shell = vec![u32::MAX; measured.vertex_count()];
    for f in (0..measured.face_count()).filter(|&f| measured.is_live(f)) {
        for &v in measured.face(f) {
            point_shell[v as usize] = shell[f];
        }
    }
    let had: BTreeSet<u32> = point_shell
        .iter()
        .copied()
        .filter(|&s| s != u32::MAX)
        .collect();
    let has: BTreeSet<u32> = (0..work.face_count())
        .filter(|&f| work.is_live(f))
        .flat_map(|f| work.face(f).to_vec())
        .filter_map(|v| point_shell.get(v as usize).copied())
        .filter(|&s| s != u32::MAX)
        .collect();
    if has.len() < had.len() {
        return Err(WHOLE_PIECE);
    }
    out.edit = difference(mesh, &work);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testcheck::{faults, volume};

    /// Two boxes of `size`, the second shifted by `shift`, in one mesh, as
    /// triangles.
    fn two_boxes(size: f32, shift: [f32; 3]) -> RawMesh {
        let one = werks_mesh::test_meshes::quad_box(size);
        let mut m = RawMesh::new("two boxes");
        for s in [[0.0; 3], shift] {
            let base = m.vertex_count() as u32;
            for p in one.positions() {
                m.add_vertex([p[0] + s[0], p[1] + s[1], p[2] + s[2]]);
            }
            for f in 0..one.face_count() {
                let c: Vec<u32> = one.face(f).iter().map(|&v| v + base).collect();
                m.add_face(&[c[0], c[1], c[2]]);
                m.add_face(&[c[0], c[2], c[3]]);
            }
        }
        m
    }

    #[test]
    fn two_overlapping_boxes_become_one_solid() {
        let mut m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        assert!(faults(&m)[0] > 0);
        let original = m.clone();
        let done = resolve(&m, None, 0.001, 0.0001).unwrap();
        assert!(done.pairs > 0 && done.removed > 0, "{done:?}");
        assert_eq!(done.left, 0);
        let mut h = History::default();
        h.apply(&mut m, done.edit);
        assert_eq!(faults(&m), [0; 5]);
        // 1000 + 1000 − 125 mm³, exactly: every point is on the half-mm grid.
        assert_eq!(volume(&m), 1875.0);
        assert!(h.undo(&mut m));
        assert_eq!(m, original);
    }

    #[test]
    fn cut_points_take_their_boxes_weights() {
        let mut m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let first = m.insert_vertex_group(9, "first".into());
        let second = m.insert_vertex_group(9, "second".into());
        let half = m.vertex_count() / 2;
        for p in 0..m.vertex_count() {
            let (g, w) = if p < half {
                (first, 1.0)
            } else {
                (second, 0.5)
            };
            m.set_weight(g, p, Some(w));
        }
        let before = m.vertex_count();
        let done = resolve(&m, None, 0.001, 0.0001).unwrap();
        History::default().apply(&mut m, done.edit);
        assert!(m.vertex_count() > before, "the cut adds points");
        // Every point the result uses is in a box's group, at that box's
        // weight: weights blended from equal corners stay as they were.
        for p in m.packed_points() {
            let w = |g: usize| m.vertex_groups()[g].weight(p as usize);
            assert!(w(first).is_some() || w(second).is_some(), "point {p}");
            assert!(w(first).is_none_or(|w| (w - 1.0).abs() < 1e-6));
            assert!(w(second).is_none_or(|w| (w - 0.5).abs() < 1e-6));
        }
    }

    #[test]
    fn an_inside_out_box_overlapping_another_must_be_oriented_first() {
        // The second box wound inward: inside it the winding is −1, so it is
        // not solid, and Resolve alone cuts it away from the first (875 mm³
        // left). Turned outward again, the two join (1875 mm³).
        let mut m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let half = m.face_count() / 2;
        for f in half..m.face_count() {
            let mut c = m.face(f).to_vec();
            c.reverse();
            m.set_removed(f, true);
            m.add_face(&c);
        }
        let mut alone = m.clone();
        let done = resolve(&alone, None, 0.001, 0.0001).unwrap();
        History::default().apply(&mut alone, done.edit);
        assert_eq!(volume(&alone), 875.0);
        for f in 2 * half..m.face_count() {
            let mut c = m.face(f).to_vec();
            c.reverse();
            m.set_removed(f, true);
            m.add_face(&c);
        }
        let done = resolve(&m, None, 0.001, 0.0001).unwrap();
        History::default().apply(&mut m, done.edit);
        assert_eq!(faults(&m), [0; 5]);
        assert_eq!(volume(&m), 1875.0);
    }

    #[test]
    fn a_piece_with_nothing_solid_is_refused_not_emptied() {
        // An octahedron whose top is pulled through its bottom to one side:
        // nowhere is it wound outward, so nothing of it is solid. Resolve
        // must not delete it all.
        let mut m = RawMesh::new("octahedron");
        for p in [
            [0.75, 0.25, -2.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
        ] {
            m.add_vertex(p);
        }
        for f in [
            [0, 1, 2],
            [0, 2, 3],
            [0, 3, 4],
            [0, 4, 1],
            [5, 2, 1],
            [5, 3, 2],
            [5, 4, 3],
            [5, 1, 4],
        ] {
            m.add_face(&f);
        }
        assert!(faults(&m)[0] > 0);
        assert!(resolve(&m, None, 0.001, 0.0001).is_err());
    }

    #[test]
    fn a_cavity_that_crosses_nothing_is_left_and_holes_are_refused() {
        let mut m = werks_mesh::test_meshes::quad_box(20.0);
        let inner = werks_mesh::test_meshes::quad_box(10.0);
        let base = m.vertex_count() as u32;
        for p in inner.positions() {
            m.add_vertex([p[0], p[1], p[2] + 5.0]);
        }
        for f in 0..inner.face_count() {
            let mut c: Vec<u32> = inner.face(f).iter().map(|&v| v + base).collect();
            c.reverse();
            m.add_face(&c);
        }
        assert!(resolve(&m, None, 0.001, 0.0001).unwrap().edit.is_empty());
        let mut open = two_boxes(10.0, [5.0, 5.0, 5.0]);
        open.set_removed(0, true);
        assert_eq!(
            resolve(&open, None, 0.001, 0.0001).unwrap_err(),
            "Not A Closed Solid: The Mesh Has Holes"
        );
    }

    #[test]
    fn a_selection_short_of_the_crossings_changes_nothing() {
        let m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        // A box round one corner of the crossing lines only.
        let part = (DVec3::new(4.0, 4.0, 4.0), DVec3::new(6.0, 6.0, 6.0));
        let done = resolve(&m, Some(&[part]), 0.001, 0.0001).unwrap();
        assert!(done.edit.is_empty(), "{done:?}");
        assert_eq!(done.groups_left, 1);
    }
}
