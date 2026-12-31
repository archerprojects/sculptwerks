//! SculptWerks — raw layer | v0.0.43 | Monday 7 December 2026
//!
//! The raw layer at its smallest: an indexed face set in flat arrays, taking
//! any input as it arrives (triangles, quads and n-gons; duplicates and
//! broken topology are kept, not checked). Positions are `f32` in
//! millimetres (production notes §2 item 8).
//!
//! Faces are stored as one index array with a start offset per face, so a
//! face of any size costs its indices plus one offset, and nothing is kept
//! per element in a map.
//!
//! [`RawMesh::coincident_groups`] numbers the places points sit at, so
//! points at exactly the same place (as an STL stores its triangles) can be
//! treated as one where that is wanted: by the Inspector's checks and the
//! canvas's smooth shading. The mesh itself is not changed;
//! [`RawMesh::welded`] makes a copy with them joined, as imports take.
//!
//! **Editing** never reshuffles the arrays, so an undo step costs in
//! proportion to the edit (`history.rs`): a face is
//! only marked removed ([`RawMesh::set_removed`]), new faces and points go
//! on the end, and points are moved in place. Removed faces are skipped by
//! [`RawMesh::triangles`] and [`RawMesh::live_face_count`]; readers that
//! walk faces by index take [`RawMesh::compacted`], a packed copy with no
//! removed faces and no unused points, as Save and Export do.
//!
//! **Selection** is one flag per face, kept beside the removed flags
//! ([`RawMesh::is_selected`]); a new face starts unselected, and the packed
//! copy keeps each live face's flag. Changing it is an edit like any other
//! (`history.rs`), so it undoes in one step. Points and edges are selected
//! too, as Blender's are: a flag per
//! point ([`RawMesh::is_point_selected`]) and a set of the selected edges,
//! each by its two points, lower first ([`RawMesh::is_edge_selected`]).
//! `selection.rs` keeps the three in step.
//!
//! **Vertex groups**, as Blender's (production notes §2 item 11):
//! named groups of points, each point in a group with a weight from 0 to 1,
//! and a point may be in several groups ([`RawMesh::vertex_groups`]). Each
//! group keeps a weight per point, [`NOT_IN`] where the point is not in it,
//! so a group costs four bytes a point. A new point starts in none;
//! `history.rs` works out the weights of points an edit adds.
//!
//! **The sculpt mask** (production notes §2 item 11): a temporary layer, a
//! value from 0 (free) to 1 (held) per point ([`RawMesh::mask`]), kept with
//! the object while the file is open. It is never saved or exported: the
//! packed and welded copies leave it out. Empty until first set.
//!
//! **Sharp edges and custom normals** (0.0.43, the Normals modifiers): an
//! edge may be marked sharp ([`RawMesh::set_sharp`]), by its two points;
//! and each face corner may carry its own normal
//! ([`RawMesh::set_custom_normal`]), kept in step with the corners, none
//! until first set. The packed and welded copies keep both; how they shade
//! is `normals.rs`.

use std::collections::HashSet;

/// An edge's key: its two points, lower first.
pub fn edge_key(a: u32, b: u32) -> [u32; 2] {
    if a < b { [a, b] } else { [b, a] }
}

/// A point's weight in a group it is not in.
pub const NOT_IN: f32 = -1.0;

/// One vertex group: its name and a weight per point, [`NOT_IN`] where the
/// point is not in it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VertexGroup {
    /// The group's name.
    pub name: String,
    /// One weight per point of the mesh.
    pub weights: Vec<f32>,
    /// Its weights locked, as Blender's `lock_weight`: Assign, Remove,
    /// Clear Active Group and Remove from All Groups refuse while it is
    /// the active group.
    pub locked: bool,
}

impl VertexGroup {
    /// Point `p`'s weight, if it is in the group.
    pub fn weight(&self, p: usize) -> Option<f32> {
        self.weights.get(p).copied().filter(|&w| w >= 0.0)
    }
}

/// An indexed face set: the raw layer of one object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RawMesh {
    /// The object's name, as shown in the Objects box.
    pub name: String,
    positions: Vec<[f32; 3]>,
    /// `face_start[f]..face_start[f + 1]` are face `f`'s entries in
    /// `face_index`; one more entry than there are faces.
    face_start: Vec<u32>,
    face_index: Vec<u32>,
    /// Faces marked removed by an edit, by index.
    removed: Vec<bool>,
    /// Faces selected, by index.
    selected: Vec<bool>,
    /// Points selected, by index.
    point_selected: Vec<bool>,
    /// Edges selected, by their points, lower first.
    edge_selected: HashSet<[u32; 2]>,
    /// The vertex groups, in order.
    groups: Vec<VertexGroup>,
    /// The sculpt mask, one value per point; empty for none.
    mask: Vec<f32>,
    /// Edges marked sharp, by their points, lower first (0.0.43).
    sharp: HashSet<[u32; 2]>,
    /// A normal per face corner, in `face_index`'s order, NaN where a
    /// corner has none; empty for none (0.0.43).
    custom: Vec<[f32; 3]>,
}

/// A corner with no custom normal.
const NO_NORMAL: [f32; 3] = [f32::NAN; 3];

impl RawMesh {
    /// An empty mesh called `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            positions: Vec::new(),
            face_start: vec![0],
            face_index: Vec::new(),
            removed: Vec::new(),
            selected: Vec::new(),
            point_selected: Vec::new(),
            edge_selected: HashSet::new(),
            groups: Vec::new(),
            mask: Vec::new(),
            sharp: HashSet::new(),
            custom: Vec::new(),
        }
    }

    /// Point `p`'s sculpt mask: 0 free, 1 held.
    pub fn mask(&self, p: usize) -> f32 {
        self.mask.get(p).copied().unwrap_or(0.0)
    }

    /// Sets point `p`'s sculpt mask, clamped to 0–1.
    pub fn set_mask(&mut self, p: usize, value: f32) {
        if p >= self.positions.len() {
            return;
        }
        if self.mask.len() < self.positions.len() {
            if value == 0.0 {
                return;
            }
            self.mask.resize(self.positions.len(), 0.0);
        }
        self.mask[p] = value.clamp(0.0, 1.0);
    }

    /// Whether any point is masked.
    pub fn has_mask(&self) -> bool {
        self.mask.iter().any(|&m| m > 0.0)
    }

    /// An empty mesh with room for `vertices` points and `faces` faces of
    /// `corners` corners each.
    pub fn with_capacity(
        name: impl Into<String>,
        vertices: usize,
        faces: usize,
        corners: usize,
    ) -> Self {
        let mut mesh = Self::new(name);
        mesh.positions.reserve(vertices);
        mesh.point_selected.reserve(vertices);
        mesh.face_start.reserve(faces);
        mesh.face_index.reserve(faces * corners);
        mesh
    }

    /// Adds a point; returns its index.
    pub fn add_vertex(&mut self, p: [f32; 3]) -> u32 {
        self.positions.push(p);
        self.point_selected.push(false);
        if !self.mask.is_empty() {
            self.mask.push(0.0);
        }
        for g in &mut self.groups {
            g.weights.push(NOT_IN);
        }
        (self.positions.len() - 1) as u32
    }

    /// Adds a face through `corners`, in order. A face needs at least three
    /// corners, each an existing point; otherwise nothing is added and
    /// `false` is returned.
    pub fn add_face(&mut self, corners: &[u32]) -> bool {
        let count = self.positions.len() as u32;
        if corners.len() < 3 || corners.iter().any(|&c| c >= count) {
            return false;
        }
        self.face_index.extend_from_slice(corners);
        self.face_start.push(self.face_index.len() as u32);
        if !self.custom.is_empty() {
            self.custom.resize(self.face_index.len(), NO_NORMAL);
        }
        self.removed.push(false);
        self.selected.push(false);
        true
    }

    /// Whether face `f` is still part of the mesh (not removed by an edit).
    pub fn is_live(&self, f: usize) -> bool {
        !self.removed[f]
    }

    /// Marks face `f` removed, or brings it back.
    pub fn set_removed(&mut self, f: usize, removed: bool) {
        self.removed[f] = removed;
    }

    /// Whether face `f` is selected.
    pub fn is_selected(&self, f: usize) -> bool {
        self.selected[f]
    }

    /// Selects face `f`, or deselects it.
    pub fn set_selected(&mut self, f: usize, selected: bool) {
        self.selected[f] = selected;
    }

    /// Whether point `p` is selected.
    pub fn is_point_selected(&self, p: usize) -> bool {
        self.point_selected[p]
    }

    /// Selects point `p`, or deselects it.
    pub fn set_point_selected(&mut self, p: usize, selected: bool) {
        self.point_selected[p] = selected;
    }

    /// Whether the edge from point `a` to point `b` is selected.
    pub fn is_edge_selected(&self, a: u32, b: u32) -> bool {
        self.edge_selected.contains(&edge_key(a, b))
    }

    /// Selects the edge from point `a` to point `b`, or deselects it.
    pub fn set_edge_selected(&mut self, a: u32, b: u32, selected: bool) {
        if selected {
            self.edge_selected.insert(edge_key(a, b));
        } else {
            self.edge_selected.remove(&edge_key(a, b));
        }
    }

    /// The selected edges, each by its points, lower first, in no order.
    pub fn selected_edges(&self) -> &HashSet<[u32; 2]> {
        &self.edge_selected
    }

    /// Number of points selected.
    pub fn selected_point_count(&self) -> usize {
        self.point_selected.iter().filter(|s| **s).count()
    }

    /// The vertex groups, in order.
    pub fn vertex_groups(&self) -> &[VertexGroup] {
        &self.groups
    }

    /// Adds a vertex group called `name`, no point in it, at `at` (or the
    /// end, if past it); returns where.
    pub fn insert_vertex_group(&mut self, at: usize, name: String) -> usize {
        let at = at.min(self.groups.len());
        self.groups.insert(
            at,
            VertexGroup {
                name,
                weights: vec![NOT_IN; self.positions.len()],
                locked: false,
            },
        );
        at
    }

    /// Puts back vertex group `group` at `at` (or the end, if past it); its
    /// weights are fitted to the points.
    pub fn restore_vertex_group(&mut self, at: usize, mut group: VertexGroup) {
        group.weights.resize(self.positions.len(), NOT_IN);
        self.groups.insert(at.min(self.groups.len()), group);
    }

    /// Takes vertex group `g` out, returning it.
    pub fn remove_vertex_group(&mut self, g: usize) -> Option<VertexGroup> {
        (g < self.groups.len()).then(|| self.groups.remove(g))
    }

    /// Renames vertex group `g`.
    pub fn rename_vertex_group(&mut self, g: usize, name: String) {
        if let Some(group) = self.groups.get_mut(g) {
            group.name = name;
        }
    }

    /// Moves vertex group `from` to `to` in the list, those between shifting.
    pub fn move_vertex_group(&mut self, from: usize, to: usize) {
        if from < self.groups.len() && to < self.groups.len() {
            let g = self.groups.remove(from);
            self.groups.insert(to, g);
        }
    }

    /// Locks or unlocks vertex group `g`'s weights.
    pub fn set_vertex_group_locked(&mut self, g: usize, locked: bool) {
        if let Some(group) = self.groups.get_mut(g) {
            group.locked = locked;
        }
    }

    /// Sets point `p`'s weight in group `g`: `None` takes it out.
    pub fn set_weight(&mut self, g: usize, p: usize, weight: Option<f32>) {
        if let Some(w) = self.groups.get_mut(g).and_then(|g| g.weights.get_mut(p)) {
            *w = weight.map_or(NOT_IN, |w| w.clamp(0.0, 1.0));
        }
    }

    /// Number of live faces selected.
    pub fn selected_count(&self) -> usize {
        self.selected
            .iter()
            .zip(&self.removed)
            .filter(|(s, r)| **s && !**r)
            .count()
    }

    /// Number of faces not removed.
    pub fn live_face_count(&self) -> usize {
        self.removed.iter().filter(|r| !**r).count()
    }

    /// Moves point `i` to `p`.
    pub fn set_position(&mut self, i: usize, p: [f32; 3]) {
        self.positions[i] = p;
    }

    /// Drops every face from `faces` on, as undo takes back faces an edit
    /// added at the end.
    pub fn truncate_faces(&mut self, faces: usize) {
        if faces < self.face_count() {
            self.face_index.truncate(self.face_start[faces] as usize);
            self.custom.truncate(self.face_start[faces] as usize);
            self.face_start.truncate(faces + 1);
            self.removed.truncate(faces);
            self.selected.truncate(faces);
        }
    }

    /// Drops every point from `points` on.
    pub fn truncate_points(&mut self, points: usize) {
        self.positions.truncate(points);
        self.point_selected.truncate(points);
        self.mask.truncate(points);
        let n = points as u32;
        self.edge_selected.retain(|e| e[1] < n);
        self.sharp.retain(|e| e[1] < n);
        for g in &mut self.groups {
            g.weights.truncate(points);
        }
    }

    /// Whether the edge between `a` and `b` is marked sharp.
    pub fn is_sharp(&self, a: u32, b: u32) -> bool {
        self.sharp.contains(&edge_key(a, b))
    }

    /// Marks the edge between `a` and `b` sharp, or not.
    pub fn set_sharp(&mut self, a: u32, b: u32, sharp: bool) {
        if sharp {
            self.sharp.insert(edge_key(a, b));
        } else {
            self.sharp.remove(&edge_key(a, b));
        }
    }

    /// The edges marked sharp.
    pub fn sharp_edges(&self) -> &HashSet<[u32; 2]> {
        &self.sharp
    }

    /// Whether any corner carries a custom normal.
    pub fn has_custom_normals(&self) -> bool {
        self.custom.iter().any(|n| !n[0].is_nan())
    }

    /// Face `f`'s corner `k`'s custom normal, if it has one.
    pub fn custom_normal(&self, f: usize, k: usize) -> Option<[f32; 3]> {
        let n = *self.custom.get(self.face_start[f] as usize + k)?;
        (!n[0].is_nan()).then_some(n)
    }

    /// Sets face `f`'s corner `k`'s custom normal, or clears it.
    pub fn set_custom_normal(&mut self, f: usize, k: usize, n: Option<[f32; 3]>) {
        if self.custom.is_empty() {
            if n.is_none() {
                return;
            }
            self.custom = vec![NO_NORMAL; self.face_index.len()];
        }
        let i = self.face_start[f] as usize + k;
        if let Some(slot) = self.custom.get_mut(i) {
            *slot = n.unwrap_or(NO_NORMAL);
        }
    }

    /// Clears every custom normal.
    pub fn clear_custom_normals(&mut self) {
        self.custom.clear();
    }

    /// A packed copy: live faces only, and only the points they use,
    /// renumbered in their order ([`Self::packed_points`]); selection and
    /// vertex groups go with them.
    pub fn compacted(&self) -> RawMesh {
        let order = self.packed_points();
        let mut used = vec![u32::MAX; self.positions.len()];
        let mut out = RawMesh::new(self.name.clone());
        for &v in &order {
            let p = out.add_vertex(self.positions[v as usize]);
            used[v as usize] = p;
            out.point_selected[p as usize] = self.point_selected[v as usize];
        }
        out.edge_selected = self
            .edge_selected
            .iter()
            .map(|e| (used[e[0] as usize], used[e[1] as usize]))
            .filter(|&(a, b)| a != u32::MAX && b != u32::MAX)
            .map(|(a, b)| edge_key(a, b))
            .collect();
        let mut corners = Vec::new();
        for f in (0..self.face_count()).filter(|&f| self.is_live(f)) {
            corners.clear();
            corners.extend(self.face(f).iter().map(|&v| used[v as usize]));
            if out.add_face(&corners) {
                let last = out.face_count() - 1;
                out.selected[last] = self.selected[f];
                if !self.custom.is_empty() {
                    for k in 0..corners.len() {
                        out.set_custom_normal(last, k, self.custom_normal(f, k));
                    }
                }
            }
        }
        out.sharp = self
            .sharp
            .iter()
            .map(|e| (used[e[0] as usize], used[e[1] as usize]))
            .filter(|&(a, b)| a != u32::MAX && b != u32::MAX)
            .map(|(a, b)| edge_key(a, b))
            .collect();
        out.groups = self
            .groups
            .iter()
            .map(|g| VertexGroup {
                name: g.name.clone(),
                weights: order.iter().map(|&v| g.weights[v as usize]).collect(),
                locked: g.locked,
            })
            .collect();
        out
    }

    /// A welded copy: points at exactly the same place
    /// ([`Self::coincident_groups`]) become one, numbered by first
    /// appearance, and faces are joined through them. A face corner that
    /// repeats the one before it is dropped, and a face left with fewer than
    /// three corners is dropped; how many is returned with the copy. A
    /// joined point takes each group's highest weight among the points it
    /// joins, and is selected if any of them was. Removed faces stay out;
    /// the face selection goes with each face.
    pub fn welded(&self) -> (RawMesh, usize) {
        let (place, places) = self.coincident_groups();
        let mut first = vec![u32::MAX; places];
        let mut out = RawMesh::with_capacity(self.name.clone(), places, self.face_count(), 3);
        let mut to = vec![0u32; self.positions.len()];
        for (v, &g) in place.iter().enumerate() {
            let slot = &mut first[g as usize];
            if *slot == u32::MAX {
                *slot = out.add_vertex(self.positions[v]);
            }
            to[v] = *slot;
            if self.point_selected[v] {
                out.point_selected[*slot as usize] = true;
            }
        }
        out.edge_selected = self
            .edge_selected
            .iter()
            .map(|e| (to[e[0] as usize], to[e[1] as usize]))
            .filter(|(a, b)| a != b)
            .map(|(a, b)| edge_key(a, b))
            .collect();
        out.groups = self
            .groups
            .iter()
            .map(|g| {
                let mut weights = vec![NOT_IN; places];
                for (v, &w) in g.weights.iter().enumerate() {
                    let at = &mut weights[to[v] as usize];
                    *at = at.max(w);
                }
                VertexGroup {
                    name: g.name.clone(),
                    weights,
                    locked: g.locked,
                }
            })
            .collect();
        let mut dropped = 0;
        let mut corners = Vec::new();
        let mut from = Vec::new();
        for f in (0..self.face_count()).filter(|&f| self.is_live(f)) {
            corners.clear();
            from.clear();
            for (k, &v) in self.face(f).iter().enumerate() {
                let p = to[v as usize];
                if corners.last() != Some(&p) {
                    corners.push(p);
                    from.push(k);
                }
            }
            while corners.len() > 1 && corners.first() == corners.last() {
                corners.pop();
                from.pop();
            }
            if corners.len() >= 3 && out.add_face(&corners) {
                let last = out.face_count() - 1;
                out.selected[last] = self.selected[f];
                if !self.custom.is_empty() {
                    for (k, &o) in from.iter().enumerate() {
                        out.set_custom_normal(last, k, self.custom_normal(f, o));
                    }
                }
            } else {
                dropped += 1;
            }
        }
        out.sharp = self
            .sharp
            .iter()
            .map(|e| (to[e[0] as usize], to[e[1] as usize]))
            .filter(|(a, b)| a != b)
            .map(|(a, b)| edge_key(a, b))
            .collect();
        (out, dropped)
    }

    /// The points live faces use, in the order [`Self::compacted`] numbers
    /// them: by first use, face by face.
    pub fn packed_points(&self) -> Vec<u32> {
        let mut seen = vec![false; self.positions.len()];
        let mut order = Vec::new();
        for f in (0..self.face_count()).filter(|&f| self.is_live(f)) {
            for &v in self.face(f) {
                if !std::mem::replace(&mut seen[v as usize], true) {
                    order.push(v);
                }
            }
        }
        order
    }

    /// Points no live face uses.
    pub fn loose_point_count(&self) -> usize {
        let mut used = vec![false; self.positions.len()];
        for f in (0..self.face_count()).filter(|&f| self.is_live(f)) {
            for &v in self.face(f) {
                used[v as usize] = true;
            }
        }
        used.iter().filter(|u| !**u).count()
    }

    /// Number of points.
    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    /// Number of faces.
    pub fn face_count(&self) -> usize {
        self.face_start.len().saturating_sub(1)
    }

    /// Every point, in index order.
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.positions
    }

    /// Face `f`'s corners.
    pub fn face(&self, f: usize) -> &[u32] {
        let a = self.face_start[f] as usize;
        let b = self.face_start[f + 1] as usize;
        &self.face_index[a..b]
    }

    /// The smallest box holding every point, or `None` for an empty mesh.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let first = *self.positions.first()?;
        Some(self.positions.iter().fold((first, first), |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
                [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
            )
        }))
    }

    /// Every face's first entry in the corner order of [`Self::face`]:
    /// corner `k` of face `f` is corner `face_offset(f) + k` overall.
    pub fn face_offset(&self, f: usize) -> usize {
        self.face_start[f] as usize
    }

    /// Number of corners over all faces.
    pub fn corner_count(&self) -> usize {
        self.face_index.len()
    }

    /// The place each point sits at, numbered from 0, and how many places
    /// there are: points at exactly the same position (`-0.0` and `0.0`
    /// alike) share a number. Found by sorting the points, not by a map per
    /// point.
    pub fn coincident_groups(&self) -> (Vec<u32>, usize) {
        let p = &self.positions;
        let key = |i: u32| p[i as usize].map(|v| if v == 0.0 { 0 } else { v.to_bits() });
        let mut order: Vec<u32> = (0..p.len() as u32).collect();
        order.sort_unstable_by_key(|&i| key(i));
        let mut group = vec![0u32; p.len()];
        let mut places = 0usize;
        for (n, &i) in order.iter().enumerate() {
            if n == 0 || key(order[n - 1]) != key(i) {
                places += 1;
            }
            group[i as usize] = (places - 1) as u32;
        }
        (group, places)
    }

    /// Number of triangles [`Self::triangles`] gives.
    pub fn triangle_count(&self) -> usize {
        (0..self.face_count())
            .filter(|&f| self.is_live(f))
            .map(|f| self.face(f).len() - 2)
            .sum()
    }

    /// Every live face as triangles for display, three indices each: a face
    /// of `n` corners becomes a fan of `n − 2` triangles from its first
    /// corner.
    pub fn triangles(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.triangle_count() * 3);
        for f in (0..self.face_count()).filter(|&f| self.is_live(f)) {
            let c = self.face(f);
            for i in 1..c.len() - 1 {
                out.extend_from_slice(&[c[0], c[i], c[i + 1]]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mask_is_kept_but_never_packed() {
        let mut m = crate::test_meshes::quad_box(10.0);
        assert!(!m.has_mask());
        m.set_mask(2, 1.5);
        assert_eq!(m.mask(2), 1.0);
        assert_eq!(m.mask(3), 0.0);
        let p = m.add_vertex([0.0; 3]);
        assert_eq!(m.mask(p as usize), 0.0);
        assert!(m.has_mask());
        assert!(!m.compacted().has_mask(), "saving leaves it out");
        m.truncate_points(2);
        assert!(!m.has_mask());
    }

    #[test]
    fn welding_joins_points_at_one_place() {
        // A box whose faces keep their own points, as an STL stores them.
        let solid = crate::test_meshes::quad_box(10.0);
        let mut loose = RawMesh::new("loose");
        let g = loose.insert_vertex_group(0, "top".into());
        for f in 0..solid.face_count() {
            let corners: Vec<u32> = solid
                .face(f)
                .iter()
                .map(|&v| {
                    let p = loose.add_vertex(solid.positions()[v as usize]);
                    if solid.positions()[v as usize][2] > 5.0 {
                        loose.set_weight(g, p as usize, Some(0.5 + f as f32 / 100.0));
                    }
                    p
                })
                .collect();
            loose.add_face(&corners);
        }
        // A sliver whose corners all meet one point is dropped.
        let a = loose.add_vertex([5.0, 5.0, 10.0]);
        let b = loose.add_vertex([5.0, 5.0, 10.0]);
        let c = loose.add_vertex([-5.0, 5.0, 10.0]);
        loose.add_face(&[a, b, c]);
        assert_eq!(loose.vertex_count(), 27);
        let (welded, dropped) = loose.welded();
        assert_eq!(welded.vertex_count(), 8);
        assert_eq!(welded.face_count(), 6);
        assert_eq!(dropped, 1);
        // Every edge is now shared by two faces.
        let mut edges = std::collections::HashMap::new();
        for f in 0..welded.face_count() {
            let c = welded.face(f);
            for k in 0..c.len() {
                *edges
                    .entry(edge_key(c[k], c[(k + 1) % c.len()]))
                    .or_insert(0) += 1;
            }
        }
        assert_eq!(edges.len(), 12);
        assert!(edges.values().all(|&n| n == 2));
        // The top points keep the highest weight; the bottom ones none.
        let top = &welded.vertex_groups()[0];
        let high = (0..8).filter(|&p| top.weight(p).is_some()).count();
        assert_eq!(high, 4);
        assert!((0..8).filter_map(|p| top.weight(p)).all(|w| w >= 0.5));
    }

    fn square() -> RawMesh {
        let mut m = RawMesh::new("square");
        for p in [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 2.0],
        ] {
            m.add_vertex(p);
        }
        m
    }

    #[test]
    fn faces_of_any_size_are_kept() {
        let mut m = square();
        assert!(m.add_face(&[0, 1, 2, 3]));
        assert!(m.add_face(&[0, 1, 2]));
        assert_eq!(m.face_count(), 2);
        assert_eq!(m.face(0), [0, 1, 2, 3]);
        assert_eq!(m.face(1), [0, 1, 2]);
    }

    #[test]
    fn bad_faces_are_refused() {
        let mut m = square();
        assert!(!m.add_face(&[0, 1]));
        assert!(!m.add_face(&[0, 1, 9]));
        assert_eq!(m.face_count(), 0);
        assert!(m.triangles().is_empty());
    }

    #[test]
    fn faces_become_fans_of_triangles() {
        let mut m = square();
        m.add_face(&[0, 1, 2, 3]);
        assert_eq!(m.triangle_count(), 2);
        assert_eq!(m.triangles(), [0, 1, 2, 0, 2, 3]);
    }

    #[test]
    fn points_at_one_place_share_a_group() {
        let mut m = RawMesh::new("twins");
        for p in [
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [-0.0, 0.0, 0.0],
        ] {
            m.add_vertex(p);
        }
        let (g, places) = m.coincident_groups();
        assert_eq!(places, 2);
        assert_eq!((g[0], g[1]), (g[2], g[3]));
        assert_ne!(g[0], g[1]);
        assert_eq!(RawMesh::new("e").coincident_groups(), (Vec::new(), 0));
    }

    #[test]
    fn removed_faces_are_skipped_and_packed_away() {
        let mut m = square();
        m.add_vertex([9.0, 9.0, 9.0]);
        m.add_face(&[0, 1, 2]);
        m.add_face(&[0, 2, 3]);
        m.set_removed(0, true);
        m.set_selected(1, true);
        assert_eq!((m.face_count(), m.live_face_count()), (2, 1));
        assert_eq!(m.selected_count(), 1);
        assert_eq!(m.triangles(), [0, 2, 3]);
        assert_eq!(m.loose_point_count(), 2, "point 1 and the far point");
        let packed = m.compacted();
        assert_eq!(packed.vertex_count(), 3);
        assert_eq!(packed.face(0), [0, 1, 2]);
        assert_eq!(packed.positions()[1], [1.0, 1.0, 0.0]);
        assert!(
            packed.is_selected(0),
            "the selection is packed with its face"
        );
        assert!(packed.vertex_groups().is_empty());
        m.truncate_faces(1);
        assert_eq!(m.face_count(), 1);
        m.truncate_points(4);
        assert_eq!(m.vertex_count(), 4);
    }

    #[test]
    fn bounds_hold_every_point() {
        assert_eq!(RawMesh::new("empty").bounds(), None);
        assert_eq!(square().bounds(), Some(([0.0, 0.0, 0.0], [1.0, 1.0, 2.0])));
    }

    #[test]
    fn vertex_groups_follow_their_points() {
        let mut m = square();
        let g = m.insert_vertex_group(0, "valve seat".into());
        m.set_weight(g, 1, Some(0.25));
        m.set_weight(g, 3, Some(2.0));
        assert_eq!(m.vertex_groups()[g].weight(1), Some(0.25));
        assert_eq!(m.vertex_groups()[g].weight(3), Some(1.0), "clamped");
        assert_eq!(m.vertex_groups()[g].weight(0), None);
        m.add_vertex([5.0, 5.0, 5.0]);
        assert_eq!(
            m.vertex_groups()[g].weight(4),
            None,
            "a new point is in none"
        );
        // Packed: point 0 unused, so point 1 becomes 0.
        m.add_face(&[1, 2, 3]);
        let packed = m.compacted();
        assert_eq!(packed.vertex_groups()[0].weights, [0.25, NOT_IN, 1.0]);
        m.truncate_points(4);
        assert_eq!(m.vertex_groups()[0].weights.len(), 4);
        let back = m.remove_vertex_group(0).unwrap();
        m.restore_vertex_group(0, back.clone());
        assert_eq!(m.vertex_groups()[0], back);
    }

    #[test]
    fn sharp_edges_and_custom_normals_survive_packing_and_welding() {
        let mut m = RawMesh::new("q");
        for p in [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [5.0, 5.0, 5.0],
        ] {
            m.add_vertex(p);
        }
        m.add_face(&[4, 0, 1]);
        m.add_face(&[0, 1, 2, 3]);
        m.set_removed(0, true);
        m.set_sharp(1, 2, true);
        m.set_custom_normal(1, 2, Some([0.0, 0.0, 1.0]));
        assert!(m.has_custom_normals());
        let c = m.compacted();
        assert_eq!(c.face_count(), 1);
        assert!(c.is_sharp(1, 2));
        assert_eq!(c.custom_normal(0, 2), Some([0.0, 0.0, 1.0]));
        assert_eq!(c.custom_normal(0, 0), None);
        let (w, _) = m.welded();
        assert_eq!(w.sharp_edges().len(), 1);
        assert_eq!(w.custom_normal(0, 2), Some([0.0, 0.0, 1.0]));
        // A face added later has none; truncation follows.
        let mut d = c.clone();
        d.add_vertex([2.0, 2.0, 2.0]);
        d.add_face(&[0, 1, 4]);
        assert_eq!(d.custom_normal(1, 0), None);
        d.truncate_faces(1);
        assert_eq!(d.custom_normal(0, 2), Some([0.0, 0.0, 1.0]));
    }
}
