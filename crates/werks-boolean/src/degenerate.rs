//! SculptWerks — Degenerate, the tidy's second step | v0.0.36 | Monday 30 November 2026
//!
//! Clears slivers (production notes §4.5): triangles whose
//! height, the distance of a point from its longest edge, is under the
//! Degenerate Distance. Blender's Degenerate Dissolve is the model, its
//! design fixed: Blender collapses only short edges, so a
//! sliver whose points lie in a line with every edge long stays, and it can
//! leave the mesh non-manifold; here neither happens.
//!
//! * **Cap** (the point far from both ends of the edge): the sliver goes and
//!   its point is put into the edge of the face beyond, which then bends
//!   through it; a triangle beyond is split in two there, so no bent face
//!   is made (skipped where that would repeat an edge, or make a new
//!   sliver). No point moves; the surface changes by less than the
//!   distance.
//! * **Needle** (the point within the distance of an end): that short edge
//!   collapses to its middle, so no point moves further than half the
//!   distance.
//!
//! Folds clear only where they are slivers; the rest are real bends, left
//! as they are (no fold flip here, as none can stay within the distance).
//!
//! Nothing is done that would repeat an edge, make an over-shared edge or a
//! bowtie, or turn a face round; such slivers are counted as skipped. Each
//! pass works on the result of the last (at most [`MAX_PASSES`]), so chains
//! of slivers clear; each face takes part in one change per pass.
//!
//! Points at exactly one place count as one
//! ([`RawMesh::coincident_groups`]); edges and faces round a point are found
//! by sorting, not by a map per element; geometry in `f64`.
//!
//! The result is one [`Edit`] for the undo history: points moved, faces
//! removed, faces added.

use werks_geom::DVec3;
use werks_mesh::history::{Edit, History};
use werks_mesh::raw::RawMesh;

/// The Degenerate Distance offered first, in mm: Blender's Merge Distance
/// for Degenerate Dissolve (0.0001, Blender 4.0.2), read as mm.
pub const DEFAULT_DISTANCE: f64 = 0.0001;
/// Most passes over the mesh.
pub const MAX_PASSES: usize = 8;

/// The edit that clears `mesh`'s slivers under `distance` mm: everywhere
/// with `None`, else only those whose points lie inside a box of `regions`.
/// Also returns how many slivers were skipped, to keep the mesh whole.
pub fn degenerate(
    mesh: &RawMesh,
    distance: f64,
    regions: Option<&[(DVec3, DVec3)]>,
) -> (Edit, usize) {
    let mut work = mesh.clone();
    let mut skipped = 0;
    let mut last = usize::MAX;
    // The last pass only counts what is left; passes stop early once the
    // count stops falling.
    for n in 0..=MAX_PASSES {
        let (edit, found) = pass(&work, distance, regions, n < MAX_PASSES);
        skipped = found;
        if edit.is_empty() || found >= last {
            break;
        }
        last = found;
        History::default().apply(&mut work, edit);
    }
    (difference(mesh, &work), skipped)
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
    edit.added_faces = (before.face_count()..after.face_count())
        .filter(|&f| after.is_live(f))
        .map(|f| after.face(f).to_vec())
        .collect();
    edit
}

/// The mesh as one pass sees it: places, their positions, and what meets
/// at each edge and each place.
pub(crate) struct View<'m> {
    pub(crate) mesh: &'m RawMesh,
    pub(crate) place: Vec<u32>,
    pub(crate) at: Vec<u32>,
    /// Every side of every live face by its two places (lower first), with
    /// the face.
    edges: Vec<(u64, u32)>,
    /// Every live face at every place it has.
    around: Vec<(u32, u32)>,
}

fn key(a: u32, b: u32) -> u64 {
    (u64::from(a.min(b)) << 32) | u64::from(a.max(b))
}

impl<'m> View<'m> {
    pub(crate) fn new(mesh: &'m RawMesh) -> Self {
        let (place, places) = mesh.coincident_groups();
        let mut at = vec![0u32; places];
        for (i, &g) in place.iter().enumerate().rev() {
            at[g as usize] = i as u32;
        }
        let mut edges = Vec::new();
        let mut around = Vec::new();
        for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
            let c = mesh.face(f);
            for k in 0..c.len() {
                let (a, b) = (place[c[k] as usize], place[c[(k + 1) % c.len()] as usize]);
                if a != b {
                    edges.push((key(a, b), f as u32));
                }
                around.push((a, f as u32));
            }
        }
        edges.sort_unstable();
        around.sort_unstable();
        around.dedup();
        Self {
            mesh,
            place,
            at,
            edges,
            around,
        }
    }

    pub(crate) fn pos(&self, g: u32) -> DVec3 {
        let q = self.mesh.positions()[self.at[g as usize] as usize];
        DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
    }

    pub(crate) fn places(&self, f: u32) -> Vec<u32> {
        self.mesh
            .face(f as usize)
            .iter()
            .map(|&v| self.place[v as usize])
            .collect()
    }

    /// The faces on the edge between places `a` and `b`.
    pub(crate) fn on_edge(&self, a: u32, b: u32) -> impl Iterator<Item = u32> + '_ {
        let k = key(a, b);
        let first = self.edges.partition_point(|e| e.0 < k);
        self.edges[first..]
            .iter()
            .take_while(move |e| e.0 == k)
            .map(|e| e.1)
    }

    /// The faces at place `g`.
    pub(crate) fn at_place(&self, g: u32) -> impl Iterator<Item = u32> + '_ {
        let first = self.around.partition_point(|e| e.0 < g);
        self.around[first..]
            .iter()
            .take_while(move |e| e.0 == g)
            .map(|e| e.1)
    }

    /// Face `f`'s area vector, with each place's position from `pos`.
    pub(crate) fn normal(&self, f: u32, pos: impl Fn(u32) -> DVec3) -> DVec3 {
        let p: Vec<DVec3> = self.places(f).into_iter().map(pos).collect();
        (1..p.len() - 1)
            .map(|i| (p[i] - p[0]).cross(p[i + 1] - p[0]))
            .sum()
    }
}

/// A triangle's height over its longest edge, mm.
fn height(p: [DVec3; 3]) -> f64 {
    let k = (0..3)
        .max_by(|&i, &j| {
            let l = |i: usize| (p[(i + 1) % 3] - p[i]).length_squared();
            l(i).total_cmp(&l(j))
        })
        .unwrap_or(0);
    let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
    let base = (b - a).length();
    if base == 0.0 {
        0.0
    } else {
        (b - a).cross(c - a).length() / base
    }
}

/// A sliver: its face, its height, its longest edge's ends and its point.
struct Sliver {
    face: u32,
    height: f64,
    /// The Degenerate Distance it is under.
    distance: f64,
    ends: [u32; 2],
    point: u32,
}

/// One pass: the edit clearing what slivers it can without two changes
/// touching one face, and how many slivers it found. With `apply` false it
/// only counts.
fn pass(
    mesh: &RawMesh,
    distance: f64,
    regions: Option<&[(DVec3, DVec3)]>,
    apply: bool,
) -> (Edit, usize) {
    let v = View::new(mesh);
    let inside = |q: DVec3| {
        regions.is_none_or(|boxes| {
            boxes.iter().any(|(lo, hi)| {
                let slack = DVec3::splat(1e-6 * (1.0 + (*hi - *lo).length()));
                q.cmpge(*lo - slack).all() && q.cmple(*hi + slack).all()
            })
        })
    };
    let mut slivers: Vec<Sliver> = Vec::new();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let g = v.places(f as u32);
        if g.len() != 3 || g[0] == g[1] || g[1] == g[2] || g[0] == g[2] {
            continue;
        }
        let p: Vec<DVec3> = g.iter().map(|&x| v.pos(x)).collect();
        // The longest edge, and the point across from it.
        let k = (0..3)
            .max_by(|&i, &j| {
                let l = |i: usize| (p[(i + 1) % 3] - p[i]).length_squared();
                l(i).total_cmp(&l(j))
            })
            .unwrap_or(0);
        let (a, b, c) = (k, (k + 1) % 3, (k + 2) % 3);
        let base = (p[b] - p[a]).length();
        if base == 0.0 {
            continue;
        }
        let height = (p[b] - p[a]).cross(p[c] - p[a]).length() / base;
        if height < distance && p.iter().all(|&q| inside(q)) {
            slivers.push(Sliver {
                face: f as u32,
                height,
                distance,
                ends: [g[a], g[b]],
                point: g[c],
            });
        }
    }
    let found = slivers.len();
    let mut edit = Edit::default();
    if !apply {
        return (edit, found);
    }
    // Thinnest first, so the result does not depend on face order.
    slivers.sort_by(|x, y| x.height.total_cmp(&y.height).then(x.face.cmp(&y.face)));
    // Faces and places already changed this pass.
    let mut touched = vec![false; mesh.face_count()];
    let mut locked = vec![false; v.at.len()];
    for s in &slivers {
        if touched[s.face as usize] {
            continue;
        }
        let near = s
            .ends
            .into_iter()
            .min_by(|&x, &y| {
                let d = |e: u32| (v.pos(e) - v.pos(s.point)).length();
                d(x).total_cmp(&d(y))
            })
            .unwrap_or(s.ends[0]);
        if (v.pos(near) - v.pos(s.point)).length() < distance {
            needle(&v, s.point, near, &mut touched, &mut locked, &mut edit);
        } else {
            cap(&v, s, &mut touched, &mut locked, &mut edit);
        }
    }
    (edit, found)
}

/// Clears a cap: the sliver goes and its point is put into the edge of the
/// face beyond its longest edge.
fn cap(v: &View<'_>, s: &Sliver, touched: &mut [bool], locked: &mut [bool], edit: &mut Edit) {
    let [a, b] = s.ends;
    // A point moved this pass would leave the new face behind.
    if [a, b, s.point].iter().any(|&g| locked[g as usize]) {
        return;
    }
    let beyond: Vec<u32> = v.on_edge(a, b).filter(|&f| f != s.face).collect();
    let [n] = beyond[..] else { return };
    if touched[n as usize] {
        return;
    }
    let corners = v.mesh.face(n as usize);
    let g = v.places(n);
    if g.contains(&s.point) {
        return;
    }
    // The edges the point joins must not be over-shared.
    for e in [a, b] {
        if v.on_edge(e, s.point).count() > 2 {
            return;
        }
    }
    let Some(k) = (0..g.len()).find(|&k| {
        let (x, y) = (g[k], g[(k + 1) % g.len()]);
        (x, y) == (a, b) || (x, y) == (b, a)
    }) else {
        return;
    };
    // The far point of a triangle beyond. It must take an edge to the
    // point without repeating one the mesh has: putting the point into the
    // triangle as a four-cornered face instead would come apart again on
    // saving to STL, which holds only triangles.
    let far = (corners.len() == 3).then(|| g[(k + 2) % 3]);
    if far.is_some_and(|x| v.on_edge(x, s.point).next().is_some()) {
        return;
    }
    // Splitting must not make a new sliver, or slivers pass along a line
    // from pass to pass.
    if let Some(x) = far {
        let (pu, pw, px, pc) = (v.pos(g[k]), v.pos(g[(k + 1) % 3]), v.pos(x), v.pos(s.point));
        if height([px, pu, pc]) < s.distance || height([px, pc, pw]) < s.distance {
            return;
        }
    }
    let c = v.at[s.point as usize];
    touched[s.face as usize] = true;
    touched[n as usize] = true;
    for g in [a, b, s.point] {
        locked[g as usize] = true;
    }
    edit.removed.extend([s.face, n]);
    if far.is_some() {
        // The same surface as the face with the point put in, as two
        // triangles.
        let (u, w, x) = (corners[k], corners[(k + 1) % 3], corners[(k + 2) % 3]);
        edit.added_faces.extend([vec![x, u, c], vec![x, c, w]]);
    } else {
        let mut new = corners.to_vec();
        new.insert(k + 1, c);
        edit.added_faces.push(new);
    }
}

/// Clears a needle: the short edge from `p` to `q` collapses to its middle.
pub(crate) fn needle(
    v: &View<'_>,
    p: u32,
    q: u32,
    touched: &mut [bool],
    locked: &mut [bool],
    edit: &mut Edit,
) {
    let on: Vec<u32> = v.on_edge(p, q).collect();
    if on.is_empty() || on.len() > 2 || locked[p as usize] || locked[q as usize] {
        return;
    }
    let near: Vec<u32> = {
        let mut f: Vec<u32> = v.at_place(p).chain(v.at_place(q)).collect();
        f.sort_unstable();
        f.dedup();
        f
    };
    if near.iter().any(|&f| touched[f as usize]) {
        return;
    }
    // The faces on the edge must be triangles, and the points joined to
    // both ends exactly their third points: otherwise the collapse would
    // fold the surface onto itself.
    let mut thirds = Vec::new();
    for &f in &on {
        let g = v.places(f);
        if g.len() != 3 {
            return;
        }
        thirds.extend(g.into_iter().filter(|&x| x != p && x != q));
    }
    thirds.sort_unstable();
    let ring = |c: u32| {
        let mut r: Vec<u32> = v
            .at_place(c)
            .flat_map(|f| v.places(f))
            .filter(|&x| x != p && x != q)
            .collect();
        r.sort_unstable();
        r.dedup();
        r
    };
    let (rp, rq) = (ring(p), ring(q));
    let shared: Vec<u32> = rp
        .iter()
        .copied()
        .filter(|x| rq.binary_search(x).is_ok())
        .collect();
    if shared != thirds {
        return;
    }
    let mid = (v.pos(p) + v.pos(q)) * 0.5;
    let after = |g: u32| if g == p || g == q { mid } else { v.pos(g) };
    // No face may turn round.
    let kept: Vec<u32> = near.iter().copied().filter(|f| !on.contains(f)).collect();
    for &f in &kept {
        if v.normal(f, |g| v.pos(g)).dot(v.normal(f, after)) <= 0.0 {
            return;
        }
    }
    for &f in &near {
        touched[f as usize] = true;
    }
    locked[p as usize] = true;
    locked[q as usize] = true;
    // Every point at `p`'s place moves to the middle; faces at `q` take
    // `p`'s point instead.
    let m = mid.as_vec3().to_array();
    for (i, &g) in v.place.iter().enumerate() {
        if g == p {
            edit.moved.push((i as u32, v.mesh.positions()[i], m));
        }
    }
    let to = v.at[p as usize];
    edit.removed.extend(on.iter().copied());
    for &f in &kept {
        if v.places(f).contains(&q) {
            let new: Vec<u32> = v
                .mesh
                .face(f as usize)
                .iter()
                .map(|&x| if v.place[x as usize] == q { to } else { x })
                .collect();
            edit.removed.push(f);
            edit.added_faces.push(new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(m: &RawMesh) -> bool {
        let f = crate::testcheck::faults(m);
        f[1..] == [0; 4] && crate::testcheck::zero_area(m) == 0
    }

    /// An octahedron whose face 0–1–2 has a sliver along edge 1–2: its
    /// point `m` sits `along` of the way from 1 to 2, `off` mm off the edge.
    fn with_sliver(along: f32, off: f32) -> RawMesh {
        let mut m = RawMesh::new("sliver");
        for p in [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            [0.0, 0.0, -1.0],
        ] {
            m.add_vertex(p);
        }
        // Toward the top, off the edge 1–2.
        m.add_vertex([1.0 - along, along, off]);
        for f in [
            [0, 1, 6],
            [0, 6, 2],
            [1, 2, 6],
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
        m
    }

    #[test]
    fn a_cap_goes_without_moving_a_point() {
        let mut m = with_sliver(0.5, 1e-9);
        assert!(!whole(&m), "the sliver is a zero-area face");
        let original = m.clone();
        let (edit, skipped) = degenerate(&m, DEFAULT_DISTANCE, None);
        assert_eq!(skipped, 0);
        assert!(edit.moved.is_empty());
        assert_eq!((edit.removed.len(), edit.added_faces.len()), (2, 2));
        assert!(edit.added_faces.iter().all(|f| f.len() == 3));
        let mut h = History::default();
        h.apply(&mut m, edit);
        assert!(whole(&m));
        assert!(h.undo(&mut m));
        assert_eq!(m, original);
    }

    #[test]
    fn a_needle_collapses_to_its_middle() {
        let mut m = with_sliver(4e-5, 1e-7);
        let (edit, skipped) = degenerate(&m, DEFAULT_DISTANCE, None);
        assert_eq!(skipped, 0);
        assert!(!edit.moved.is_empty());
        let far = edit
            .moved
            .iter()
            .map(|(_, b, a)| (0..3).map(|i| (b[i] - a[i]).powi(2)).sum::<f32>().sqrt())
            .fold(0.0f32, f32::max);
        assert!(far < 1e-4, "moved {far}");
        History::default().apply(&mut m, edit);
        assert_eq!(m.live_face_count(), 8, "an octahedron again");
        assert!(whole(&m));
    }

    #[test]
    fn only_slivers_inside_the_regions_go() {
        let m = with_sliver(0.5, 1e-6);
        let away = (DVec3::splat(-2.0), DVec3::new(-0.5, 2.0, 2.0));
        assert!(degenerate(&m, DEFAULT_DISTANCE, Some(&[away])).0.is_empty());
        let near = (DVec3::new(0.0, 0.0, -0.1), DVec3::new(1.1, 1.1, 0.1));
        assert!(!degenerate(&m, DEFAULT_DISTANCE, Some(&[near])).0.is_empty());
        // Thicker than the distance: no sliver.
        assert!(
            degenerate(&with_sliver(0.5, 0.01), DEFAULT_DISTANCE, None)
                .0
                .is_empty()
        );
    }

    #[test]
    fn a_sliver_on_an_over_shared_edge_is_skipped() {
        let mut m = with_sliver(0.5, 1e-6);
        // A fin on the edge 1–6 makes it over-shared.
        m.add_vertex([0.5, 0.0, 0.5]);
        m.add_face(&[1, 6, 7]);
        let (edit, skipped) = degenerate(&m, DEFAULT_DISTANCE, None);
        assert!(edit.is_empty());
        assert_eq!(skipped, 1);
    }
}
