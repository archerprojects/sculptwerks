//! SculptWerks — spatial nodes | v0.0.7 | Friday 13 November 2026
//!
//! The sculpt mesh's triangles in groups that lie together (production
//! notes §4.1): each node holds 5,000 to 10,000 triangles and the box round
//! them. They are made by halving the triangles at the median of their
//! centres along the longest side of their box, again and again, until each
//! group is at most [`LEAF_MAX`] (Blender's sculpt nodes are made the same
//! way). Only the nodes are kept, not the tree above them: a ray or a brush
//! tests a few hundred boxes, which costs less than walking a tree.
//!
//! A node's box only grows while a stroke goes on ([`Node::grow`]) and is
//! made tight again after it ([`refit`]). A node that dynamic topology has
//! filled past twice [`LEAF_MAX`] is halved ([`split_full`]).
//!
//! Each node says what has changed in it since the canvas last uploaded it:
//! its shape ([`Node::changed`]) or its list of triangles as well
//! ([`Node::topology_changed`]).

use rayon::prelude::*;
use werks_geom::DVec3;

use crate::mesh::{DEAD, SculptMesh, dvec};

/// The most triangles a node is made with.
pub const LEAF_MAX: usize = 10_000;

/// A group of triangles lying together, and their box.
#[derive(Debug, Clone, Default)]
pub struct Node {
    /// The box's low corner.
    pub lo: [f32; 3],
    /// The box's high corner.
    pub hi: [f32; 3],
    /// The node's live triangles.
    pub tris: Vec<u32>,
    /// Its points moved since it was last uploaded.
    pub changed: bool,
    /// Its list of triangles changed since it was last uploaded.
    pub topology_changed: bool,
    /// Its box grew while points moved and may be loose.
    pub loose: bool,
}

impl Node {
    fn empty() -> Self {
        Self {
            lo: [f32::INFINITY; 3],
            hi: [f32::NEG_INFINITY; 3],
            ..Self::default()
        }
    }

    /// Grows the box to hold `p`.
    pub fn grow(&mut self, p: [f32; 3]) {
        for (k, &x) in p.iter().enumerate() {
            self.lo[k] = self.lo[k].min(x);
            self.hi[k] = self.hi[k].max(x);
        }
    }

    /// The distance from `c` to the box; 0 inside.
    pub fn distance_to(&self, c: DVec3) -> f64 {
        let (lo, hi) = (dvec(self.lo), dvec(self.hi));
        (lo - c).max(c - hi).max(DVec3::ZERO).length()
    }

    /// Where the ray from `origin` in `dir` enters the box (0 when it
    /// starts inside), if it reaches it.
    pub fn ray_entry(&self, origin: DVec3, dir: DVec3) -> Option<f64> {
        let (lo, hi) = (dvec(self.lo), dvec(self.hi));
        let (mut near, mut far) = (0.0f64, f64::INFINITY);
        for k in 0..3 {
            if dir[k] == 0.0 {
                if origin[k] < lo[k] || origin[k] > hi[k] {
                    return None;
                }
                continue;
            }
            let inv = 1.0 / dir[k];
            let (a, b) = ((lo[k] - origin[k]) * inv, (hi[k] - origin[k]) * inv);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return None;
            }
        }
        Some(near)
    }
}

/// Splits `m`'s live triangles into nodes, each marked changed.
pub(crate) fn build(m: &mut SculptMesh) {
    let live: Vec<u32> = (0..m.tris.len() as u32)
        .filter(|&t| m.tris[t as usize][0] != DEAD)
        .collect();
    let centres: Vec<[f32; 3]> = m.tris.par_iter().map(|t| centre(m, t)).collect();
    let mut groups = Vec::new();
    halve(live, &centres, &mut groups);
    if groups.is_empty() {
        groups.push(Vec::new());
    }
    m.nodes = groups
        .into_iter()
        .map(|tris| Node {
            tris,
            changed: true,
            topology_changed: true,
            ..Node::empty()
        })
        .collect();
    for (i, node) in m.nodes.iter().enumerate() {
        for (slot, &t) in node.tris.iter().enumerate() {
            m.tri_node[t as usize] = i as u32;
            m.tri_slot[t as usize] = slot as u32;
        }
    }
    let all: Vec<u32> = (0..m.nodes.len() as u32).collect();
    refit(m, &all);
}

/// A live triangle's centre; the origin for a dead one.
fn centre(m: &SculptMesh, t: &[u32; 3]) -> [f32; 3] {
    if t[0] == DEAD {
        return [0.0; 3];
    }
    let s = dvec(m.pos[t[0] as usize]) + dvec(m.pos[t[1] as usize]) + dvec(m.pos[t[2] as usize]);
    (s / 3.0).as_vec3().to_array()
}

/// Halves `tris` at the median of their centres along the longest side of
/// the centres' box until each part is at most [`LEAF_MAX`].
fn halve(mut tris: Vec<u32>, centres: &[[f32; 3]], out: &mut Vec<Vec<u32>>) {
    if tris.len() <= LEAF_MAX {
        if !tris.is_empty() {
            out.push(tris);
        }
        return;
    }
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for &t in &tris {
        let c = centres[t as usize];
        for k in 0..3 {
            lo[k] = lo[k].min(c[k]);
            hi[k] = hi[k].max(c[k]);
        }
    }
    let axis = (0..3)
        .max_by(|&a, &b| (hi[a] - lo[a]).total_cmp(&(hi[b] - lo[b])))
        .unwrap_or(0);
    let mid = tris.len() / 2;
    tris.select_nth_unstable_by(mid, |&a, &b| {
        centres[a as usize][axis].total_cmp(&centres[b as usize][axis])
    });
    let upper = tris.split_off(mid);
    halve(tris, centres, out);
    halve(upper, centres, out);
}

/// Makes the boxes of nodes `which` tight round their triangles.
pub fn refit(m: &mut SculptMesh, which: &[u32]) {
    let boxes: Vec<(u32, [f32; 3], [f32; 3])> = which
        .par_iter()
        .map(|&i| {
            let mut b = Node::empty();
            for &t in &m.nodes[i as usize].tris {
                for &v in &m.tris[t as usize] {
                    b.grow(m.pos[v as usize]);
                }
            }
            (i, b.lo, b.hi)
        })
        .collect();
    for (i, lo, hi) in boxes {
        let n = &mut m.nodes[i as usize];
        n.lo = lo;
        n.hi = hi;
    }
}

/// Halves every node holding more than twice [`LEAF_MAX`] triangles, the
/// new halves marked changed. Returns whether any was halved.
pub fn split_full(m: &mut SculptMesh) -> bool {
    let full: Vec<u32> = (0..m.nodes.len() as u32)
        .filter(|&i| m.nodes[i as usize].tris.len() > 2 * LEAF_MAX)
        .collect();
    if full.is_empty() {
        return false;
    }
    let centres: Vec<[f32; 3]> = m.tris.par_iter().map(|t| centre(m, t)).collect();
    for i in full {
        let tris = std::mem::take(&mut m.nodes[i as usize].tris);
        let mut parts = Vec::new();
        halve(tris, &centres, &mut parts);
        let mut touched = Vec::new();
        for (k, part) in parts.into_iter().enumerate() {
            // The first part keeps the node's number, so numbers kept by
            // undo still name a node.
            let id = if k == 0 {
                i
            } else {
                m.nodes.push(Node::empty());
                (m.nodes.len() - 1) as u32
            };
            for (slot, &t) in part.iter().enumerate() {
                m.tri_node[t as usize] = id;
                m.tri_slot[t as usize] = slot as u32;
            }
            let node = &mut m.nodes[id as usize];
            node.tris = part;
            node.changed = true;
            node.topology_changed = true;
            touched.push(id);
        }
        refit(m, &touched);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::tests::grid;

    #[test]
    fn nodes_hold_five_to_ten_thousand_triangles() {
        let m = grid(200); // 80,000 triangles
        assert!(m.nodes().len() >= 8);
        for n in m.nodes() {
            assert!(
                (LEAF_MAX / 2..=LEAF_MAX).contains(&n.tris.len()),
                "{}",
                n.tris.len()
            );
        }
        assert_eq!(m.live_triangle_count(), 80_000);
        for (i, n) in m.nodes().iter().enumerate() {
            for &t in &n.tris {
                assert_eq!(m.node_of(t), i as u32);
                for &v in &m.triangle(t) {
                    let p = m.position(v);
                    for (k, &x) in p.iter().enumerate() {
                        assert!(n.lo[k] <= x && x <= n.hi[k]);
                    }
                }
            }
        }
    }

    #[test]
    fn rays_enter_boxes() {
        let n = Node {
            lo: [0.0; 3],
            hi: [1.0; 3],
            ..Node::default()
        };
        let o = DVec3::new(0.5, 0.5, 5.0);
        assert_eq!(n.ray_entry(o, DVec3::NEG_Z), Some(4.0));
        assert_eq!(n.ray_entry(o, DVec3::Z), None);
        assert_eq!(n.ray_entry(DVec3::splat(0.5), DVec3::X), Some(0.0));
        assert_eq!(n.distance_to(DVec3::new(3.0, 0.5, 0.5)), 2.0);
    }
}
