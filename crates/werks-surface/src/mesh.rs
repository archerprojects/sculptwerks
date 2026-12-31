//! SculptWerks — the sculpt mesh | v0.0.9 | Saturday 14 November 2026
//!
//! The surface tier's mesh (production notes §4.1): triangles over points,
//! with each point's triangles kept, so a brush finds a point's neighbours
//! and a stroke changes only what it reaches. Positions are `f32`
//! millimetres; every computation runs in `f64` (production notes §2 item 8).
//!
//! **Spatial nodes** (`nodes.rs`) hold the triangles in groups of about
//! 5,000 to 10,000 that lie together, each with its box; a ray or a brush
//! looks only in the nodes it reaches, and the canvas uploads only the nodes
//! a stroke changed.
//!
//! **Changes** go through [`SculptMesh::move_point`],
//! [`SculptMesh::add_point`], [`SculptMesh::add_triangle`] and
//! [`SculptMesh::kill_triangle`], each recorded in the stroke's log
//! (`undo.rs`) so the stroke undoes in one step. Arrays are only appended
//! to during a stroke: a removed triangle is marked dead in place and a
//! point left with no triangles stays, unused, until the mesh is written
//! back (`convert.rs`).
//!
//! **The sculpt mask** ([`SculptMesh::mask`]): 0 (free) to 1 (held) per
//! point, from the object's raw mesh; brushes move a point by its falloff
//! times one less its mask. Set through [`SculptMesh::set_mask`], noted for
//! undo like a move.
//!
//! **Its source.** Each point and triangle keeps the raw mesh point and
//! face it stands for, so a stroke's changes are carried to the scene's
//! mesh as they are made (`convert.rs`).

use werks_geom::DVec3;
use werks_geom::pick::ray_triangle;
use werks_mesh::raw::NOT_IN;

use crate::nodes::Node;
use crate::undo::StrokeLog;

/// A dead triangle's corners.
pub const DEAD: u32 = u32::MAX;

/// All three edges of a triangle are edges of its face.
pub const ALL_REAL: u8 = 7;

/// A point as `f64`.
pub fn dvec(p: [f32; 3]) -> DVec3 {
    DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// A point as stored.
pub fn fvec(p: DVec3) -> [f32; 3] {
    p.as_vec3().to_array()
}

/// A vertex group as the sculpt mesh holds it: its name and a weight per
/// point, [`NOT_IN`] where the point is not in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    /// The group's name.
    pub name: String,
    /// One weight per point.
    pub weights: Vec<f32>,
}

/// The nearest triangle along a ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// The triangle.
    pub triangle: u32,
    /// The ray parameter.
    pub t: f64,
    /// The point hit.
    pub point: DVec3,
}

/// The surface tier's mesh.
#[derive(Debug, Clone)]
pub struct SculptMesh {
    /// The object's name.
    pub name: String,
    pub(crate) pos: Vec<[f32; 3]>,
    pub(crate) tris: Vec<[u32; 3]>,
    /// Per triangle, which edges are edges of its face: bit `k` for the
    /// edge opposite corner `k`.
    pub(crate) real: Vec<u8>,
    /// Each point's live triangles.
    pub(crate) point_tris: Vec<Vec<u32>>,
    /// Each triangle's node.
    pub(crate) tri_node: Vec<u32>,
    /// Each live triangle's place in its node's list.
    pub(crate) tri_slot: Vec<u32>,
    pub(crate) nodes: Vec<Node>,
    pub(crate) groups: Vec<Group>,
    /// The sculpt mask, one per point.
    pub(crate) mask: Vec<f32>,
    /// Each point's raw mesh point.
    pub(crate) raw_point: Vec<u32>,
    /// Each triangle's raw mesh face (`u32::MAX`: none yet).
    pub(crate) raw_face: Vec<u32>,
    /// Whether every raw face is one triangle here, so topology may change
    /// (dynamic topology).
    pub(crate) triangulated: bool,
    /// A mark per point for gathering without repeats, and the mark in use.
    mark: Vec<u32>,
    epoch: u32,
    /// A mark per triangle, and the mark in use.
    tri_mark: Vec<u32>,
    tri_epoch: u32,
    /// Points moved or added since the canvas last took them.
    dirty: Vec<u32>,
    /// Points whose mask changed since the canvas last took them.
    dirty_mask: Vec<u32>,
}

impl SculptMesh {
    /// A mesh of `pos` and `tris`, every triangle's edges real, split into
    /// nodes; the raw mesh's points and faces are taken as the same.
    pub fn from_triangles(name: &str, pos: Vec<[f32; 3]>, tris: Vec<[u32; 3]>) -> Self {
        let n = tris.len();
        let real = vec![ALL_REAL; n];
        let raw_point = (0..pos.len() as u32).collect();
        let raw_face = (0..n as u32).collect();
        let mask = vec![0.0; pos.len()];
        Self::assemble(
            name,
            pos,
            tris,
            real,
            raw_point,
            raw_face,
            Vec::new(),
            mask,
            true,
        )
    }

    /// Puts a mesh together: points' triangles, nodes, marks.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn assemble(
        name: &str,
        pos: Vec<[f32; 3]>,
        tris: Vec<[u32; 3]>,
        real: Vec<u8>,
        raw_point: Vec<u32>,
        raw_face: Vec<u32>,
        groups: Vec<Group>,
        mask: Vec<f32>,
        triangulated: bool,
    ) -> Self {
        let points = pos.len();
        let n = tris.len();
        let mut m = Self {
            name: name.to_owned(),
            pos,
            tris,
            real,
            point_tris: Vec::new(),
            tri_node: vec![0; n],
            tri_slot: vec![0; n],
            nodes: Vec::new(),
            groups,
            mask,
            raw_point,
            raw_face,
            triangulated,
            mark: vec![0; points],
            epoch: 0,
            tri_mark: Vec::new(),
            tri_epoch: 0,
            dirty: Vec::new(),
            dirty_mask: Vec::new(),
        };
        m.rebuild_point_tris();
        crate::nodes::build(&mut m);
        m
    }

    /// Works out every point's triangles again.
    pub(crate) fn rebuild_point_tris(&mut self) {
        let mut count = vec![0u32; self.pos.len()];
        for t in &self.tris {
            if t[0] != DEAD {
                for &v in t {
                    count[v as usize] += 1;
                }
            }
        }
        let mut lists: Vec<Vec<u32>> = count
            .iter()
            .map(|&c| Vec::with_capacity(c as usize))
            .collect();
        for (i, t) in self.tris.iter().enumerate() {
            if t[0] != DEAD {
                for &v in t {
                    lists[v as usize].push(i as u32);
                }
            }
        }
        self.point_tris = lists;
    }

    /// Number of points, used or not.
    pub fn point_count(&self) -> usize {
        self.pos.len()
    }

    /// Number of triangles, live or dead.
    pub fn triangle_count(&self) -> usize {
        self.tris.len()
    }

    /// Number of live triangles.
    pub fn live_triangle_count(&self) -> usize {
        self.nodes.iter().map(|n| n.tris.len()).sum()
    }

    /// Point `v`'s position.
    pub fn position(&self, v: u32) -> [f32; 3] {
        self.pos[v as usize]
    }

    /// Every point's position.
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.pos
    }

    /// Point `v` as `f64`.
    pub fn at(&self, v: u32) -> DVec3 {
        dvec(self.pos[v as usize])
    }

    /// Triangle `t`'s corners; [`DEAD`] first when it is dead.
    pub fn triangle(&self, t: u32) -> [u32; 3] {
        self.tris[t as usize]
    }

    /// Whether triangle `t` is live.
    pub fn is_live(&self, t: u32) -> bool {
        self.tris[t as usize][0] != DEAD
    }

    /// Triangle `t`'s real-edge bits.
    pub fn real_edges(&self, t: u32) -> u8 {
        self.real[t as usize]
    }

    /// Point `v`'s live triangles.
    pub fn point_triangles(&self, v: u32) -> &[u32] {
        &self.point_tris[v as usize]
    }

    /// The nodes.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// Triangle `t`'s node.
    pub fn node_of(&self, t: u32) -> u32 {
        self.tri_node[t as usize]
    }

    /// The vertex groups.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Whether topology may change: every raw face is one triangle.
    pub fn is_triangulated(&self) -> bool {
        self.triangulated
    }

    /// Triangle `t`'s area vector (twice its area, along its normal).
    pub fn area_vector(&self, t: u32) -> DVec3 {
        let [a, b, c] = self.tris[t as usize];
        let (a, b, c) = (self.at(a), self.at(b), self.at(c));
        (b - a).cross(c - a)
    }

    /// Point `v`'s normal: its triangles' area vectors summed; zero for an
    /// unused point.
    pub fn point_normal(&self, v: u32) -> DVec3 {
        self.point_tris[v as usize]
            .iter()
            .map(|&t| self.area_vector(t))
            .sum::<DVec3>()
            .normalize_or_zero()
    }

    /// The points joined to `v` by an edge, each once, into `out`.
    pub fn neighbours(&self, v: u32, out: &mut Vec<u32>) {
        out.clear();
        for &t in &self.point_tris[v as usize] {
            for &w in &self.tris[t as usize] {
                if w != v && !out.contains(&w) {
                    out.push(w);
                }
            }
        }
    }

    /// The number of live triangles with edge `v`–`w`.
    pub fn edge_triangles(&self, v: u32, w: u32) -> usize {
        self.point_tris[v as usize]
            .iter()
            .filter(|&&t| self.tris[t as usize].contains(&w))
            .count()
    }

    /// Whether `v` lies on an open edge of the surface (an edge of one
    /// triangle).
    pub fn is_boundary(&self, v: u32) -> bool {
        let mut n = Vec::new();
        self.neighbours(v, &mut n);
        n.iter().any(|&w| self.edge_triangles(v, w) == 1)
    }

    /// The nearest live triangle along the ray from `origin` in `dir`,
    /// either side facing.
    pub fn ray_cast(&self, origin: DVec3, dir: DVec3) -> Option<Hit> {
        let mut order: Vec<(f64, usize)> = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| !n.tris.is_empty())
            .filter_map(|(i, n)| n.ray_entry(origin, dir).map(|t| (t, i)))
            .collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<Hit> = None;
        for (entry, i) in order {
            if best.is_some_and(|b| b.t < entry) {
                break;
            }
            for &t in &self.nodes[i].tris {
                let [a, b, c] = self.tris[t as usize];
                if let Some(d) = ray_triangle(origin, dir, [self.at(a), self.at(b), self.at(c)])
                    && best.is_none_or(|b| d < b.t)
                {
                    best = Some(Hit {
                        triangle: t,
                        t: d,
                        point: origin + dir * d,
                    });
                }
            }
        }
        best
    }

    /// The nodes whose boxes reach within `r` of `c`.
    pub fn nodes_near(&self, c: DVec3, r: f64) -> Vec<u32> {
        (0..self.nodes.len() as u32)
            .filter(|&i| {
                let n = &self.nodes[i as usize];
                !n.tris.is_empty() && n.distance_to(c) <= r
            })
            .collect()
    }

    /// The points of live triangles within `r` of `c`, each once.
    pub fn points_near(&mut self, c: DVec3, r: f64) -> Vec<u32> {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.mark.fill(0);
            self.epoch = 1;
        }
        let r2 = r * r;
        let mut out = Vec::new();
        for i in self.nodes_near(c, r) {
            for &t in &self.nodes[i as usize].tris {
                for &v in &self.tris[t as usize] {
                    let m = &mut self.mark[v as usize];
                    if *m != self.epoch {
                        *m = self.epoch;
                        if dvec(self.pos[v as usize]).distance_squared(c) <= r2 {
                            out.push(v);
                        }
                    }
                }
            }
        }
        out
    }

    /// Moves point `v` to `p`, noting its place before in `log`.
    pub fn move_point(&mut self, v: u32, p: [f32; 3], log: &mut StrokeLog) {
        log.note_move(v, self.pos[v as usize]);
        self.pos[v as usize] = p;
    }

    /// Adds a point at `p` with `weights` (one per group) and `mask`,
    /// returning it. It has no raw point until the stroke is carried to the
    /// raw mesh.
    pub fn add_point(&mut self, p: [f32; 3], weights: &[f32], mask: f32) -> u32 {
        let v = self.pos.len() as u32;
        self.pos.push(p);
        self.mask.push(mask);
        if mask > 0.0 {
            self.dirty_mask.push(v);
        }
        self.point_tris.push(Vec::new());
        self.mark.push(0);
        self.raw_point.push(u32::MAX);
        self.dirty.push(v);
        for (g, group) in self.groups.iter_mut().enumerate() {
            group
                .weights
                .push(weights.get(g).copied().unwrap_or(NOT_IN));
        }
        v
    }

    /// Adds a live triangle in node `node`, every edge real, returning it.
    pub fn add_triangle(&mut self, corners: [u32; 3], node: u32) -> u32 {
        let t = self.tris.len() as u32;
        self.tris.push(corners);
        self.real.push(ALL_REAL);
        self.tri_node.push(node);
        self.tri_slot.push(0);
        self.raw_face.push(u32::MAX);
        self.link(t);
        t
    }

    /// Makes triangle `t` dead, noting it in `log` when it was there
    /// before the stroke.
    pub fn kill_triangle(&mut self, t: u32, log: &mut StrokeLog) {
        if !self.is_live(t) {
            return;
        }
        log.note_kill(t, self.tris[t as usize], self.tri_node[t as usize]);
        self.unlink(t);
        self.tris[t as usize] = [DEAD; 3];
    }

    /// Puts live triangle `t` into its points' lists and its node.
    pub(crate) fn link(&mut self, t: u32) {
        let corners = self.tris[t as usize];
        for &v in &corners {
            self.point_tris[v as usize].push(t);
        }
        let node = self.tri_node[t as usize] as usize;
        self.tri_slot[t as usize] = self.nodes[node].tris.len() as u32;
        self.nodes[node].tris.push(t);
        self.nodes[node].topology_changed = true;
        for &v in &corners {
            self.nodes[node].grow(self.pos[v as usize]);
        }
    }

    /// Takes live triangle `t` out of its points' lists and its node.
    pub(crate) fn unlink(&mut self, t: u32) {
        for &v in &self.tris[t as usize] {
            let list = &mut self.point_tris[v as usize];
            if let Some(i) = list.iter().position(|&x| x == t) {
                list.swap_remove(i);
            }
        }
        let node = self.tri_node[t as usize] as usize;
        let slot = self.tri_slot[t as usize] as usize;
        let list = &mut self.nodes[node].tris;
        list.swap_remove(slot);
        if let Some(&moved) = list.get(slot) {
            self.tri_slot[moved as usize] = slot as u32;
        }
        self.nodes[node].topology_changed = true;
    }

    /// Point `v`'s mask: 0 free, 1 held.
    pub fn mask(&self, v: u32) -> f32 {
        self.mask[v as usize]
    }

    /// Whether any point is masked.
    pub fn has_mask(&self) -> bool {
        self.mask.iter().any(|&m| m > 0.0)
    }

    /// Every point's mask.
    pub fn masks(&self) -> &[f32] {
        &self.mask
    }

    /// Sets point `v`'s mask (clamped to 0–1), noting its value before in
    /// `log`.
    pub fn set_mask(&mut self, v: u32, value: f32, log: &mut StrokeLog) {
        let value = value.clamp(0.0, 1.0);
        let m = &mut self.mask[v as usize];
        if *m != value {
            log.note_mask(v, *m);
            *m = value;
            self.dirty_mask.push(v);
        }
    }

    /// Sets point `v`'s mask with no note, for undo.
    pub(crate) fn put_mask(&mut self, v: u32, value: f32) {
        self.mask[v as usize] = value;
        self.dirty_mask.push(v);
    }

    /// The points whose mask changed since the last call, each once, in
    /// order.
    pub fn take_dirty_mask(&mut self) -> Vec<u32> {
        let mut d = std::mem::take(&mut self.dirty_mask);
        d.sort_unstable();
        d.dedup();
        d.retain(|&v| (v as usize) < self.pos.len());
        d
    }

    /// Point `v`'s weight in each group.
    pub fn weights_of(&self, v: u32) -> Vec<f32> {
        self.groups.iter().map(|g| g.weights[v as usize]).collect()
    }

    /// Drops the points from `n` on (they have no triangles).
    pub(crate) fn truncate_points(&mut self, n: usize) {
        self.pos.truncate(n);
        self.mask.truncate(n);
        self.point_tris.truncate(n);
        self.mark.truncate(n);
        self.raw_point.truncate(n);
        for g in &mut self.groups {
            g.weights.truncate(n);
        }
    }

    /// After `points` moved: their nodes' boxes grow to hold them, and they
    /// are kept for the canvas ([`Self::take_dirty_points`]), which works out
    /// the triangles whose shading changed ([`Self::shading_triangles`]).
    pub fn touch_points(&mut self, points: &[u32]) {
        self.dirty.extend_from_slice(points);
        for &v in points {
            let p = self.pos[v as usize];
            for &t in &self.point_tris[v as usize] {
                let node = &mut self.nodes[self.tri_node[t as usize] as usize];
                node.grow(p);
                node.loose = true;
            }
        }
    }

    /// The live triangles whose display normals change when `points` move:
    /// those round each point and round each of its neighbours, each once.
    /// A neighbour that moved too has its own triangles counted already, so
    /// only the neighbours on the rim of what moved are walked round.
    pub fn shading_triangles(&mut self, points: &[u32]) -> Vec<u32> {
        self.epoch = self.epoch.wrapping_add(1);
        if self.epoch == 0 {
            self.mark.fill(0);
            self.epoch = 1;
        }
        let epoch = self.epoch;
        for &v in points {
            self.mark[v as usize] = epoch;
        }
        if self.tri_mark.len() < self.tris.len() {
            self.tri_mark.resize(self.tris.len(), 0);
        }
        self.tri_epoch = self.tri_epoch.wrapping_add(1);
        if self.tri_epoch == 0 {
            self.tri_mark.fill(0);
            self.tri_epoch = 1;
        }
        let te = self.tri_epoch;
        let mut out = Vec::new();
        for &v in points {
            for i in 0..self.point_tris[v as usize].len() {
                let t = self.point_tris[v as usize][i];
                if self.tri_mark[t as usize] != te {
                    self.tri_mark[t as usize] = te;
                    out.push(t);
                }
                for w in self.tris[t as usize] {
                    if self.mark[w as usize] == epoch {
                        continue;
                    }
                    // A rim neighbour: its triangles, then counted as done.
                    self.mark[w as usize] = epoch;
                    for &t2 in &self.point_tris[w as usize] {
                        if self.tri_mark[t2 as usize] != te {
                            self.tri_mark[t2 as usize] = te;
                            out.push(t2);
                        }
                    }
                }
            }
        }
        out
    }

    /// Live triangle `t`'s place in its node's list.
    pub fn slot_of(&self, t: u32) -> u32 {
        self.tri_slot[t as usize]
    }

    /// Marks nodes `which` for upload, triangles and all, and makes their
    /// boxes tight.
    pub fn touch_nodes(&mut self, which: &[u32]) {
        let mut which = which.to_vec();
        which.sort_unstable();
        which.dedup();
        for &i in &which {
            let n = &mut self.nodes[i as usize];
            n.changed = true;
            n.topology_changed = true;
        }
        crate::nodes::refit(self, &which);
    }

    /// Makes tight again the boxes that grew while points moved.
    pub fn tighten(&mut self) {
        let loose: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|&i| self.nodes[i as usize].loose)
            .collect();
        crate::nodes::refit(self, &loose);
        for &i in &loose {
            self.nodes[i as usize].loose = false;
        }
    }

    /// The nodes changed since the last call, each with whether its list of
    /// triangles changed too; their marks are cleared.
    pub fn take_changed(&mut self) -> Vec<(u32, bool)> {
        let mut out = Vec::new();
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if n.changed || n.topology_changed {
                out.push((i as u32, n.topology_changed));
                n.changed = false;
                n.topology_changed = false;
            }
        }
        out
    }

    /// The points moved or added since the last call, each once, in order;
    /// points since dropped by undo are left out.
    pub fn take_dirty_points(&mut self) -> Vec<u32> {
        let mut d = std::mem::take(&mut self.dirty);
        d.sort_unstable();
        d.dedup();
        d.retain(|&v| (v as usize) < self.pos.len());
        d
    }

    /// Marks every node changed, triangles and all (a new upload).
    pub fn touch_all(&mut self) {
        for n in &mut self.nodes {
            n.changed = true;
            n.topology_changed = true;
        }
    }

    /// The display normal of corner `k` of live triangle `t`: the area
    /// vectors of the triangles round the corner's point whose normals lie
    /// within the angle whose cosine is `cos` of the triangle's own, summed
    /// (production notes §4.8; `cos` below −1 takes every triangle).
    pub fn corner_normal(&self, t: u32, k: usize, own: DVec3, cos: f64) -> DVec3 {
        let v = self.tris[t as usize][k];
        let mut sum = DVec3::ZERO;
        for &u in &self.point_tris[v as usize] {
            let a = self.area_vector(u);
            if own == DVec3::ZERO || own.dot(a.normalize_or_zero()) >= cos {
                sum += a;
            }
        }
        sum.normalize_or_zero()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A flat grid `n × n` cells, 1 mm each, two triangles a cell.
    pub fn grid(n: u32) -> SculptMesh {
        let mut pos = Vec::new();
        for j in 0..=n {
            for i in 0..=n {
                pos.push([i as f32, j as f32, 0.0]);
            }
        }
        let mut tris = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let a = j * (n + 1) + i;
                tris.push([a, a + 1, a + n + 2]);
                tris.push([a, a + n + 2, a + n + 1]);
            }
        }
        SculptMesh::from_triangles("grid", pos, tris)
    }

    #[test]
    fn a_ray_finds_the_nearest_triangle() {
        let m = grid(200);
        let hit = m
            .ray_cast(DVec3::new(50.3, 70.6, 10.0), DVec3::NEG_Z)
            .expect("a hit");
        assert!((hit.point - DVec3::new(50.3, 70.6, 0.0)).length() < 1e-9);
        assert!((hit.t - 10.0).abs() < 1e-9);
        assert!(
            m.ray_cast(DVec3::new(-5.0, 0.0, 10.0), DVec3::NEG_Z)
                .is_none()
        );
    }

    #[test]
    fn points_near_a_place_are_gathered_once() {
        let mut m = grid(50);
        let found = m.points_near(DVec3::new(25.0, 25.0, 0.0), 2.0);
        // The lattice points within 2 mm of a lattice point: 13.
        assert_eq!(found.len(), 13);
        let again = m.points_near(DVec3::new(25.0, 25.0, 0.0), 2.0);
        assert_eq!(again.len(), 13);
    }

    #[test]
    fn shading_triangles_are_the_two_rings() {
        let mut m = grid(30);
        let moved: Vec<u32> = vec![100, 101, 102, 131, 132, 133, 500];
        let mut got = m.shading_triangles(&moved);
        got.sort_unstable();
        let mut want = Vec::new();
        for &v in &moved {
            for &t in m.point_triangles(v) {
                for w in m.triangle(t) {
                    want.extend_from_slice(m.point_triangles(w));
                }
            }
        }
        want.sort_unstable();
        want.dedup();
        assert_eq!(got, want);
    }

    #[test]
    fn neighbours_and_boundary() {
        let m = grid(4);
        let mut n = Vec::new();
        m.neighbours(12, &mut n);
        assert_eq!(n.len(), 6);
        assert!(!m.is_boundary(12));
        assert!(m.is_boundary(0));
        assert!((m.point_normal(12) - DVec3::Z).length() < 1e-12);
    }
}
