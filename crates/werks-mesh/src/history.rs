//! SculptWerks — undo and redo | v0.0.17 | Monday 16 November 2026
//!
//! Every edit is an [`Edit`]: what it moved, removed and added, and nothing
//! else, so an undo step costs in proportion to the edit, not to the mesh
//!. Edits are applied and taken back through
//! [`History`], one step each; a new edit clears what was undone.
//!
//! The raw layer's arrays are never reshuffled by an edit (`raw.rs`):
//! removed faces are only marked, added faces and points go on the end, so
//! taking an edit back is marking faces live again, dropping the end, and
//! putting moved points back.
//!
//! A change of selection is an edit too: the faces whose selection flips
//! ([`Edit::toggled`]), with the points and edges that flip
//! ([`Edit::toggled_points`], [`Edit::toggled_edges`]), flipped back to
//! undo it. So is a change of vertex
//! groups: groups added, removed or renamed ([`Edit::group_changes`]) and
//! weights changed ([`Edit::reweighted`]). An edit that changes only these
//! leaves the shape alone ([`Edit::keeps_shape`]), so the canvas need not
//! upload the mesh again ([`History::next_undo`]).
//!
//! **Weights through edits:** the points an edit adds get their weights
//! from `groups::interpolate`, blended from the face they were cut from or
//! from the points they join. Redo works them out again the same way.

use crate::raw::{RawMesh, VertexGroup};

/// A change to the list of vertex groups.
#[derive(Debug, Clone, PartialEq)]
pub enum GroupChange {
    /// A group with no points added.
    Add {
        /// Where in the list.
        at: usize,
        /// Its name.
        name: String,
    },
    /// A group removed.
    Remove {
        /// Where in the list it was.
        at: usize,
        /// The group, weights and all, to put back.
        group: VertexGroup,
    },
    /// A group renamed.
    Rename {
        /// Where in the list.
        at: usize,
        /// Its name before.
        before: String,
        /// Its name after.
        after: String,
    },
    /// A group moved in the list.
    Move {
        /// Where it was.
        from: usize,
        /// Where it went.
        to: usize,
    },
    /// A group's weights locked or unlocked.
    Lock {
        /// Where in the list.
        at: usize,
        /// Locked after.
        locked: bool,
    },
}

/// One edit to a mesh.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Edit {
    /// Points moved: index, position before, position after.
    pub moved: Vec<(u32, [f32; 3], [f32; 3])>,
    /// Faces marked removed.
    pub removed: Vec<u32>,
    /// Points added at the end.
    pub added_points: Vec<[f32; 3]>,
    /// Faces added at the end, by their corners.
    pub added_faces: Vec<Vec<u32>>,
    /// Faces whose selection flips.
    pub toggled: Vec<u32>,
    /// Points whose selection flips.
    pub toggled_points: Vec<u32>,
    /// Edges whose selection flips, by their points.
    pub toggled_edges: Vec<[u32; 2]>,
    /// Vertex groups added, removed or renamed, in order.
    pub group_changes: Vec<GroupChange>,
    /// Weights changed, after the group changes: group, point, weight
    /// before, weight after (`None`: not in the group).
    pub reweighted: Vec<(u32, u32, Option<f32>, Option<f32>)>,
}

impl Edit {
    /// Whether the edit changes nothing.
    pub fn is_empty(&self) -> bool {
        self.moved.is_empty()
            && self.removed.is_empty()
            && self.added_points.is_empty()
            && self.added_faces.is_empty()
            && self.toggled.is_empty()
            && self.toggled_points.is_empty()
            && self.toggled_edges.is_empty()
            && self.group_changes.is_empty()
            && self.reweighted.is_empty()
    }

    /// Whether the edit leaves the shape alone: it changes only the
    /// selection or the groups.
    pub fn keeps_shape(&self) -> bool {
        self.moved.is_empty()
            && self.removed.is_empty()
            && self.added_points.is_empty()
            && self.added_faces.is_empty()
    }

    /// Whether the edit changes the vertex groups or their weights.
    pub fn changes_groups(&self) -> bool {
        !self.group_changes.is_empty() || !self.reweighted.is_empty()
    }
}

/// An edit as applied: the mesh's size before it, to take it back.
#[derive(Debug, Clone)]
struct Step {
    edit: Edit,
    points_before: usize,
    faces_before: usize,
}

/// The undo and redo lists of one mesh.
#[derive(Debug, Clone, Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
}

impl History {
    /// Applies `edit` to `mesh` as one undo step, and forgets what was
    /// undone. An empty edit is not recorded.
    pub fn apply(&mut self, mesh: &mut RawMesh, edit: Edit) {
        if edit.is_empty() {
            return;
        }
        let step = forward(mesh, edit);
        self.done.push(step);
        self.undone.clear();
    }

    /// Takes back the last edit. Returns whether there was one.
    pub fn undo(&mut self, mesh: &mut RawMesh) -> bool {
        let Some(step) = self.done.pop() else {
            return false;
        };
        flip(mesh, &step.edit);
        for &(g, p, before, _) in step.edit.reweighted.iter().rev() {
            mesh.set_weight(g as usize, p as usize, before);
        }
        for change in step.edit.group_changes.iter().rev() {
            match change {
                GroupChange::Add { at, .. } => {
                    mesh.remove_vertex_group(*at);
                }
                GroupChange::Remove { at, group } => mesh.restore_vertex_group(*at, group.clone()),
                GroupChange::Rename { at, before, .. } => {
                    mesh.rename_vertex_group(*at, before.clone())
                }
                GroupChange::Move { from, to } => mesh.move_vertex_group(*to, *from),
                GroupChange::Lock { at, locked } => mesh.set_vertex_group_locked(*at, !*locked),
            }
        }
        mesh.truncate_faces(step.faces_before);
        mesh.truncate_points(step.points_before);
        for &f in &step.edit.removed {
            mesh.set_removed(f as usize, false);
        }
        for &(i, before, _) in step.edit.moved.iter().rev() {
            mesh.set_position(i as usize, before);
        }
        self.undone.push(step);
        true
    }

    /// Applies again the last edit undone. Returns whether there was one.
    pub fn redo(&mut self, mesh: &mut RawMesh) -> bool {
        let Some(step) = self.undone.pop() else {
            return false;
        };
        let step = forward(mesh, step.edit);
        self.done.push(step);
        true
    }

    /// Whether there is an edit to undo.
    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    /// Whether there is an edit to redo.
    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The edit [`Self::undo`] would take back, if any.
    pub fn next_undo(&self) -> Option<&Edit> {
        self.done.last().map(|s| &s.edit)
    }

    /// The edit [`Self::redo`] would apply, if any.
    pub fn next_redo(&self) -> Option<&Edit> {
        self.undone.last().map(|s| &s.edit)
    }

    /// Forgets everything: a new mesh is shown.
    pub fn clear(&mut self) {
        self.done.clear();
        self.undone.clear();
    }
}

/// Applies `edit` to `mesh`.
fn forward(mesh: &mut RawMesh, edit: Edit) -> Step {
    let (points_before, faces_before) = (mesh.vertex_count(), mesh.face_count());
    for &(i, _, after) in &edit.moved {
        mesh.set_position(i as usize, after);
    }
    for &f in &edit.removed {
        mesh.set_removed(f as usize, true);
    }
    for &p in &edit.added_points {
        mesh.add_vertex(p);
    }
    for face in &edit.added_faces {
        mesh.add_face(face);
    }
    crate::groups::interpolate(mesh, &edit.removed, points_before, faces_before);
    for change in &edit.group_changes {
        match change {
            GroupChange::Add { at, name } => {
                mesh.insert_vertex_group(*at, name.clone());
            }
            GroupChange::Remove { at, .. } => {
                mesh.remove_vertex_group(*at);
            }
            GroupChange::Rename { at, after, .. } => mesh.rename_vertex_group(*at, after.clone()),
            GroupChange::Move { from, to } => mesh.move_vertex_group(*from, *to),
            GroupChange::Lock { at, locked } => mesh.set_vertex_group_locked(*at, *locked),
        }
    }
    for &(g, p, _, after) in &edit.reweighted {
        mesh.set_weight(g as usize, p as usize, after);
    }
    flip(mesh, &edit);
    Step {
        edit,
        points_before,
        faces_before,
    }
}

/// Flips the selection of each face, point and edge `edit` toggles.
fn flip(mesh: &mut RawMesh, edit: &Edit) {
    for &f in &edit.toggled {
        let f = f as usize;
        mesh.set_selected(f, !mesh.is_selected(f));
    }
    for &p in &edit.toggled_points {
        let p = p as usize;
        mesh.set_point_selected(p, !mesh.is_point_selected(p));
    }
    for &[a, b] in &edit.toggled_edges {
        mesh.set_edge_selected(a, b, !mesh.is_edge_selected(a, b));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_give_back_the_same_mesh() {
        let original = crate::test_meshes::quad_box(10.0);
        let mut m = original.clone();
        let mut h = History::default();
        let edit = Edit {
            moved: vec![(0, m.positions()[0], [1.0, 2.0, 3.0])],
            removed: vec![2, 3],
            added_points: vec![[5.0, 5.0, 5.0]],
            added_faces: vec![vec![0, 1, 8]],
            toggled: vec![1],
            ..Edit::default()
        };
        h.apply(&mut m, edit);
        assert_eq!(m.live_face_count(), original.face_count() - 1);
        assert_eq!(m.positions()[0], [1.0, 2.0, 3.0]);
        assert!(m.is_selected(1));
        let edited = m.clone();
        assert!(h.undo(&mut m));
        assert_eq!(m, original);
        assert!(h.redo(&mut m));
        assert_eq!(m, edited);
        assert!(h.undo(&mut m) && !h.undo(&mut m));
        assert!(h.can_redo());
        h.apply(&mut m, Edit::default());
        assert!(h.can_redo(), "an empty edit changes nothing");
        h.apply(
            &mut m,
            Edit {
                removed: vec![0],
                ..Edit::default()
            },
        );
        assert!(!h.can_redo());
    }

    #[test]
    fn a_selection_undoes_without_touching_the_shape() {
        let original = crate::test_meshes::quad_box(10.0);
        let mut m = original.clone();
        let mut h = History::default();
        h.apply(
            &mut m,
            Edit {
                toggled: vec![0, 2],
                ..Edit::default()
            },
        );
        assert_eq!(m.selected_count(), 2);
        assert!(h.next_undo().is_some_and(Edit::keeps_shape));
        assert!(h.undo(&mut m));
        assert_eq!(m, original);
        assert!(h.next_redo().is_some_and(Edit::keeps_shape));
        assert!(h.redo(&mut m) && m.is_selected(2));
    }
}
