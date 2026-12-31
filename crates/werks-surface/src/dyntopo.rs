//! SculptWerks — dynamic topology | v0.0.39 | Tuesday 1 December 2026
//!
//! Under the brush, edges are split, collapsed and flipped to hold a set
//! triangle size (production notes §4.1), as Blender's dynamic topology
//! does: an edge longer than the detail size is split at its middle; one
//! shorter than 0.4 of it is collapsed to its middle; then an edge whose
//! two triangles are nearly flat is flipped where that makes them better
//! shaped (the angles facing it sum past 180°, the Delaunay test). Only
//! edges with their middle within the brush are touched, so a stroke adds
//! triangles under the brush only.
//!
//! **Kept sound.** A collapse is made only where the surface stays a
//! surface: an inside edge of two triangles, neither end on an open edge,
//! the two ends sharing no neighbours but the two facing the edge, no
//! triangle turned over or left with no area, and no new edge longer than
//! the detail size. A flip is made only between two triangles within about
//! 18° of each other, so the shape is kept.
//!
//! **Refine** ([`refine`], 0.0.39): the split alone, over the whole mesh,
//! for Displace's Refine To: every edge longer than the length that the
//! caller lets through is split at its middle, longest first, until none
//! is left. No collapse or flip, so the shape stays exactly as it was.
//!
//! **Topology rake** ([`rake`]) slides points along the surface so edges
//! line up with the stroke (Blender's rake: each neighbour counts by how
//! nearly its edge runs along or across the stroke).
//!
//! Every change goes through the mesh's change calls and so into the
//! stroke's undo step; a new point's weights are the mean of its edge's
//! ends (a point not in a group counts as 0 when the other end is in it),
//! and its mask the mean of theirs.

use werks_geom::DVec3;
use werks_mesh::raw::NOT_IN;

use crate::mesh::{SculptMesh, fvec};
use crate::undo::StrokeLog;

/// An edge shorter than this part of the detail size is collapsed.
pub const COLLAPSE_RATIO: f64 = 0.4;
/// Most splits or collapses in one remesh, so a dab costs a bounded time.
pub const MAX_CHANGES: usize = 20_000;
/// Two triangles are flipped only if their normals are this close (cos).
const FLIP_FLAT: f64 = 0.95;

/// The live triangles with a corner within `r` of `c`.
fn triangles_near(m: &mut SculptMesh, c: DVec3, r: f64) -> Vec<u32> {
    let mut out: Vec<u32> = m
        .points_near(c, r)
        .into_iter()
        .flat_map(|v| m.point_triangles(v).to_vec())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The edges of `tris`, each once, lower point first.
fn edges_of(m: &SculptMesh, tris: &[u32]) -> Vec<[u32; 2]> {
    let mut e: Vec<[u32; 2]> = tris
        .iter()
        .filter(|&&t| m.is_live(t))
        .flat_map(|&t| {
            let [a, b, c] = m.triangle(t);
            [[a, b], [b, c], [c, a]].map(|[p, q]| [p.min(q), p.max(q)])
        })
        .collect();
    e.sort_unstable();
    e.dedup();
    e
}

/// Splits, collapses and flips edges with their middle within `r` of `c`
/// toward edges of `detail` mm. Returns the points moved or added.
pub fn remesh(m: &mut SculptMesh, c: DVec3, r: f64, detail: f64, log: &mut StrokeLog) -> Vec<u32> {
    let mut touched = Vec::new();
    if !m.is_triangulated() || detail <= 0.0 {
        return touched;
    }
    let inside = |m: &SculptMesh, [a, b]: [u32; 2]| ((m.at(a) + m.at(b)) * 0.5).distance(c) <= r;
    let len = |m: &SculptMesh, [a, b]: [u32; 2]| m.at(a).distance(m.at(b));

    // Split the longest first.
    let tris = triangles_near(m, c, r);
    let mut long: Vec<([u32; 2], f64)> = edges_of(m, &tris)
        .into_iter()
        .filter(|&e| inside(m, e))
        .map(|e| (e, len(m, e)))
        .filter(|&(_, l)| l > detail)
        .collect();
    long.sort_by(|a, b| b.1.total_cmp(&a.1));
    // Longest first; halves still too long join the end.
    let mut queue = long;
    let mut done = 0;
    let mut i = 0;
    while i < queue.len() && done < MAX_CHANGES {
        let (e, _) = queue[i];
        i += 1;
        if len(m, e) <= detail || m.edge_triangles(e[0], e[1]) == 0 {
            continue;
        }
        let mid = split(m, e, log);
        touched.push(mid);
        done += 1;
        // The new halves and the edges to the far corners may still be long.
        for &t in m.point_triangles(mid).to_vec().iter() {
            for &w in &m.triangle(t) {
                if w != mid {
                    let f = [mid.min(w), mid.max(w)];
                    let l = len(m, f);
                    if l > detail && inside(m, f) {
                        queue.push((f, l));
                    }
                }
            }
        }
    }

    // Collapse the shortest first.
    let tris = triangles_near(m, c, r);
    let mut short: Vec<([u32; 2], f64)> = edges_of(m, &tris)
        .into_iter()
        .filter(|&e| inside(m, e))
        .map(|e| (e, len(m, e)))
        .filter(|&(_, l)| l < detail * COLLAPSE_RATIO)
        .collect();
    short.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut done = 0;
    for (e, _) in short {
        if done >= MAX_CHANGES {
            break;
        }
        if len(m, e) >= detail * COLLAPSE_RATIO {
            continue;
        }
        if let Some(kept) = collapse(m, e, detail, log) {
            touched.push(kept);
            done += 1;
        }
    }

    // Flip toward better shapes.
    let tris = triangles_near(m, c, r);
    for e in edges_of(m, &tris) {
        if inside(m, e) {
            flip(m, e, log);
        }
    }
    touched
}

/// The live triangles with edge `a`–`b`, each with its corners turned so
/// the edge runs from its first corner to its second: `(t, p, q, o)`.
fn around_edge(m: &SculptMesh, a: u32, b: u32) -> Vec<(u32, u32, u32, u32)> {
    m.point_triangles(a)
        .iter()
        .filter_map(|&t| {
            let c = m.triangle(t);
            let i = c.iter().position(|&x| x == a)?;
            let (next, prev) = (c[(i + 1) % 3], c[(i + 2) % 3]);
            if next == b {
                Some((t, a, b, prev))
            } else if prev == b {
                Some((t, b, a, next))
            } else {
                None
            }
        })
        .collect()
}

/// Splits every edge longer than `detail` that `within` lets through, at
/// its middle, longest first, until none is left or the mesh has
/// `max_points` points; returns the splits made and whether it stopped at
/// `max_points`. Triangles only; nothing else changes (see the module
/// notes).
pub fn refine(
    m: &mut SculptMesh,
    detail: f64,
    within: &dyn Fn(&SculptMesh, [u32; 2]) -> bool,
    max_points: usize,
    log: &mut StrokeLog,
) -> (usize, bool) {
    use std::cmp::Ordering;
    use std::collections::BinaryHeap;
    /// An edge by its length, longest first out of the heap.
    #[derive(PartialEq)]
    struct Long(f64, [u32; 2]);
    impl Eq for Long {}
    impl PartialOrd for Long {
        fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Long {
        fn cmp(&self, o: &Self) -> Ordering {
            self.0.total_cmp(&o.0).then_with(|| o.1.cmp(&self.1))
        }
    }
    if !m.is_triangulated() || detail.is_nan() || detail <= 0.0 {
        return (0, false);
    }
    let len = |m: &SculptMesh, [a, b]: [u32; 2]| m.at(a).distance(m.at(b));
    let live: Vec<u32> = (0..m.triangle_count() as u32)
        .filter(|&t| m.is_live(t))
        .collect();
    let mut heap: BinaryHeap<Long> = edges_of(m, &live)
        .into_iter()
        .map(|e| Long(len(m, e), e))
        .filter(|l| l.0 > detail && within(m, l.1))
        .collect();
    let mut done = 0;
    while let Some(Long(_, e)) = heap.pop() {
        if m.point_count() >= max_points {
            return (done, true);
        }
        if m.edge_triangles(e[0], e[1]) == 0 || len(m, e) <= detail {
            continue;
        }
        let mid = split(m, e, log);
        done += 1;
        for &t in m.point_triangles(mid).to_vec().iter() {
            for &w in &m.triangle(t) {
                if w != mid {
                    let f = [mid.min(w), mid.max(w)];
                    let l = len(m, f);
                    if l > detail && within(m, f) {
                        heap.push(Long(l, f));
                    }
                }
            }
        }
    }
    (done, false)
}

/// Splits edge `e` at its middle; returns the new point.
fn split(m: &mut SculptMesh, [a, b]: [u32; 2], log: &mut StrokeLog) -> u32 {
    let mid = (m.at(a) + m.at(b)) * 0.5;
    let weights: Vec<f32> = m
        .weights_of(a)
        .into_iter()
        .zip(m.weights_of(b))
        .map(|(x, y)| match (x == NOT_IN, y == NOT_IN) {
            (true, true) => NOT_IN,
            (true, false) => y * 0.5,
            (false, true) => x * 0.5,
            (false, false) => (x + y) * 0.5,
        })
        .collect();
    let mask = (m.mask(a) + m.mask(b)) * 0.5;
    let v = m.add_point(fvec(mid), &weights, mask);
    for (t, p, q, o) in around_edge(m, a, b) {
        let node = m.node_of(t);
        m.kill_triangle(t, log);
        m.add_triangle([p, v, o], node);
        m.add_triangle([v, q, o], node);
    }
    v
}

/// Collapses edge `e` to its middle, if the surface stays sound (see the
/// module notes); returns the point kept.
fn collapse(m: &mut SculptMesh, [a, b]: [u32; 2], detail: f64, log: &mut StrokeLog) -> Option<u32> {
    let pair = around_edge(m, a, b);
    if pair.len() != 2 || m.is_boundary(a) || m.is_boundary(b) {
        return None;
    }
    let (mut na, mut nb) = (Vec::new(), Vec::new());
    m.neighbours(a, &mut na);
    m.neighbours(b, &mut nb);
    let shared = na.iter().filter(|w| nb.contains(w)).count();
    if shared != 2 {
        return None;
    }
    let p = (m.at(a) + m.at(b)) * 0.5;
    let at = |m: &SculptMesh, v: u32| if v == a || v == b { p } else { m.at(v) };
    // Every triangle round either end but the two on the edge.
    let mut moved: Vec<u32> = m
        .point_triangles(a)
        .iter()
        .chain(m.point_triangles(b))
        .copied()
        .filter(|&t| !pair.iter().any(|x| x.0 == t))
        .collect();
    moved.sort_unstable();
    moved.dedup();
    for &t in &moved {
        let c = m.triangle(t);
        let before = m.area_vector(t);
        let [x, y, z] = c.map(|v| at(m, v));
        let after = (y - x).cross(z - x);
        if after.dot(before) <= 0.0 || after.length() <= before.length() * 1e-3 {
            return None;
        }
        if x.distance(y).max(y.distance(z)).max(z.distance(x)) > detail {
            return None;
        }
    }
    m.move_point(a, fvec(p), log);
    for (t, ..) in pair {
        m.kill_triangle(t, log);
    }
    for t in moved {
        let c = m.triangle(t);
        if c.contains(&b) {
            let node = m.node_of(t);
            m.kill_triangle(t, log);
            m.add_triangle(c.map(|v| if v == b { a } else { v }), node);
        }
    }
    Some(a)
}

/// The angle at `o` between `p` and `q`.
fn angle(o: DVec3, p: DVec3, q: DVec3) -> f64 {
    (p - o).angle_between(q - o)
}

/// Flips edge `e` if its two triangles are nearly flat and the angles
/// facing it sum past 180°. Returns whether it did.
fn flip(m: &mut SculptMesh, [a, b]: [u32; 2], log: &mut StrokeLog) -> bool {
    let pair = around_edge(m, a, b);
    if pair.len() != 2 {
        return false;
    }
    let (t1, p, q, c) = pair[0];
    let (t2, p2, q2, d) = pair[1];
    // The two must run the edge opposite ways (one surface, one side).
    if (p2, q2) != (q, p) || c == d || m.edge_triangles(c, d) > 0 {
        return false;
    }
    let (n1, n2) = (m.area_vector(t1), m.area_vector(t2));
    if n1.normalize_or_zero().dot(n2.normalize_or_zero()) < FLIP_FLAT {
        return false;
    }
    let (pa, pb, pc, pd) = (m.at(p), m.at(q), m.at(c), m.at(d));
    if angle(pc, pa, pb) + angle(pd, pa, pb) <= std::f64::consts::PI + 1e-9 {
        return false;
    }
    // Keep valence at least 3 at the edge's ends.
    if m.point_triangles(p).len() <= 3 || m.point_triangles(q).len() <= 3 {
        return false;
    }
    let new1 = [p, d, c];
    let new2 = [q, c, d];
    let normal = n1 + n2;
    for [x, y, z] in [new1, new2] {
        let (x, y, z) = (m.at(x), m.at(y), m.at(z));
        if (y - x).cross(z - x).dot(normal) <= 0.0 {
            return false;
        }
    }
    let (node1, node2) = (m.node_of(t1), m.node_of(t2));
    m.kill_triangle(t1, log);
    m.kill_triangle(t2, log);
    m.add_triangle(new1, node1);
    m.add_triangle(new2, node2);
    true
}

/// Topology rake: slides `points` along the surface so their edges line up
/// with the stroke's direction `dir`, each by `factor` times `fade(v)`.
/// Points on open edges stay. Returns the points moved.
pub fn rake(
    m: &mut SculptMesh,
    points: &[u32],
    dir: DVec3,
    factor: f64,
    fade: impl Fn(DVec3) -> f64,
    log: &mut StrokeLog,
) -> Vec<u32> {
    let mut moves = Vec::new();
    let mut near = Vec::new();
    for &v in points {
        let n = m.point_normal(v);
        let d = (dir - n * dir.dot(n)).normalize_or_zero();
        if d == DVec3::ZERO {
            continue;
        }
        m.neighbours(v, &mut near);
        if near.len() != m.point_triangles(v).len() {
            continue; // on an open edge
        }
        let p = m.at(v);
        let (mut sum, mut total) = (DVec3::ZERO, 0.0);
        for &w in &near {
            let e = m.at(w) - p;
            let e = e - n * e.dot(n);
            let u = e.normalize_or_zero();
            let f = u.dot(d);
            let weight = (f * f - 0.5).powi(2);
            sum += e * weight;
            total += weight;
        }
        if total <= 0.0 {
            continue;
        }
        let k = factor * fade(p);
        if k > 0.0 {
            moves.push((v, p + sum / total * k));
        }
    }
    let moved: Vec<u32> = moves.iter().map(|&(v, _)| v).collect();
    for (v, p) in moves {
        m.move_point(v, fvec(p), log);
    }
    moved
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::tests::grid;
    use crate::undo::Strokes;

    fn sound(m: &SculptMesh) {
        // Every edge has one or two triangles, running opposite ways.
        let mut seen = std::collections::HashMap::new();
        for n in m.nodes() {
            for &t in &n.tris {
                let [a, b, c] = m.triangle(t);
                assert!(a != b && b != c && c != a);
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    assert!(
                        seen.insert((p, q), t).is_none(),
                        "edge {p}-{q} twice one way"
                    );
                }
            }
        }
    }

    #[test]
    fn coarse_triangles_are_split_under_the_brush_only() {
        let mut m = grid(20); // 1 mm cells
        let before = m.live_triangle_count();
        let mut log = StrokeLog::start(&m);
        let c = DVec3::new(10.0, 10.0, 0.0);
        remesh(&mut m, c, 3.0, 0.5, &mut log);
        assert!(m.live_triangle_count() > before + 50);
        sound(&m);
        // Triangles away from the brush are as they were.
        for n in m.nodes() {
            for &t in &n.tris {
                let [a, b, cc] = m.triangle(t);
                let centre = (m.at(a) + m.at(b) + m.at(cc)) / 3.0;
                if centre.distance(c) > 5.0 {
                    assert!((t as usize) < before, "new triangle far from the brush");
                }
            }
        }
        // Edges near the centre now at most the detail size.
        let near = m.points_near(c, 1.5);
        for v in near {
            let mut ns = Vec::new();
            m.neighbours(v, &mut ns);
            for w in ns {
                let mid = (m.at(v) + m.at(w)) * 0.5;
                if mid.distance(c) < 1.5 {
                    assert!(m.at(v).distance(m.at(w)) <= 0.5 + 1e-9);
                }
            }
        }
    }

    #[test]
    fn fine_triangles_are_collapsed_and_it_all_undoes() {
        let mut m = grid(40);
        let mut raw = werks_mesh::raw::RawMesh::new("grid");
        for &p in m.positions() {
            raw.add_vertex(p);
        }
        for t in 0..m.triangle_count() as u32 {
            raw.add_face(&m.triangle(t));
        }
        let start = m.live_triangle_count();
        let mut log = StrokeLog::start(&m);
        remesh(&mut m, DVec3::new(20.0, 20.0, 0.0), 6.0, 4.0, &mut log);
        assert!(
            m.live_triangle_count() < start,
            "{}",
            m.live_triangle_count()
        );
        sound(&m);
        crate::convert::carry(&mut m, &log, &mut raw);
        let after = m.live_triangle_count();
        let mut strokes = Strokes::default();
        assert!(strokes.push(log.finish(&m)));
        assert!(strokes.undo(&mut m, &mut raw));
        assert_eq!(m.live_triangle_count(), start);
        assert_eq!(raw.live_face_count(), start);
        sound(&m);
        assert!(strokes.redo(&mut m, &mut raw));
        assert_eq!(m.live_triangle_count(), after);
        assert_eq!(raw.live_face_count(), after);
        sound(&m);
    }

    #[test]
    fn a_quad_mesh_is_left_alone() {
        let raw = werks_mesh::test_meshes::quad_box(10.0);
        let mut m = crate::convert::from_raw(&raw);
        let mut log = StrokeLog::start(&m);
        assert!(remesh(&mut m, DVec3::ZERO, 50.0, 0.5, &mut log).is_empty());
        assert_eq!(m.live_triangle_count(), 12);
    }

    #[test]
    fn rake_slides_points_along_the_surface() {
        let mut m = grid(10);
        let mut log = StrokeLog::start(&m);
        let pts: Vec<u32> = (0..m.point_count() as u32).collect();
        let moved = rake(
            &mut m,
            &pts,
            DVec3::new(1.0, 0.3, 0.0),
            0.5,
            |_| 1.0,
            &mut log,
        );
        assert!(!moved.is_empty());
        assert!(
            m.positions().iter().all(|p| p[2] == 0.0),
            "stays on the plane"
        );
    }

    #[test]
    fn refine_splits_every_long_edge_and_keeps_the_shape() {
        let mut m = grid(4);
        let before: Vec<[f32; 3]> = m.positions().to_vec();
        let mut log = StrokeLog::start(&m);
        let (n, stopped) = refine(&mut m, 0.3, &|_, _| true, usize::MAX, &mut log);
        assert!(n > 0 && !stopped);
        sound(&m);
        for t in (0..m.triangle_count() as u32).filter(|&t| m.is_live(t)) {
            let [a, b, c] = m.triangle(t);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                assert!(m.at(p).distance(m.at(q)) <= 0.3 + 1e-9);
            }
        }
        // The old points stay where they were, the new ones on the plane.
        assert_eq!(&m.positions()[..before.len()], &before[..]);
        assert!(m.positions().iter().all(|p| p[2] == before[0][2]));
        // A limit holds the rest.
        let mut m = grid(4);
        let mut log = StrokeLog::start(&m);
        let (some, _) = refine(
            &mut m,
            0.3,
            &|m, [a, _]| m.at(a).x < 2.0,
            usize::MAX,
            &mut log,
        );
        let mut all = grid(4);
        let mut log = StrokeLog::start(&all);
        let (every, _) = refine(&mut all, 0.3, &|_, _| true, usize::MAX, &mut log);
        assert!(some > 0 && some < every);
    }
}
