//! SculptWerks — detail-tier level stack | v0.0.65 | Tuesday 22 December 2026
//!
//! The subdivision levels of one object (production notes §4.1, §8): level 0
//! is the quad control cage, each level above it one Catmull-Clark step
//! finer. Each finer level stores, besides its cached mesh, a per-vertex
//! **displacement** measured against the subdivision of the level below, in a
//! local tangent frame — so a broad edit at a low level carries through the
//! levels above it (production notes §4.1), and the detail can be re-anchored
//! onto a changed base (Reproject). The stack rides the object through undo
//! and (from stage 4) the native file.
//!
//! The subdivision itself lives in `werks-detail`; this is the plain data it
//! fills, kept here so [`crate::scene::SceneObject`] can hold it without a
//! dependency cycle. The methods that need to subdivide take the step as a
//! closure (`f: Fn(&RawMesh) -> RawMesh`), which the shell fills with
//! `werks_detail::subdivide`, so this module stays geometry-only and free of
//! that dependency.
//!
//! **Displacement (stage 2, M08).** Editing the shown level moves points
//! without changing the level's topology (the detail tier works with dynamic
//! topology off, so quads stay quads, §4.1). [`DetailStack::capture_shown`]
//! records the edited positions of a finer level as the offset from its
//! subdivided base, each offset expressed in that base vertex's tangent frame
//! (`t`, `b`, `n`). [`DetailStack::recompute_above`] then re-subdivides from
//! the shown level upward and lays each stored displacement back over the new
//! base, so a coarse edit flows up through every finer level. Level 0 (the
//! cage) stores no displacement: its mesh is kept as edited.
//!
//! **Reproject (stage 2, M08).** [`DetailStack::reproject`] re-derives every
//! finer level's displacement from its current mesh against a freshly
//! subdivided base, keeping the shown geometry put while re-anchoring the
//! detail to the current cage frames. With the cage unchanged it is the
//! identity; after the base has been reshaped it carries the existing detail
//! onto it. Carrying detail onto a base of *different* topology (a MeshForge
//! retopology quad base, §4.1, §7) needs a closest-point resample and waits
//! on that base; here topology is one-to-one through subdivision.

use crate::raw::RawMesh;

type V3 = [f64; 3];

fn v3(p: [f32; 3]) -> V3 {
    [p[0] as f64, p[1] as f64, p[2] as f64]
}

fn f32_of(p: V3) -> [f32; 3] {
    [p[0] as f32, p[1] as f32, p[2] as f32]
}

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` as a unit vector, or `fallback` if it is too short to normalize.
fn normalize_or(a: V3, fallback: V3) -> V3 {
    let l = len(a);
    if l > 1e-12 {
        scale(a, 1.0 / l)
    } else {
        fallback
    }
}

/// An orthonormal tangent frame at one vertex: tangent, bitangent, normal.
type Frame = (V3, V3, V3);

/// Expresses an object-space offset in a vertex frame's coordinates.
fn to_frame(delta: V3, (t, b, n): Frame) -> V3 {
    [dot(delta, t), dot(delta, b), dot(delta, n)]
}

/// Turns a frame-space displacement back into an object-space offset.
fn from_frame(s: V3, (t, b, n): Frame) -> V3 {
    add(add(scale(t, s[0]), scale(b, s[1])), scale(n, s[2]))
}

/// A deterministic tangent frame per vertex of `mesh`, every computation in
/// `f64` (production notes §2 item 8). The normal is the sum of the incident
/// live faces' Newell normals; the reference tangent is the first incident
/// edge found in face order, taken perpendicular to the normal. A vertex with
/// no usable normal or tangent falls back to world axes, so the frame is
/// always orthonormal.
fn vertex_frames(mesh: &RawMesh) -> Vec<Frame> {
    let np = mesh.vertex_count();
    let pos: Vec<V3> = mesh.positions().iter().map(|&p| v3(p)).collect();
    let mut normal = vec![[0.0; 3]; np];
    let mut tangent: Vec<Option<V3>> = vec![None; np];
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c = mesh.face(f);
        let k = c.len();
        // Newell's normal, robust for non-planar n-gons.
        let mut fn_ = [0.0; 3];
        for i in 0..k {
            let a = pos[c[i] as usize];
            let b = pos[c[(i + 1) % k] as usize];
            fn_[0] += (a[1] - b[1]) * (a[2] + b[2]);
            fn_[1] += (a[2] - b[2]) * (a[0] + b[0]);
            fn_[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        for i in 0..k {
            let v = c[i] as usize;
            normal[v] = add(normal[v], fn_);
            if tangent[v].is_none() {
                tangent[v] = Some(sub(pos[c[(i + 1) % k] as usize], pos[v]));
            }
        }
    }
    (0..np)
        .map(|v| {
            let n = normalize_or(normal[v], [0.0, 0.0, 1.0]);
            // A reference tangent off the normal; fall back to whichever world
            // axis is least parallel to the normal.
            let raw = tangent[v].unwrap_or([1.0, 0.0, 0.0]);
            let mut t = normalize_or(sub(raw, scale(n, dot(raw, n))), [0.0; 3]);
            if len(t) < 0.5 {
                let axis = if n[0].abs() < 0.9 {
                    [1.0, 0.0, 0.0]
                } else {
                    [0.0, 1.0, 0.0]
                };
                t = normalize_or(sub(axis, scale(n, dot(axis, n))), [1.0, 0.0, 0.0]);
            }
            let b = cross(n, t);
            (t, b, n)
        })
        .collect()
}

/// Lays a frame-space displacement field over `base`, returning the
/// reconstructed mesh. A field shorter than the mesh leaves the remaining
/// points on the base (new points carry no detail).
fn apply(base: &RawMesh, disp: &[V3]) -> RawMesh {
    let frames = vertex_frames(base);
    let mut out = base.clone();
    for (v, &d) in disp.iter().enumerate().take(base.vertex_count()) {
        let p = add(v3(base.positions()[v]), from_frame(d, frames[v]));
        out.set_position(v, f32_of(p));
    }
    out
}

/// The frame-space displacement of `mesh` from `base`, one offset per vertex;
/// zero where the two disagree in point count (a guard — detail-tier levels
/// hold their topology, so they should always agree).
fn capture(base: &RawMesh, mesh: &RawMesh) -> Vec<V3> {
    if mesh.vertex_count() != base.vertex_count() {
        return vec![[0.0; 3]; base.vertex_count()];
    }
    let frames = vertex_frames(base);
    (0..base.vertex_count())
        .map(|v| {
            let delta = sub(v3(mesh.positions()[v]), v3(base.positions()[v]));
            to_frame(delta, frames[v])
        })
        .collect()
}

/// An object's subdivision levels and the one on show.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailStack {
    /// One cached mesh per level, level 0 the control cage; never empty.
    levels: Vec<RawMesh>,
    /// One displacement field per level, against the subdivision of the level
    /// below; `disp[0]` is unused (the cage carries no displacement).
    disp: Vec<Vec<V3>>,
    /// The level on show, an index into `levels`.
    current: usize,
}

impl DetailStack {
    /// A new stack holding `base` as level 0, shown.
    pub fn new(base: RawMesh) -> Self {
        Self {
            levels: vec![base],
            disp: vec![Vec::new()],
            current: 0,
        }
    }

    /// The level on show.
    pub fn current(&self) -> usize {
        self.current
    }

    /// The highest level the stack holds.
    pub fn top(&self) -> usize {
        self.levels.len() - 1
    }

    /// The mesh of the level on show.
    pub fn shown(&self) -> &RawMesh {
        &self.levels[self.current]
    }

    /// Records the edited mesh of the shown level. The cage (level 0) keeps it
    /// as given; a finer level keeps it as displacement from its subdivided
    /// base (`f` the subdivision step), so the edit survives navigation and
    /// rides up when a coarser level moves.
    pub fn capture_shown<F: Fn(&RawMesh) -> RawMesh>(&mut self, edited: &RawMesh, f: F) {
        if self.current == 0 {
            self.levels[0] = edited.clone();
            return;
        }
        let base = f(&self.levels[self.current - 1]);
        self.disp[self.current] = capture(&base, edited);
        self.levels[self.current] = edited.clone();
    }

    /// Re-subdivides from the shown level upward and lays each stored
    /// displacement back over the new base, so an edit at the shown level
    /// carries through every finer level (production notes §4.1). `f` is the
    /// subdivision step.
    pub fn recompute_above<F: Fn(&RawMesh) -> RawMesh>(&mut self, f: F) {
        for i in (self.current + 1)..=self.top() {
            let base = f(&self.levels[i - 1]);
            self.levels[i] = apply(&base, &self.disp[i]);
        }
    }

    /// Re-derives every finer level's displacement from its current mesh
    /// against a freshly subdivided base, keeping the shown geometry put while
    /// re-anchoring the detail to the current cage (production notes §4.1,
    /// Reproject). `f` is the subdivision step.
    pub fn reproject<F: Fn(&RawMesh) -> RawMesh>(&mut self, f: F) {
        for i in 1..=self.top() {
            let base = f(&self.levels[i - 1]);
            self.disp[i] = capture(&base, &self.levels[i]);
        }
    }

    /// Whether there is a finer stored level to step up to.
    pub fn can_step_up(&self) -> bool {
        self.current + 1 < self.levels.len()
    }

    /// Whether there is a coarser level to step down to.
    pub fn can_step_down(&self) -> bool {
        self.current > 0
    }

    /// Steps up to the next finer level if there is one; returns whether it
    /// moved.
    pub fn step_up(&mut self) -> bool {
        let can = self.can_step_up();
        if can {
            self.current += 1;
        }
        can
    }

    /// Steps down to the next coarser level if there is one; returns whether
    /// it moved.
    pub fn step_down(&mut self) -> bool {
        let can = self.can_step_down();
        if can {
            self.current -= 1;
        }
        can
    }

    /// Drops any levels above the shown one, adds `finer` as the new top and
    /// shows it. `finer` is a plain subdivision of the shown level, so it
    /// starts with no displacement of its own. Returns the new level's index.
    pub fn push(&mut self, finer: RawMesh) -> usize {
        self.levels.truncate(self.current + 1);
        self.disp.truncate(self.current + 1);
        self.disp.push(vec![[0.0; 3]; finer.vertex_count()]);
        self.levels.push(finer);
        self.current = self.levels.len() - 1;
        self.current
    }

    /// The control cage (level 0).
    pub fn cage(&self) -> &RawMesh {
        &self.levels[0]
    }

    /// The per-level displacement fields; `[0]` is the cage's (unused).
    pub fn displacements(&self) -> &[Vec<V3>] {
        &self.disp
    }

    /// A stack rebuilt from its saved parts (`werks-io`): the cage, one
    /// displacement field per level (`[0]` the cage's, unused) and the shown
    /// level. The finer levels' cached meshes are placeholders until
    /// [`Self::hydrate`] re-subdivides them (M08 stage 4, option B — the
    /// loader owns the subdivision step, so this crate stays free of
    /// `werks-detail`).
    pub fn from_parts(cage: RawMesh, disp: Vec<Vec<V3>>, current: usize) -> Self {
        let count = disp.len().max(1);
        let levels = vec![cage; count];
        Self {
            levels,
            disp,
            current: current.min(count - 1),
        }
    }

    /// Rebuilds every finer level's cached mesh from the cage and the stored
    /// displacement fields, `f` the subdivision step. Used once after
    /// [`Self::from_parts`] on open.
    pub fn hydrate<F: Fn(&RawMesh) -> RawMesh>(&mut self, f: F) {
        for i in 1..self.levels.len() {
            let base = f(&self.levels[i - 1]);
            self.levels[i] = apply(&base, &self.disp[i]);
        }
    }

    /// Reconstructs the shown level from the cage, adding each `(level, disp)`
    /// object-space injection to that level before carrying on up, so a
    /// sculpt layer anchored at a level rides up through the finer levels on
    /// the detail's own frames (M08 detail-tier layers). `f` is the
    /// subdivision step. With no injections this reproduces [`Self::shown`].
    pub fn reconstruct_with<F: Fn(&RawMesh) -> RawMesh>(
        &self,
        inject: &[(usize, Vec<[f32; 3]>)],
        f: F,
    ) -> RawMesh {
        let add_at = |mesh: &mut RawMesh, level: usize| {
            for (_, disp) in inject.iter().filter(|(l, _)| *l == level) {
                for (p, d) in disp.iter().enumerate().take(mesh.vertex_count()) {
                    let q = mesh.positions()[p];
                    mesh.set_position(p, [q[0] + d[0], q[1] + d[1], q[2] + d[2]]);
                }
            }
        };
        let mut work = self.levels[0].clone();
        add_at(&mut work, 0);
        for i in 1..=self.current {
            work = apply(&f(&work), &self.disp[i]);
            add_at(&mut work, i);
        }
        work
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_meshes::quad_box;

    /// A stand-in subdivision for the stack's own tests (the real one lives in
    /// `werks-detail`, which this crate must not depend on): the identity, so
    /// every level shares the cage's topology and point count. Enough to
    /// exercise capture, recompute and reproject; end-to-end Catmull-Clark
    /// propagation is tested in `werks-detail`.
    fn same(m: &RawMesh) -> RawMesh {
        m.clone()
    }

    fn moved(mut m: RawMesh, v: usize, to: [f32; 3]) -> RawMesh {
        m.set_position(v, to);
        m
    }

    #[test]
    fn a_new_stack_shows_its_base_and_steps_nowhere() {
        let mut s = DetailStack::new(quad_box(10.0));
        assert_eq!((s.current(), s.top()), (0, 0));
        assert!(!s.can_step_up() && !s.can_step_down());
        assert!(!s.step_up() && !s.step_down());
        assert_eq!(s.shown().face_count(), 6);
    }

    #[test]
    fn push_adds_a_level_and_steps_round_trip() {
        let mut s = DetailStack::new(quad_box(10.0));
        let finer = {
            let mut m = quad_box(20.0);
            m.name = "finer".into();
            m
        };
        assert_eq!(s.push(finer), 1);
        assert_eq!((s.current(), s.top()), (1, 1));
        assert!(s.can_step_down() && !s.can_step_up());
        assert!(s.step_down());
        assert_eq!(s.current(), 0);
        assert_eq!(s.shown().name, "Quad Box");
        assert!(s.step_up());
        assert_eq!(s.shown().name, "finer");
    }

    #[test]
    fn push_above_a_stepped_down_level_drops_the_finer_levels() {
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(quad_box(20.0));
        s.push(quad_box(30.0));
        assert_eq!(s.top(), 2);
        s.step_down();
        s.step_down();
        assert_eq!(s.current(), 0);
        s.push(quad_box(40.0));
        assert_eq!((s.current(), s.top()), (1, 1));
    }

    #[test]
    fn from_parts_and_hydrate_rebuild_the_levels() {
        // The loader's path (M08 stage 4): a stack with a captured finer edit,
        // taken apart into its saved pieces and rebuilt, shows the same mesh.
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(same(s.shown()));
        let edited = moved(s.shown().clone(), 0, [9.0, 1.0, 2.0]);
        s.capture_shown(&edited, same);
        let want = s.shown().positions().to_vec();
        let mut rebuilt =
            DetailStack::from_parts(s.cage().clone(), s.displacements().to_vec(), s.current());
        rebuilt.hydrate(same);
        assert_eq!((rebuilt.current(), rebuilt.top()), (1, 1));
        assert_eq!(rebuilt.shown().positions(), want.as_slice());
    }

    #[test]
    fn reconstruct_with_injects_layers_and_zero_removes_exactly() {
        // A stack with one (identity-subdivided) finer level carrying a detail
        // edit. A level-0 layer injection shows at the shown level; a zero
        // injection reconstructs to the layer-free mesh exactly — the M08
        // detail-tier "strength 0 removes the layer's change exactly" guarantee.
        let base = quad_box(10.0);
        let mut s = DetailStack::new(base.clone());
        s.push(same(s.shown()));
        let edited = moved(s.shown().clone(), 1, [0.0, 3.0, 0.0]);
        s.capture_shown(&edited, same);
        s.recompute_above(same);
        let n = base.vertex_count();

        let without = s.reconstruct_with(&[], same);
        // A zero injection changes nothing, detail intact.
        let zero = s.reconstruct_with(&[(0, vec![[0.0; 3]; n])], same);
        for p in 0..zero.vertex_count() {
            for k in 0..3 {
                assert!((zero.positions()[p][k] - without.positions()[p][k]).abs() < 1e-9);
            }
        }
        // A level-0 layer that pushes point 0 by +5 in x shows at the shown
        // (finer) level: point 0, whose own displacement is zero, moves exactly.
        let mut d0 = vec![[0.0_f32; 3]; n];
        d0[0] = [5.0, 0.0, 0.0];
        let with = s.reconstruct_with(&[(0, d0)], same);
        let w = with.positions()[0];
        let o = without.positions()[0];
        assert!((w[0] - o[0] - 5.0).abs() < 1e-4);
        assert!((w[1] - o[1]).abs() < 1e-4 && (w[2] - o[2]).abs() < 1e-4);
    }

    #[test]
    fn reconstruct_with_anchors_an_injection_to_its_level() {
        // An injection anchored at the finer level only appears there, not at
        // the base: stepping below the anchor hides it.
        let base = quad_box(10.0);
        let mut s = DetailStack::new(base.clone());
        s.push(same(s.shown()));
        s.recompute_above(same);
        let n = base.vertex_count();
        let mut d1 = vec![[0.0_f32; 3]; n];
        d1[2] = [0.0, 0.0, 4.0];
        // Anchored at level 1: shows now (current == 1).
        let with = s.reconstruct_with(&[(1, d1.clone())], same);
        let without = s.reconstruct_with(&[], same);
        assert!((with.positions()[2][2] - without.positions()[2][2] - 4.0).abs() < 1e-4);
        // Step down to the base: the level-1 injection is not reached.
        s.step_down();
        let shown = s.reconstruct_with(&[(1, d1)], same);
        for p in 0..shown.vertex_count() {
            for k in 0..3 {
                assert!((shown.positions()[p][k] - base.positions()[p][k]).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_fresh_level_holds_no_displacement() {
        // A pushed subdivision reconstructs to its base exactly.
        let mut s = DetailStack::new(quad_box(10.0));
        let base = same(s.shown());
        s.push(base.clone());
        s.recompute_above(same);
        assert_eq!(s.shown().positions(), base.positions());
    }

    #[test]
    fn an_edit_at_a_finer_level_survives_navigation() {
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(same(s.shown()));
        // Move a point at level 1 and record it.
        let edited = moved(s.shown().clone(), 0, [9.0, 1.0, 2.0]);
        s.capture_shown(&edited, same);
        assert_eq!(s.shown().positions()[0], [9.0, 1.0, 2.0]);
        // Down to the cage and back up: the finer edit is still there.
        s.step_down();
        s.recompute_above(same);
        s.step_up();
        let back = s.shown().positions()[0];
        for a in 0..3 {
            assert!((back[a] - [9.0, 1.0, 2.0][a]).abs() < 1e-3, "kept the edit");
        }
    }

    #[test]
    fn a_coarse_edit_carries_up_to_the_finer_level() {
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(same(s.shown()));
        // A detail bump at level 1: vertex 0 pushed +2 in z.
        let base0 = v3(s.shown().positions()[0]);
        let bumped = f32_of(add(base0, [0.0, 0.0, 2.0]));
        let edited = moved(s.shown().clone(), 0, bumped);
        s.capture_shown(&edited, same);
        // Step down and shift the whole cage +4 in x; capture and recompute.
        s.step_down();
        let mut cage = s.shown().clone();
        for i in 0..cage.vertex_count() {
            let p = cage.positions()[i];
            cage.set_position(i, [p[0] + 4.0, p[1], p[2]]);
        }
        s.capture_shown(&cage, same);
        s.recompute_above(same);
        s.step_up();
        // The finer level's vertex 0 followed the cage's x shift and still
        // carries its own +z detail bump (a pure translation leaves the
        // tangent frames, so the bump reproduces in object space).
        let up = s.shown().positions()[0];
        let want = [
            base0[0] as f32 + 4.0,
            base0[1] as f32,
            base0[2] as f32 + 2.0,
        ];
        for a in 0..3 {
            assert!(
                (up[a] - want[a]).abs() < 1e-3,
                "coarse shift carried up with detail: got {up:?}, want {want:?}"
            );
        }
    }

    #[test]
    fn reproject_keeps_the_shown_geometry() {
        let mut s = DetailStack::new(quad_box(10.0));
        s.push(same(s.shown()));
        let edited = moved(s.shown().clone(), 2, [3.0, 4.0, 5.0]);
        s.capture_shown(&edited, same);
        let before: Vec<[f32; 3]> = s.shown().positions().to_vec();
        s.reproject(same);
        let after = s.shown().positions();
        for (b, a) in before.iter().zip(after) {
            for k in 0..3 {
                assert!((b[k] - a[k]).abs() < 1e-3, "reproject leaves the shape put");
            }
        }
    }
}
