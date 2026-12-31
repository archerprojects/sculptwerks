//! SculptWerks — inside and outside after the cut | v0.0.40 | Wednesday 2 December 2026
//!
//! The second stage of the Boolean (production notes §4.5):
//! once every crossing is cut in ([`crate::cut`]), the surface falls into
//! pieces along the crossing lines, and each piece next to one is kept or
//! removed by the winding numbers either side of it.
//!
//! * **Pieces:** faces joined through edges of exactly two faces that are
//!   not crossing lines. A piece with no crossing line on it is not judged
//!   and stays: a separate inner shell that crosses nothing may be an
//!   intended cavity. For a Boolean ([`classify_operands`]) every piece is
//!   judged, and faces join a piece only within their operand.
//! * **Winding numbers:** behind a piece is always one more than in front
//!   (crossing a face against its normal enters it), so each piece needs
//!   one: the winding in front. It is read at a point just in front of the
//!   piece's largest triangle, as the signed count of crossings along a ray
//!   (+1 leaving through a face, −1 entering), through the BVH (each
//!   operand's faces apart, so faces of two operands lying on each other
//!   are each counted), and trusted
//!   only when three rays in different directions agree, the point behind
//!   reads one more, and no other surface lies near (well clear of the
//!   rounding of the mesh's `f32` points). Pieces too small or too close to
//!   others to read so are reached instead across the crossing lines:
//!   round a line of two sheets the four faces lie in a fixed order, and
//!   crossing each changes the winding by exactly one, its sign set by the
//!   way the face runs along the line, so one known face fixes the other
//!   three (as Zhou, Grinspun, Zorin and Jacobson's mesh arrangements,
//!   SIGGRAPH 2016, label cells). A piece reached by neither keeps its own
//!   best reading.
//! * **Kept:** solid is where the winding number is 1 or more. A piece is
//!   kept when the outside (0) is in front of it and so the solid (1)
//!   behind: the outer skin of the solid. Overlapping parts join; sheets
//!   buried in the solid (solid both sides) and the thin pockets of a flap
//!   folded back over the surface (wound −1, so not solid either side) go.
//!   (The non-zero rule would keep those pockets as solid, meeting the
//!   surface four faces to an edge.) For a Boolean, a winding number in
//!   each operand and the operation decide ([`classify_operands`]).
//! * A piece with a face in a group of crossings left uncut
//!   ([`crate::cut::Cut::left_faces`]) is not judged: it stays whole.
//!
//! **A far part** ([`Far`], 0.0.40): for the local Boolean the mesh is
//! only the part of A near the cutters with the cutters; the rest of A
//! lies outside it, unchanged, and each ray's crossings with it are added
//! to operand 0's count (and to the nearest surface it meets).
//!
//! Points the cut added are told apart by number, not by where they were
//! rounded to, so two crossing points rounding to one place stay two.

use crate::boolean::Operation;
use crate::exact::P3;
use std::collections::{BTreeSet, HashMap};
use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_mesh::raw::RawMesh;

/// The rest of a mesh outside the part being judged: each ray's signed
/// crossings with it (+1 leaving through a face, −1 entering) and how far
/// off the first of them is.
pub trait Far: Sync {
    /// The signed crossings along the ray from `origin` along `dir`, and
    /// the distance to the first.
    fn count(&self, origin: DVec3, dir: DVec3) -> (i64, f64);
}

/// What [`classify`] decided.
#[derive(Debug, Default)]
pub struct Classified {
    /// Faces to remove.
    pub removed: Vec<u32>,
    /// Faces to turn round: kept, but facing inward. None without
    /// operands, since the winding behind a face is always one more than in
    /// front; in a Boolean, the pieces with the result in front of them.
    pub turned: Vec<u32>,
    /// Pieces judged (with a crossing line on them).
    pub judged: usize,
    /// Pieces removed.
    pub removed_pieces: usize,
    /// Pieces not judged as they touch crossings left uncut.
    pub left_pieces: usize,
}

/// A winding number in each operand (A, B); B's stays 0 outside a
/// Boolean.
type W = [i64; 2];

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

/// Ray directions for the winding numbers: none along an axis or a
/// diagonal, so grazing the edges of square-built parts is rare.
const RAYS: [[f64; 3]; 3] = [
    [0.267_261, 0.534_522, 0.801_784],
    [-0.627_315, 0.501_852, 0.595_449],
    [0.301_511, -0.904_534, 0.301_511],
];

/// Judges the pieces of `mesh`, a mesh with a cut applied: points from
/// `base` on are the cut's, exactly `exact`; faces from `first_added` on
/// are the cut's, each from the face in `added_from`; `lines` are the
/// crossing lines; `left_faces` the faces of crossings left uncut.
pub fn classify(
    mesh: &RawMesh,
    base: usize,
    exact: &[P3],
    lines: &[[u32; 2]],
    left_faces: &[u32],
    first_added: usize,
    added_from: &[u32],
) -> Classified {
    classify_with(
        mesh,
        base,
        exact,
        lines,
        left_faces,
        first_added,
        added_from,
        None,
    )
}

/// As [`classify`], with `far` the rest of the mesh outside it (0.0.40).
#[allow(clippy::too_many_arguments)]
pub fn classify_with(
    mesh: &RawMesh,
    base: usize,
    exact: &[P3],
    lines: &[[u32; 2]],
    left_faces: &[u32],
    first_added: usize,
    added_from: &[u32],
    far: Option<&dyn Far>,
) -> Classified {
    judge(
        mesh,
        base,
        exact,
        lines,
        left_faces,
        first_added,
        added_from,
        None,
        far,
    )
}

/// The operands of a Boolean: each face's operand before the cut (0 for A,
/// 1 for B), and the operation.
#[derive(Debug, Clone, Copy)]
pub struct Operands<'a> {
    /// Each face's operand, for the faces before the cut.
    pub labels: &'a [u8],
    /// What is kept.
    pub operation: Operation,
}

/// As [`classify`], for a Boolean of the operands `operands` (production
/// notes §4.5, the operation step). Every piece is judged, crossed or not,
/// and the winding numbers are read in each operand apart. A piece stays
/// where the result differs in front of it and behind it: as it is when
/// the result lies behind, turned round when it lies in front (B's pieces
/// inside A in a Difference). Where a piece of B lies on a face of A
/// (coplanar), A's face alone is kept, so a shared face comes out once.
#[allow(clippy::too_many_arguments)]
pub fn classify_operands(
    mesh: &RawMesh,
    base: usize,
    exact: &[P3],
    lines: &[[u32; 2]],
    left_faces: &[u32],
    first_added: usize,
    added_from: &[u32],
    operands: Operands<'_>,
) -> Classified {
    classify_operands_with(
        mesh,
        base,
        exact,
        lines,
        left_faces,
        first_added,
        added_from,
        operands,
        None,
    )
}

/// As [`classify_operands`], with `far` the rest of operand 0 outside the
/// mesh (0.0.40).
#[allow(clippy::too_many_arguments)]
pub fn classify_operands_with(
    mesh: &RawMesh,
    base: usize,
    exact: &[P3],
    lines: &[[u32; 2]],
    left_faces: &[u32],
    first_added: usize,
    added_from: &[u32],
    operands: Operands<'_>,
    far: Option<&dyn Far>,
) -> Classified {
    judge(
        mesh,
        base,
        exact,
        lines,
        left_faces,
        first_added,
        added_from,
        Some(operands),
        far,
    )
}

#[allow(clippy::too_many_arguments)]
fn judge(
    mesh: &RawMesh,
    base: usize,
    exact: &[P3],
    lines: &[[u32; 2]],
    left_faces: &[u32],
    first_added: usize,
    added_from: &[u32],
    operands: Option<Operands<'_>>,
    far: Option<&dyn Far>,
) -> Classified {
    // Each face's operand: 0 throughout without operands.
    let label = |f: u32| -> usize {
        let Some(o) = operands else {
            return 0;
        };
        let origin = if (f as usize) >= first_added {
            added_from
                .get(f as usize - first_added)
                .copied()
                .unwrap_or(f)
        } else {
            f
        };
        usize::from(o.labels.get(origin as usize).copied().unwrap_or(0).min(1))
    };
    let (place, places) = mesh.coincident_groups();
    let node = |v: u32| -> u32 {
        if (v as usize) < base {
            place[v as usize]
        } else {
            (places + v as usize - base) as u32
        }
    };
    let key = |a: u32, b: u32| (u64::from(a.min(b)) << 32) | u64::from(a.max(b));
    let pos = |v: u32| -> DVec3 {
        if (v as usize) < base {
            DVec3::from_array(mesh.positions()[v as usize].map(f64::from))
        } else {
            DVec3::from_array(exact[v as usize - base].to_f64())
        }
    };
    let live: Vec<u32> = (0..mesh.face_count() as u32)
        .filter(|&f| mesh.is_live(f as usize))
        .collect();
    let crossing: BTreeSet<u64> = lines.iter().map(|l| key(node(l[0]), node(l[1]))).collect();

    // Pieces: joined through two-face edges that are not crossing lines.
    let mut sides: Vec<(u64, u32)> = Vec::new();
    for &f in &live {
        let c = mesh.face(f as usize);
        for k in 0..c.len() {
            let (a, b) = (node(c[k]), node(c[(k + 1) % c.len()]));
            if a != b {
                sides.push((key(a, b), f));
            }
        }
    }
    sides.sort_unstable();
    let mut sets = Sets((0..mesh.face_count() as u32).collect());
    let mut judged_face = vec![false; mesh.face_count()];
    for run in sides.chunk_by(|x, y| x.0 == y.0) {
        if crossing.contains(&run[0].0) {
            for s in run {
                judged_face[s.1 as usize] = true;
            }
        } else if let [x, y] = run
            && label(x.1) == label(y.1)
        {
            sets.join(x.1, y.1);
        }
    }
    // The faces on each crossing line, for carrying winding numbers across.
    let line_edges: Vec<(u64, Vec<u32>)> = sides
        .chunk_by(|x, y| x.0 == y.0)
        .filter(|run| crossing.contains(&run[0].0))
        .map(|run| (run[0].0, run.iter().map(|s| s.1).collect()))
        .collect();
    drop(sides);
    let left: BTreeSet<u32> = left_faces.iter().copied().collect();
    let tainted = |f: u32| {
        let origin = if (f as usize) >= first_added {
            added_from
                .get(f as usize - first_added)
                .copied()
                .unwrap_or(f)
        } else {
            f
        };
        left.contains(&origin)
    };

    // Each piece's faces.
    let mut pieces: HashMap<u32, Vec<u32>> = HashMap::new();
    for &f in &live {
        pieces.entry(sets.find(f)).or_default().push(f);
    }

    // The display triangles, for the rays: each operand's apart, so that
    // faces of A and B lying on each other are each crossed and counted (a
    // ray goes on from just past each hit, which would step over the
    // second of two faces in one place).
    let points: Vec<[f32; 3]> = mesh.positions().to_vec();
    let mut tris: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
    let mut tri_piece: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
    for &f in &live {
        let c = mesh.face(f as usize);
        let k = label(f);
        for i in 1..c.len() - 1 {
            tris[k].extend([c[0], c[i], c[i + 1]]);
            tri_piece[k].push(sets.find(f));
        }
    }
    let bvh = [0, 1].map(|k| TriangleBvh::build(&points, &tris[k]));
    let size = mesh.bounds().map_or(1.0, |(l, h)| {
        (DVec3::from_array(h.map(f64::from)) - DVec3::from_array(l.map(f64::from))).length()
    });
    let step = (size * 1e-9).max(1e-12);
    // A ray's winding count in each operand from `x` along `d`, and how far
    // off the first surface of another piece than `own` it meets is.
    let ray = |x: DVec3, d: DVec3, own: u32| -> (W, f64) {
        let (mut w, mut first) = ([0i64; 2], f64::INFINITY);
        for k in 0..2 {
            if tris[k].is_empty() {
                continue;
            }
            let mut origin = x;
            for _ in 0..100_000 {
                let Some(hit) = bvh[k].ray_cast(&points, &tris[k], origin, d) else {
                    break;
                };
                if tri_piece[k][hit.triangle as usize] != own {
                    first = first.min((hit.point - x).length());
                }
                let t = hit.triangle as usize * 3;
                let [a, b, c] = [tris[k][t], tris[k][t + 1], tris[k][t + 2]]
                    .map(|v| DVec3::from_array(points[v as usize].map(f64::from)));
                let n = (b - a).cross(c - a);
                w[k] += if n.dot(d) > 0.0 {
                    1
                } else if n.dot(d) < 0.0 {
                    -1
                } else {
                    0
                };
                origin = hit.point + d * step;
            }
        }
        if let Some(f) = far {
            let (c, at) = f.count(x, d);
            w[0] += c;
            first = first.min(at);
        }
        (w, first)
    };
    // How far the first surface must be for a reading to be trusted: well
    // clear of the rounding of the mesh's `f32` points.
    let clear = size * 1e-5;

    // The pieces to judge, and each one's winding in front: sampled where
    // the reading can be trusted (the three rays agree, behind is front + 1,
    // no other surface near), else carried across the crossing lines.
    let mut judged: Vec<u32> = Vec::new();
    let mut guess: HashMap<u32, W> = HashMap::new();
    // Behind each piece as read, for a Boolean's coplanar faces.
    let mut guess_behind: HashMap<u32, W> = HashMap::new();
    let mut front: HashMap<u32, W> = HashMap::new();
    let mut own: HashMap<u32, usize> = HashMap::new();
    let mut out = Classified::default();
    let mut roots: Vec<u32> = pieces.keys().copied().collect();
    roots.sort_unstable();
    for root in roots {
        let faces = &pieces[&root];
        if operands.is_none() && !faces.iter().any(|&f| judged_face[f as usize]) {
            continue;
        }
        if faces.iter().any(|&f| tainted(f)) {
            out.left_pieces += 1;
            continue;
        }
        judged.push(root);
        own.insert(root, label(root));
        // The largest triangle, and points just either side of its middle.
        let mut best: Option<(f64, DVec3, DVec3, f64)> = None;
        for &f in faces {
            let c = mesh.face(f as usize);
            for i in 1..c.len() - 1 {
                let (a, b, d) = (pos(c[0]), pos(c[i]), pos(c[i + 1]));
                let n = (b - a).cross(d - a);
                let area = n.length() / 2.0;
                if best.as_ref().is_none_or(|x| area > x.0) && area > 0.0 {
                    let perimeter = (b - a).length() + (d - b).length() + (a - d).length();
                    best = Some((
                        area,
                        (a + b + d) / 3.0,
                        n.normalize(),
                        2.0 * area / perimeter,
                    ));
                }
            }
        }
        let Some((_, middle, n, inradius)) = best else {
            continue;
        };
        let eps = (0.05 * inradius).max(step * 10.0);
        let reads = |x: DVec3| RAYS.map(|d| ray(x, DVec3::from_array(d), root));
        let (f, b) = (reads(middle + n * eps), reads(middle - n * eps));
        // The middle reading of the three, in each operand.
        let middle_of = |r: &[(W, f64); 3]| {
            [0, 1].map(|k| {
                let mut v: Vec<i64> = r.iter().map(|x| x.0[k]).collect();
                v.sort_unstable();
                v[1]
            })
        };
        guess.insert(root, middle_of(&f));
        guess_behind.insert(root, middle_of(&b));
        let agree = |r: &[(W, f64); 3]| r.iter().all(|x| x.0 == r[0].0);
        let mut one_more = f[0].0;
        one_more[label(root)] += 1;
        let near = f
            .iter()
            .chain(&b)
            .map(|r| r.1)
            .fold(f64::INFINITY, f64::min);
        if agree(&f) && agree(&b) && b[0].0 == one_more && near > clear.max(2.0 * eps) {
            front.insert(root, f[0].0);
        }
    }

    // Round each crossing line of two sheets the four faces lie in a fixed
    // order; crossing a face turning one way about the line changes the
    // winding by −1 if the face runs along the line that way, else +1. So
    // one known face fixes the other three.
    struct Around {
        /// Each face's piece and the region in front of it (0..4).
        faces: Vec<(u32, usize)>,
        /// Each region's winding less region 0's, in each operand.
        offset: [W; 4],
    }
    let mut arounds: Vec<Around> = Vec::new();
    for (k, faces) in &line_edges {
        if faces.len() != 4 {
            continue;
        }
        let (na, nb) = ((*k >> 32) as u32, *k as u32);
        let mut items: Vec<(f64, bool, u32)> = Vec::new();
        let step_of = |along: bool, f: u32| {
            let mut s = [0i64; 2];
            s[label(f)] = if along { -1 } else { 1 };
            s
        };
        let mut ends: Option<(DVec3, DVec3)> = None;
        for &f in faces {
            let c = mesh.face(f as usize);
            if c.len() != 3 {
                break;
            }
            let g: Vec<u32> = c.iter().map(|&v| node(v)).collect();
            let (Some(ia), Some(ib)) = (
                g.iter().position(|&x| x == na),
                g.iter().position(|&x| x == nb),
            ) else {
                break;
            };
            let along = (ia + 1) % 3 == ib;
            let x = c[3 - ia - ib];
            let (pa, pb) = *ends.get_or_insert((pos(c[ia]), pos(c[ib])));
            let d = (pb - pa).normalize();
            let e1 = d.any_orthonormal_vector();
            let e2 = d.cross(e1);
            let r = pos(x) - pa;
            items.push((r.dot(e2).atan2(r.dot(e1)), along, f));
        }
        if items.len() != 4 {
            continue;
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut offset = [[0i64; 2]; 4];
        let mut fronts = Vec::new();
        for i in 0..4 {
            let delta = step_of(items[i].1, items[i].2);
            if i > 0 {
                offset[i] = [0, 1].map(|k| offset[i - 1][k] + delta[k]);
            }
            // Region i lies after face i; region i − 1 before it.
            let (before, after) = ((i + 3) % 4, i);
            let face_front = if items[i].1 { after } else { before };
            fronts.push((sets.find(items[i].2), face_front));
        }
        // Region 0 comes after face 0, so face 0's step is the way round
        // from region 3: check the four steps close up.
        let delta0 = step_of(items[0].1, items[0].2);
        if [0, 1].iter().any(|&k| offset[3][k] + delta0[k] != 0) {
            continue;
        }
        arounds.push(Around {
            faces: fronts,
            offset,
        });
    }
    let mut conflicts: BTreeSet<u32> = BTreeSet::new();
    for _ in 0..1000 {
        let mut changed = false;
        for a in &arounds {
            let Some(base) = a
                .faces
                .iter()
                .find_map(|&(p, r)| front.get(&p).map(|w| [0, 1].map(|k| w[k] - a.offset[r][k])))
            else {
                continue;
            };
            for &(p, r) in &a.faces {
                let w = [0, 1].map(|k| base[k] + a.offset[r][k]);
                match front.get(&p) {
                    None => {
                        front.insert(p, w);
                        changed = true;
                    }
                    Some(&known) if known != w => {
                        conflicts.insert(p);
                    }
                    _ => {}
                }
            }
        }
        if !changed {
            break;
        }
    }

    // Kept: the pieces with outside (0) in front and so solid (1) behind;
    // for a Boolean, where the operation's result differs either side.
    for root in judged {
        out.judged += 1;
        let Some(o) = operands else {
            let w = front
                .get(&root)
                .or(guess.get(&root))
                .copied()
                .unwrap_or([0; 2]);
            if w[0] != 0 {
                out.removed_pieces += 1;
                out.removed.extend(pieces[&root].iter().copied());
            }
            continue;
        };
        let k = own[&root];
        let read_front = guess.get(&root).copied().unwrap_or([0; 2]);
        let read_behind = guess_behind.get(&root).copied().unwrap_or([0; 2]);
        // The other operand has a face here too when its winding differs
        // either side.
        let coplanar = read_front[1 - k] != read_behind[1 - k];
        let (before, after) = if coplanar {
            (read_front, read_behind)
        } else {
            let w = front.get(&root).copied().unwrap_or(read_front);
            let mut b = w;
            b[k] += 1;
            (w, b)
        };
        let solid = |w: W| o.operation.keeps(w[0] >= 1, w[1] >= 1);
        let keep = solid(before) != solid(after) && !(coplanar && k == 1);
        if !keep {
            out.removed_pieces += 1;
            out.removed.extend(pieces[&root].iter().copied());
        } else if solid(before) {
            out.turned.extend(pieces[&root].iter().copied());
        }
    }
    let _ = conflicts;
    out.removed.sort_unstable();
    out.turned.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cut::cut;
    use werks_mesh::history::History;

    /// Two boxes of `size`, the second shifted by `shift`, in one mesh,
    /// as triangles.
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
    fn overlapping_boxes_keep_only_their_outer_skin() {
        let mut m = two_boxes(10.0, [5.0, 5.0, 5.0]);
        let done = cut(&m, None).unwrap();
        let (base, first) = (m.vertex_count(), m.face_count());
        History::default().apply(&mut m, done.edit.clone());
        let c = classify(
            &m,
            base,
            &done.exact,
            &done.lines,
            &done.left_faces,
            first,
            &done.added_from,
        );
        // Each box's surface splits into the part outside the other and the
        // part inside it; the inside parts go.
        assert_eq!(c.judged, 4, "{c:?}");
        assert_eq!(c.removed_pieces, 2);
    }
}
