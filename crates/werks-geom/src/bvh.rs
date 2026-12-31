//! SculptWerks — triangle picking BVH | v0.0.1 | Friday 13 November 2026
//!
//! A bounding volume hierarchy over a mesh's display triangles, so a ray
//! cast costs a logarithmic number of box tests instead of a scan of every
//! triangle.
//!
//! Built for scan scale: flat arrays only. The
//! tree keeps no copy of the points: it holds an order of the triangle
//! indices (4 bytes per triangle) and nodes of 32 bytes with `f32` boxes.
//! The boxes are exact, since every point is `f32` already. The points and
//! triangles are passed in again for each cast.
//!
//! Construction: top-down, splitting each node at the median centroid along
//! the longest axis of its centroid bounds; leaves hold up to [`LEAF_SIZE`]
//! triangles. Traversal: ray/box slab test in `f64`, nearer child first,
//! pruning boxes farther than the best hit so far. Box searches
//! ([`TriangleBvh::overlapping`]) visit every triangle whose box meets a
//! given box, for the Inspector's crossing test. [`TriangleBvh::ray_hits`]
//! gives every hit along a ray, for inside tests by counting crossings;
//! [`TriangleBvh::nearest`] the nearest point of the mesh within a reach,
//! boxes farther than the best so far pruned, for distance fields.

use glam::DVec3;

use crate::closest::closest_on_triangle;
use crate::pick::{RayHit, corners, ray_triangle};

/// The nearest point of a mesh to a point ([`TriangleBvh::nearest`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nearest {
    /// The display triangle it lies on.
    pub triangle: u32,
    /// The point, mm.
    pub point: DVec3,
    /// Its barycentric shares of the triangle's three corners.
    pub shares: [f64; 3],
    /// Its distance, mm.
    pub distance: f64,
}

/// Most triangles per leaf.
pub const LEAF_SIZE: usize = 8;

/// One node: its box, and either its triangles (a leaf) or its children.
#[derive(Debug, Clone, Copy, Default)]
struct Node {
    min: [f32; 3],
    max: [f32; 3],
    /// Leaf: the first of its triangles in `order`. Interior: the left
    /// child; the right child is `first + 1`.
    first: u32,
    /// Leaf: its triangle count (> 0). Interior: 0.
    count: u32,
}

/// A BVH over display triangles.
#[derive(Debug, Clone, Default)]
pub struct TriangleBvh {
    /// Triangle indices, in leaf order.
    order: Vec<u32>,
    nodes: Vec<Node>,
}

impl TriangleBvh {
    /// Builds the hierarchy over `triangles` (three indices into `points`
    /// each).
    pub fn build(points: &[[f32; 3]], triangles: &[u32]) -> Self {
        let n = triangles.len() / 3;
        let mut order: Vec<u32> = (0..n as u32).collect();
        let centroids: Vec<[f32; 3]> = (0..n)
            .map(|t| {
                let c = |k: usize| points[triangles[t * 3 + k] as usize];
                let (a, b, d) = (c(0), c(1), c(2));
                [0, 1, 2]
                    .map(|i| ((f64::from(a[i]) + f64::from(b[i]) + f64::from(d[i])) / 3.0) as f32)
            })
            .collect();
        let mut nodes = Vec::with_capacity(2 * n / LEAF_SIZE + 1);
        if n > 0 {
            nodes.push(Node::default());
            // (node, start, end) still to split.
            let mut todo = vec![(0usize, 0usize, n)];
            while let Some((index, start, end)) = todo.pop() {
                let (mut min, mut max) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                let (mut cmin, mut cmax) = (min, max);
                for &t in &order[start..end] {
                    for k in 0..3 {
                        let p = points[triangles[t as usize * 3 + k] as usize];
                        for i in 0..3 {
                            min[i] = min[i].min(p[i]);
                            max[i] = max[i].max(p[i]);
                        }
                    }
                    let c = centroids[t as usize];
                    for i in 0..3 {
                        cmin[i] = cmin[i].min(c[i]);
                        cmax[i] = cmax[i].max(c[i]);
                    }
                }
                let count = end - start;
                if count <= LEAF_SIZE {
                    nodes[index] = Node {
                        min,
                        max,
                        first: start as u32,
                        count: count as u32,
                    };
                    continue;
                }
                let extent = [0, 1, 2].map(|i| cmax[i] - cmin[i]);
                let axis = if extent[0] >= extent[1] && extent[0] >= extent[2] {
                    0
                } else if extent[1] >= extent[2] {
                    1
                } else {
                    2
                };
                let half = count / 2;
                order[start..end].select_nth_unstable_by(half, |&a, &b| {
                    centroids[a as usize][axis].total_cmp(&centroids[b as usize][axis])
                });
                let left = nodes.len();
                nodes.push(Node::default());
                nodes.push(Node::default());
                nodes[index] = Node {
                    min,
                    max,
                    first: left as u32,
                    count: 0,
                };
                todo.push((left + 1, start + half, end));
                todo.push((left, start, start + half));
            }
        }
        Self { order, nodes }
    }

    /// Number of triangles indexed.
    pub fn triangle_count(&self) -> usize {
        self.order.len()
    }

    /// Bytes the tree holds (not counting the points and triangles).
    pub fn bytes(&self) -> usize {
        self.order.len() * 4 + self.nodes.len() * std::mem::size_of::<Node>()
    }

    /// The nearest triangle hit in front of `origin` along `dir`. `points`
    /// and `triangles` must be those the tree was built over.
    pub fn ray_cast(
        &self,
        points: &[[f32; 3]],
        triangles: &[u32],
        origin: DVec3,
        dir: DVec3,
    ) -> Option<RayHit> {
        let dir = dir.try_normalize()?;
        if self.nodes.is_empty() {
            return None;
        }
        let inv = DVec3::ONE / dir;
        let mut best: Option<RayHit> = None;
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            let Some(t_box) = slab(origin, inv, node.min, node.max) else {
                continue;
            };
            if best.is_some_and(|b| t_box > b.t) {
                continue;
            }
            if node.count > 0 {
                let leaf = node.first as usize..(node.first + node.count) as usize;
                for &t in &self.order[leaf] {
                    if let Some(d) = ray_triangle(origin, dir, corners(points, triangles, t))
                        && best.is_none_or(|b| d < b.t)
                    {
                        best = Some(RayHit {
                            t: d,
                            point: origin + dir * d,
                            triangle: t,
                        });
                    }
                }
            } else {
                stack.push(node.first + 1);
                stack.push(node.first);
            }
        }
        best
    }
}

impl TriangleBvh {
    /// Every triangle hit along the ray from `origin` along `dir`, in front
    /// of it: the distance and the triangle, in no order.
    pub fn ray_hits(
        &self,
        points: &[[f32; 3]],
        triangles: &[u32],
        origin: DVec3,
        dir: DVec3,
    ) -> Vec<(f64, u32)> {
        let mut hits = Vec::new();
        let Some(dir) = dir.try_normalize() else {
            return hits;
        };
        if self.nodes.is_empty() {
            return hits;
        }
        let inv = DVec3::ONE / dir;
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            if slab(origin, inv, node.min, node.max).is_none() {
                continue;
            }
            if node.count > 0 {
                let leaf = node.first as usize..(node.first + node.count) as usize;
                for &t in &self.order[leaf] {
                    if let Some(d) = ray_triangle(origin, dir, corners(points, triangles, t)) {
                        hits.push((d, t));
                    }
                }
            } else {
                stack.push(node.first + 1);
                stack.push(node.first);
            }
        }
        hits
    }

    /// The point of the mesh nearest `p`, if one lies within `reach`.
    pub fn nearest(
        &self,
        points: &[[f32; 3]],
        triangles: &[u32],
        p: DVec3,
        reach: f64,
    ) -> Option<Nearest> {
        if self.nodes.is_empty() {
            return None;
        }
        // Squared distance from `p` to a box.
        let to_box = |min: [f32; 3], max: [f32; 3]| {
            (0..3)
                .map(|k| {
                    let (lo, hi) = (f64::from(min[k]), f64::from(max[k]));
                    let d = (lo - p[k]).max(p[k] - hi).max(0.0);
                    d * d
                })
                .sum::<f64>()
        };
        let mut best: Option<Nearest> = None;
        let mut limit = reach * reach;
        let mut stack = vec![(0u32, to_box(self.nodes[0].min, self.nodes[0].max))];
        while let Some((i, d2)) = stack.pop() {
            if d2 > limit {
                continue;
            }
            let node = self.nodes[i as usize];
            if node.count > 0 {
                let leaf = node.first as usize..(node.first + node.count) as usize;
                for &t in &self.order[leaf] {
                    let [a, b, c] = corners(points, triangles, t);
                    let (q, shares) = closest_on_triangle(p, a, b, c);
                    let e = (q - p).length_squared();
                    if e <= limit {
                        limit = e;
                        best = Some(Nearest {
                            triangle: t,
                            point: q,
                            shares,
                            distance: e.sqrt(),
                        });
                    }
                }
            } else {
                // The nearer child last, so it is searched first.
                let (l, r) = (node.first, node.first + 1);
                let dl = to_box(self.nodes[l as usize].min, self.nodes[l as usize].max);
                let dr = to_box(self.nodes[r as usize].min, self.nodes[r as usize].max);
                if dl <= dr {
                    stack.push((r, dr));
                    stack.push((l, dl));
                } else {
                    stack.push((l, dl));
                    stack.push((r, dr));
                }
            }
        }
        best
    }

    /// Calls `visit` with every triangle whose box meets the box `lo`–`hi`
    /// (touching counts). `points` and `triangles` must be those the tree
    /// was built over.
    pub fn overlapping(
        &self,
        points: &[[f32; 3]],
        triangles: &[u32],
        lo: [f32; 3],
        hi: [f32; 3],
        mut visit: impl FnMut(u32),
    ) {
        let meets =
            |min: [f32; 3], max: [f32; 3]| (0..3).all(|i| min[i] <= hi[i] && max[i] >= lo[i]);
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            if !meets(node.min, node.max) {
                continue;
            }
            if node.count > 0 {
                let leaf = node.first as usize..(node.first + node.count) as usize;
                for &t in &self.order[leaf] {
                    let k = t as usize * 3;
                    let (mut a, mut b) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                    for c in &triangles[k..k + 3] {
                        let p = points[*c as usize];
                        for j in 0..3 {
                            a[j] = a[j].min(p[j]);
                            b[j] = b[j].max(p[j]);
                        }
                    }
                    if meets(a, b) {
                        visit(t);
                    }
                }
            } else {
                stack.push(node.first + 1);
                stack.push(node.first);
            }
        }
    }
}

/// Rounding allowance for the slab test: 2γ₃, γₙ = nε / (1 − nε) (Pharr,
/// Jakob and Humphreys, *Physically Based Rendering*, 3rd ed., §3.9.2). Each
/// axis's far distance is widened by it, so a ray meeting a box exactly on
/// a face, as one landing on a shared edge does, is never rounded away.
const SLAB_WIDEN: f64 = 1.0 + 2.0 * (3.0 * f64::EPSILON / (1.0 - 3.0 * f64::EPSILON));

/// Ray/box slab test. Returns the entry distance (≥ 0) if the ray hits the
/// box. Axes where the ray direction is zero are handled explicitly, so a
/// ray lying exactly in a box face plane (common with flat, axis-aligned
/// geometry) never produces `0 × ∞ = NaN`.
fn slab(origin: DVec3, inv: DVec3, min: [f32; 3], max: [f32; 3]) -> Option<f64> {
    let mut tmin = 0.0f64;
    let mut tmax = f64::INFINITY;
    for axis in 0..3 {
        let (o, i) = (origin[axis], inv[axis]);
        let (lo, hi) = (f64::from(min[axis]), f64::from(max[axis]));
        if i.is_infinite() {
            // Direction component is zero: the ray must already be within
            // the slab.
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o) * i, (hi - o) * i);
        tmin = tmin.max(a.min(b));
        tmax = tmax.min(a.max(b) * SLAB_WIDEN);
        if tmax < tmin {
            return None;
        }
    }
    Some(tmin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pick::ray_cast_triangles;

    /// A wavy grid of `n × n` squares, two triangles each.
    fn grid(n: u32) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut p = Vec::new();
        for j in 0..=n {
            for i in 0..=n {
                let (x, y) = (i as f32, j as f32);
                p.push([x, y, (x * 0.7).sin() * (y * 0.4).cos() * 2.0]);
            }
        }
        let mut t = Vec::new();
        let at = |i: u32, j: u32| j * (n + 1) + i;
        for j in 0..n {
            for i in 0..n {
                t.extend([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
                t.extend([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        (p, t)
    }

    #[test]
    fn the_tree_matches_a_scan_of_every_triangle() {
        let (p, t) = grid(40);
        let bvh = TriangleBvh::build(&p, &t);
        assert_eq!(bvh.triangle_count(), 3200);
        let mut hits = 0;
        for k in 0..400 {
            let o = DVec3::new(f64::from(k % 43), f64::from(k * 7 % 41), 10.0);
            let d = DVec3::new(0.05 * f64::from(k % 5) - 0.1, 0.03, -1.0);
            // The same distance; on a shared edge either triangle may be named.
            let a = bvh.ray_cast(&p, &t, o, d).map(|h| h.t);
            let b = ray_cast_triangles(&p, &t, o, d).map(|h| h.t);
            assert_eq!(a, b, "ray {k}");
            hits += usize::from(a.is_some());
        }
        assert!(hits > 300, "most rays land on the grid");
    }

    #[test]
    fn box_searches_find_what_a_scan_finds() {
        let (p, t) = grid(30);
        let bvh = TriangleBvh::build(&p, &t);
        for (lo, hi) in [
            ([3.5, 7.2, -5.0], [6.1, 9.0, 5.0]),
            ([0.0, 0.0, 1.0], [30.0, 30.0, 1.5]),
            ([40.0, 40.0, 0.0], [41.0, 41.0, 1.0]),
        ] {
            let mut found = Vec::new();
            bvh.overlapping(&p, &t, lo, hi, |x| found.push(x));
            found.sort_unstable();
            let scan: Vec<u32> = (0..(t.len() / 3) as u32)
                .filter(|&x| {
                    let c = |k: usize| p[t[x as usize * 3 + k] as usize];
                    (0..3).all(|i| {
                        let v = [c(0)[i], c(1)[i], c(2)[i]];
                        v.iter().cloned().fold(f32::INFINITY, f32::min) <= hi[i]
                            && v.iter().cloned().fold(f32::NEG_INFINITY, f32::max) >= lo[i]
                    })
                })
                .collect();
            assert_eq!(found, scan);
        }
    }

    #[test]
    fn sideways_and_empty() {
        let (p, t) = grid(4);
        let bvh = TriangleBvh::build(&p, &t);
        // From beside the grid, level with it, along +X: may hit a wave, as
        // the scan does.
        let o = DVec3::new(-5.0, 2.5, 0.0);
        assert_eq!(
            bvh.ray_cast(&p, &t, o, DVec3::X).map(|h| h.t),
            ray_cast_triangles(&p, &t, o, DVec3::X).map(|h| h.t)
        );
        assert!(bvh.ray_cast(&p, &t, o, DVec3::ZERO).is_none());
        let empty = TriangleBvh::build(&[], &[]);
        assert!(empty.ray_cast(&[], &[], DVec3::ZERO, DVec3::Z).is_none());
        assert_eq!(empty.bytes(), 0);
    }

    #[test]
    fn nearest_and_every_hit_agree_with_a_scan() {
        // Two 10 mm plates, 5 mm apart.
        let mut p: Vec<[f32; 3]> = Vec::new();
        let mut t = Vec::new();
        for z in [0.0f32, 5.0] {
            let b = p.len() as u32;
            p.extend([
                [0.0, 0.0, z],
                [10.0, 0.0, z],
                [10.0, 10.0, z],
                [0.0, 10.0, z],
            ]);
            t.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
        let bvh = TriangleBvh::build(&p, &t);
        let n = bvh
            .nearest(&p, &t, DVec3::new(3.0, 4.0, 1.0), 100.0)
            .unwrap();
        assert!((n.distance - 1.0).abs() < 1e-12 && n.point.z == 0.0);
        let far = bvh.nearest(&p, &t, DVec3::new(3.0, 4.0, 2.4), 2.0);
        assert!(far.is_none_or(|n| n.distance <= 2.0));
        assert!(
            bvh.nearest(&p, &t, DVec3::new(3.0, 4.0, 20.0), 1.0)
                .is_none(),
            "out of reach"
        );
        let hits = bvh.ray_hits(&p, &t, DVec3::new(3.3, 4.1, -1.0), DVec3::Z);
        let mut d: Vec<f64> = hits.iter().map(|h| h.0).collect();
        d.sort_by(f64::total_cmp);
        assert_eq!(d, [1.0, 6.0]);
    }
}
