//! SculptWerks — the scene's objects | v0.0.62 | Tuesday 22 December 2026
//!
//! The objects of a scene, as the Objects list shows them (production notes
//! §4.9): each a mesh with its name, whether it is shown and whether it is
//! locked; one object is active at a time. Tools work on the active object;
//! the others stay on the canvas, faded. A hidden object is not drawn and
//! a locked one cannot be made active or changed.
//!
//! **Volume objects** (0.0.15): an object in the volume tier carries its
//! field ([`SceneObject::volume`]); its mesh is the field's surface. An
//! object is in one tier at a time.
//!
//! **Material profiles** (0.0.27): the scene holds its profiles
//! ([`Scene::profiles`], `profile.rs`) and a default; each object may name
//! its own ([`SceneObject::profile`]). An object with none uses the
//! default ([`Scene::profile_of`]), as the suite's `SUITE_FORMAT.md` §2.
//!
//! **Object origin** (0.0.30, SD-SW-010): each object's own point, mm, in
//! the scene's space ([`SceneObject::origin`]); (0, 0, 0) to start. It
//! moves only by Set Origin; the points are always measured from the world
//! origin.
//!
//! **Modifier stack** (0.0.39, M10): each object carries its stack
//! ([`SceneObject::modifiers`], `modifier.rs`); its mesh is the base the
//! stack works on, never changed by it until a modifier is applied. A
//! Boolean names its cutters by object name: renaming an object renames it
//! in every stack (0.0.40).

use crate::modifier::Modifier;
use crate::profile::Profile;
use crate::raw::RawMesh;

/// One object of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneObject {
    /// The mesh; its name is the object's name.
    pub mesh: RawMesh,
    /// Shown on the canvas.
    pub visible: bool,
    /// Cannot be made active or changed.
    pub locked: bool,
    /// The field, when the object is in the volume tier.
    pub volume: Option<Box<crate::field::Field>>,
    /// Its material profile, by index into [`Scene::profiles`]; `None`
    /// uses the default (0.0.27).
    pub profile: Option<usize>,
    /// Its origin, mm (0.0.30).
    pub origin: [f64; 3],
    /// Its modifier stack, first applied first (0.0.39).
    pub modifiers: Vec<Modifier>,
    /// Its detail-tier subdivision levels, once subdivided; `None` until
    /// then (0.0.60, M08). The shown level's mesh mirrors [`Self::mesh`].
    pub detail: Option<crate::detail::DetailStack>,
    /// Its sculpt layers (surface tier), once a layer is made; `None` until
    /// then (0.0.62, M08). The composed mesh mirrors [`Self::mesh`].
    pub layers: Option<crate::layers::LayerStack>,
}

impl SceneObject {
    /// A shown, unlocked object holding `mesh`.
    pub fn new(mesh: RawMesh) -> Self {
        Self {
            mesh,
            visible: true,
            locked: false,
            volume: None,
            profile: None,
            origin: [0.0; 3],
            modifiers: Vec::new(),
            detail: None,
            layers: None,
        }
    }
}

/// A scene's profiles, its default, and each object's own (by list
/// order): what the Material Profiles window edits as one undo step.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProfileState {
    /// The profiles.
    pub profiles: Vec<Profile>,
    /// The default profile.
    pub default_profile: Option<usize>,
    /// Each object's own profile.
    pub own: Vec<Option<usize>>,
}

/// The scene: its objects in list order, and the active one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// The objects, in the order listed.
    pub objects: Vec<SceneObject>,
    /// The active object, by index; `None` with no objects, or when every
    /// object is hidden or locked.
    pub active: Option<usize>,
    /// The material profiles, whether or not a part uses them (0.0.27).
    pub profiles: Vec<Profile>,
    /// The profile a part with none of its own uses.
    pub default_profile: Option<usize>,
}

impl Scene {
    /// Whether the scene has no objects.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    /// The active object, if any.
    pub fn active(&self) -> Option<&SceneObject> {
        self.active.and_then(|i| self.objects.get(i))
    }

    /// The profile object `i` designs to: its own, else the default.
    pub fn profile_of(&self, i: usize) -> Option<&Profile> {
        let o = self.objects.get(i)?;
        o.profile
            .or(self.default_profile)
            .and_then(|k| self.profiles.get(k))
    }

    /// Adds a blank profile named `name` (kept apart from the others' names
    /// as objects' are); returns its index.
    pub fn add_profile(&mut self, name: &str) -> usize {
        let taken = |n: &str, ps: &[Profile]| ps.iter().any(|p| p.name == n);
        let name = if name.trim().is_empty() {
            "Profile"
        } else {
            name
        };
        let mut n = name.to_owned();
        // As object names: `name.001`, `name.002` … from the name less its
        // own number.
        let base = match name.rsplit_once('.') {
            Some((b, d)) if d.len() == 3 && d.bytes().all(|c| c.is_ascii_digit()) => b,
            _ => name,
        };
        let mut k = 1;
        while taken(&n, &self.profiles) {
            n = format!("{base}.{k:03}");
            k += 1;
        }
        self.profiles.push(Profile::blank(n));
        self.profiles.len() - 1
    }

    /// Removes profile `k`: parts that used it, and the default if it was
    /// the default, use none; later indices move down.
    pub fn remove_profile(&mut self, k: usize) {
        if k >= self.profiles.len() {
            return;
        }
        self.profiles.remove(k);
        let fix = |x: Option<usize>| match x {
            Some(i) if i == k => None,
            Some(i) if i > k => Some(i - 1),
            other => other,
        };
        for o in &mut self.objects {
            o.profile = fix(o.profile);
        }
        self.default_profile = fix(self.default_profile);
    }

    /// The index of a profile equal to `p` in every field, adding it (its
    /// name kept apart from the others') if there is none: for profiles
    /// arriving with an import.
    pub fn take_profile(&mut self, p: &Profile) -> usize {
        if let Some(k) = self.profiles.iter().position(|q| q == p) {
            return k;
        }
        let k = self.add_profile(&p.name);
        let name = std::mem::take(&mut self.profiles[k].name);
        self.profiles[k] = Profile { name, ..p.clone() };
        k
    }

    /// The profiles, the default and each object's own, for an undo step.
    pub fn profile_state(&self) -> ProfileState {
        ProfileState {
            profiles: self.profiles.clone(),
            default_profile: self.default_profile,
            own: self.objects.iter().map(|o| o.profile).collect(),
        }
    }

    /// Sets the profiles, the default and each object's own from `state`;
    /// returns them as they were. Objects past `state`'s list keep theirs.
    pub fn set_profile_state(&mut self, state: ProfileState) -> ProfileState {
        let before = self.profile_state();
        self.profiles = state.profiles;
        let n = self.profiles.len();
        self.default_profile = state.default_profile.filter(|&k| k < n);
        for (o, own) in self.objects.iter_mut().zip(state.own) {
            o.profile = own.filter(|&k| k < n);
        }
        before
    }

    /// Adds `imported`'s objects after this scene's, names kept apart, each
    /// shown, locked and in its tier as it was (a volume object keeps its
    /// field, 0.0.28); the last that can be becomes active. Its material
    /// profiles come too, an equal one found rather than added twice, and
    /// each object keeps the profile it designed to: its own, else the
    /// imported file's default (0.0.27).
    pub fn import(&mut self, imported: Scene) {
        let map: Vec<usize> = imported
            .profiles
            .iter()
            .map(|p| self.take_profile(p))
            .collect();
        for o in imported.objects {
            let profile = o
                .profile
                .or(imported.default_profile)
                .and_then(|k| map.get(k).copied());
            let i = self.add(o.mesh);
            let added = &mut self.objects[i];
            added.visible = o.visible;
            added.locked = o.locked;
            added.volume = o.volume;
            added.profile = profile;
        }
        self.settle_active();
    }

    /// The parts whose own profile is `k`.
    pub fn users_of(&self, k: usize) -> usize {
        self.objects.iter().filter(|o| o.profile == Some(k)).count()
    }

    /// The active object, if any, to change.
    pub fn active_mut(&mut self) -> Option<&mut SceneObject> {
        self.active.and_then(|i| self.objects.get_mut(i))
    }

    /// Whether object `i` can be made active: shown and not locked.
    pub fn can_activate(&self, i: usize) -> bool {
        self.objects.get(i).is_some_and(|o| o.visible && !o.locked)
    }

    /// Adds `mesh` as a new object at the end of the list, named so no two
    /// objects share a name, and makes it active. Returns its index.
    pub fn add(&mut self, mut mesh: RawMesh) -> usize {
        mesh.name = self.free_name(&mesh.name);
        self.objects.push(SceneObject::new(mesh));
        let i = self.objects.len() - 1;
        self.active = Some(i);
        i
    }

    /// `name`, or `name.001`, `name.002` … (Blender's pattern) if an
    /// object already has it.
    pub fn free_name(&self, name: &str) -> String {
        let name = if name.trim().is_empty() {
            "Object"
        } else {
            name
        };
        let taken = |n: &str| self.objects.iter().any(|o| o.mesh.name == n);
        if !taken(name) {
            return name.to_owned();
        }
        let base = match name.rsplit_once('.') {
            Some((b, n)) if n.len() == 3 && n.bytes().all(|c| c.is_ascii_digit()) => b,
            _ => name,
        };
        (1..)
            .map(|k| format!("{base}.{k:03}"))
            .find(|n| !taken(n))
            .unwrap_or_else(|| base.to_owned())
    }

    /// Makes object `i` active, if it can be; returns whether it is now.
    pub fn activate(&mut self, i: usize) -> bool {
        if self.can_activate(i) {
            self.active = Some(i);
            true
        } else {
            false
        }
    }

    /// Keeps the active object one that can be active: if it was hidden
    /// or locked, the next object down the list that can be (wrapping to
    /// the top) takes over, or none.
    pub fn settle_active(&mut self) {
        if self.active.is_some_and(|i| self.can_activate(i)) {
            return;
        }
        let n = self.objects.len();
        let from = self.active.map_or(0, |i| i + 1);
        self.active = (0..n)
            .map(|k| (from + k) % n)
            .find(|&i| self.can_activate(i));
    }

    /// Shows or hides object `i`.
    pub fn set_visible(&mut self, i: usize, visible: bool) {
        if let Some(o) = self.objects.get_mut(i) {
            o.visible = visible;
        }
        self.settle_active();
    }

    /// Locks or unlocks object `i`.
    pub fn set_locked(&mut self, i: usize, locked: bool) {
        if let Some(o) = self.objects.get_mut(i) {
            o.locked = locked;
        }
        self.settle_active();
    }

    /// Renames object `i`, keeping names apart; returns the name given.
    pub fn rename(&mut self, i: usize, name: &str) -> Option<String> {
        let current = self.objects.get(i)?.mesh.name.clone();
        if current == name {
            return Some(current);
        }
        let free = self.free_name(name);
        self.objects[i].mesh.name = free.clone();
        // Booleans that cut with it follow the new name (0.0.40).
        for o in &mut self.objects {
            for m in &mut o.modifiers {
                m.values.rename_object(&current, &free);
            }
        }
        Some(free)
    }

    /// The objects `which` (in list order, each once) as one mesh called
    /// `name`, as [`Scene::combine`] would make it, the scene unchanged:
    /// packed, groups of the same name merged. `None` when `which` names no
    /// object. Export writes it (production notes §4.11).
    pub fn joined(&self, which: &[usize], name: &str) -> Option<RawMesh> {
        let mut which: Vec<usize> = which
            .iter()
            .copied()
            .filter(|&i| i < self.objects.len())
            .collect();
        which.sort_unstable();
        which.dedup();
        let mut out = RawMesh::new(name);
        for &i in &which {
            append(&mut out, &self.objects[i].mesh.compacted());
        }
        (!which.is_empty()).then_some(out)
    }

    /// Combine (production notes §4.9): puts the objects `which` into one,
    /// without joining their surfaces, as Blender's Join: the first listed
    /// keeps its name and place, the others' faces, points and vertex
    /// groups are added to it (groups of the same name merge), and they
    /// leave the list. The result is active, and a surface (a volume
    /// object's field is let go). Locked objects are left out.
    /// Returns the combined object's index, or `None` with fewer than two.
    pub fn combine(&mut self, which: &[usize]) -> Option<usize> {
        let mut which: Vec<usize> = which
            .iter()
            .copied()
            .filter(|&i| self.objects.get(i).is_some_and(|o| !o.locked))
            .collect();
        which.sort_unstable();
        which.dedup();
        if which.len() < 2 {
            return None;
        }
        let first = which[0];
        let mut target = self.objects[first].mesh.compacted();
        for &i in &which[1..] {
            append(&mut target, &self.objects[i].mesh.compacted());
        }
        self.objects[first].mesh = target;
        // A combined object is a surface: its parts' fields no longer
        // describe it.
        self.objects[first].volume = None;
        // One profile if the parts share one, else none (SUITE_FORMAT §2).
        let own = self.objects[first].profile;
        if which[1..].iter().any(|&i| self.objects[i].profile != own) {
            self.objects[first].profile = None;
        }
        for &i in which[1..].iter().rev() {
            self.objects.remove(i);
        }
        self.active = Some(first);
        self.settle_active();
        Some(first)
    }
}

/// Adds `other`'s points, faces and vertex groups to `target`.
fn append(target: &mut RawMesh, other: &RawMesh) {
    let base = target.vertex_count() as u32;
    let before = target.vertex_count();
    for &p in other.positions() {
        target.add_vertex(p);
    }
    let mut corners = Vec::new();
    for f in 0..other.face_count() {
        corners.clear();
        corners.extend(other.face(f).iter().map(|&v| base + v));
        target.add_face(&corners);
    }
    for g in other.vertex_groups() {
        let at = match target.vertex_groups().iter().position(|t| t.name == g.name) {
            Some(at) => at,
            None => target.insert_vertex_group(usize::MAX, g.name.clone()),
        };
        for p in 0..other.vertex_count() {
            if let Some(w) = g.weight(p) {
                target.set_weight(at, before + p, Some(w));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_meshes::quad_box;

    fn named(name: &str, size: f32) -> RawMesh {
        let mut m = quad_box(size);
        m.name = name.into();
        m
    }

    #[test]
    fn names_are_kept_apart_as_blender_does() {
        let mut s = Scene::default();
        s.add(named("Cube", 1.0));
        s.add(named("Cube", 1.0));
        s.add(named("Cube.001", 1.0));
        s.add(named("", 1.0));
        let names: Vec<&str> = s.objects.iter().map(|o| o.mesh.name.as_str()).collect();
        assert_eq!(names, ["Cube", "Cube.001", "Cube.002", "Object"]);
        assert_eq!(s.active, Some(3));
    }

    #[test]
    fn hidden_or_locked_objects_give_up_the_active_place() {
        let mut s = Scene::default();
        s.add(named("A", 1.0));
        s.add(named("B", 1.0));
        s.add(named("C", 1.0));
        s.activate(1);
        s.set_visible(1, false);
        assert_eq!(s.active, Some(2));
        s.set_locked(2, true);
        assert_eq!(s.active, Some(0));
        assert!(!s.activate(2));
        s.set_locked(0, true);
        assert_eq!(s.active, None);
        s.set_visible(1, true);
        s.settle_active();
        assert_eq!(s.active, Some(1));
    }

    #[test]
    fn joined_leaves_the_scene_as_it_is() {
        let mut s = Scene::default();
        let mut a = named("A", 10.0);
        let g = a.insert_vertex_group(0, "rim".into());
        a.set_weight(g, 0, Some(0.5));
        s.add(a);
        s.add(named("B", 5.0));
        let before = s.clone();
        let j = s.joined(&[1, 0, 1], "both").unwrap();
        assert_eq!(s, before);
        assert_eq!(j.name, "both");
        let (a, b) = (&s.objects[0].mesh, &s.objects[1].mesh);
        assert_eq!(j.vertex_count(), a.vertex_count() + b.vertex_count());
        assert_eq!(j.face_count(), a.face_count() + b.face_count());
        assert_eq!(j.vertex_groups()[0].weight(0), Some(0.5));
        assert!(s.joined(&[7], "none").is_none());
    }

    #[test]
    fn profiles_are_kept_by_index_through_removal() {
        let mut s = Scene::default();
        s.add(named("A", 1.0));
        s.add(named("B", 1.0));
        let a = s.add_profile("Zirconia");
        let b = s.add_profile("Zirconia");
        assert_eq!(s.profiles[b].name, "Zirconia.001");
        s.objects[0].profile = Some(b);
        s.default_profile = Some(a);
        assert_eq!(
            s.profile_of(0).map(|p| p.name.as_str()),
            Some("Zirconia.001")
        );
        assert_eq!(s.profile_of(1).map(|p| p.name.as_str()), Some("Zirconia"));
        assert_eq!(s.users_of(b), 1);
        s.remove_profile(a);
        assert_eq!((s.objects[0].profile, s.default_profile), (Some(0), None));
        assert!(s.profile_of(1).is_none());
        // An equal profile is found; a different one of the same name kept
        // apart.
        let mut z = s.profiles[0].clone();
        assert_eq!(s.take_profile(&z), 0);
        z.max_wall_mm = Some(3.0);
        let k = s.take_profile(&z);
        assert_eq!((k, s.profiles[k].name.as_str()), (1, "Zirconia.002"));
        assert_eq!(s.profiles[k].max_wall_mm, Some(3.0));
        let k = s.take_profile(&Profile::blank("Zirconia.002"));
        assert_eq!(s.profiles[k].name, "Zirconia.003");
    }

    #[test]
    fn imported_objects_keep_their_fields_and_profiles() {
        let mut here = Scene::default();
        here.add(named("Part", 1.0));
        let k = here.add_profile("Alumina");
        here.objects[0].profile = Some(k);
        let mut there = Scene::default();
        there.add(named("Part", 2.0));
        there.add(named("Hidden", 1.0));
        there.objects[0].volume = Some(Box::new(crate::field::Field {
            voxel: 0.5,
            origin: [0.0; 3],
            base: [0; 3],
            dims: [1; 3],
            slots: vec![1],
            bricks: Vec::new(),
        }));
        there.objects[1].visible = false;
        there.profiles = here.profiles.clone();
        there.add_profile("Zirconia");
        there.default_profile = Some(1);
        there.objects[0].profile = Some(0);
        here.import(there);
        assert_eq!(here.objects.len(), 3);
        let (a, b) = (&here.objects[1], &here.objects[2]);
        assert_eq!(a.mesh.name, "Part.001");
        assert!(a.volume.is_some(), "the field came with it");
        assert!(!b.visible && b.volume.is_none());
        // The equal profile is found, the other added; the default carried
        // to the part that had none of its own.
        assert_eq!(here.profiles.len(), 2);
        assert_eq!((a.profile, b.profile), (Some(0), Some(1)));
        assert!(here.active.is_some_and(|i| here.can_activate(i)));
    }

    #[test]
    fn combine_puts_objects_into_one_without_joining() {
        let mut s = Scene::default();
        let mut a = named("A", 10.0);
        let g = a.insert_vertex_group(0, "rim".into());
        a.set_weight(g, 0, Some(0.5));
        s.add(a);
        s.add(named("B", 5.0));
        let mut c = named("C", 2.0);
        let g = c.insert_vertex_group(0, "rim".into());
        c.set_weight(g, 1, Some(1.0));
        s.add(c);
        assert_eq!(s.combine(&[2, 0, 2]), Some(0));
        assert_eq!(s.objects.len(), 2);
        let m = &s.objects[0].mesh;
        assert_eq!(
            (m.name.as_str(), m.vertex_count(), m.face_count()),
            ("A", 16, 12)
        );
        assert_eq!(m.vertex_groups().len(), 1);
        assert_eq!(m.vertex_groups()[0].weight(0), Some(0.5));
        // C's one weighted point is among its eight, after A's.
        let rim = &m.vertex_groups()[0];
        let from_c: Vec<Option<f32>> = (8..16).map(|p| rim.weight(p)).collect();
        assert_eq!(from_c.iter().filter(|w| **w == Some(1.0)).count(), 1);
        assert_eq!(from_c.iter().filter(|w| w.is_none()).count(), 7);
        assert_eq!(s.objects[1].mesh.name, "B");
        assert_eq!(s.active, Some(0));
        s.set_locked(1, true);
        assert_eq!(s.combine(&[0, 1]), None);
    }

    #[test]
    fn a_renamed_cutter_is_renamed_in_the_stacks() {
        use crate::modifier::{Kind, Modifier, Values};
        let mut s = Scene::default();
        let a = s.add(RawMesh::new("Body"));
        let b = s.add(RawMesh::new("Ball"));
        let mut m = Modifier::new(Kind::Boolean);
        if let Values::Boolean(v) = &mut m.values {
            v.cutters = vec!["Ball".into()];
        }
        s.objects[a].modifiers.push(m);
        s.rename(b, "Sphere");
        assert_eq!(
            s.objects[a].modifiers[0].values.cutters(),
            ["Sphere".to_string()]
        );
    }
}
