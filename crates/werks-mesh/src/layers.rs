//! SculptWerks — sculpt layers | v0.0.65 | Tuesday 22 December 2026
//!
//! Sculpt layers of one object (production notes §4.1, §3 M08): each layer
//! holds a per-point displacement, with a strength and a mute, so a sculpt
//! can be built in parts that are turned up, down or off after the fact. A
//! layer's strength at 0 removes its change exactly (M08's acceptance).
//!
//! A layer keeps one object-space displacement per point, so it needs the
//! point count to hold while it lives (dynamic topology off).
//!
//! **Anchor level (M08 detail-tier layers).** Each layer is anchored to the
//! detail level it was made on and holds its displacement in that level's
//! point space. A surface object with no detail anchors every layer at level
//! 0, which is the whole of the surface-tier behaviour. On a detail object
//! the shell composes a layer onto the detail base at its anchor level and
//! carries it up through the finer levels with the detail's own frames
//! ([`crate::detail::DetailStack::reconstruct_with`]); the displacement itself
//! stays object space, so a strength of 0 removes the layer's change exactly
//! at every level.
//!
//! **The shown mesh carries the layers.** The object's mesh is always the
//! composed result: a layer is applied by moving the mesh, and turned off by
//! moving it back ([`LayerStack::set_strength`], [`LayerStack::set_muted`]),
//! each change made against the mesh in place so nothing is recomputed from a
//! stored base.
//!
//! **Recording is derived, not accumulated.** The layer marked recording
//! takes strokes, but a stroke is not added to the layer as it lands — the
//! stroke edits the mesh through the ordinary sculpt session, so its undo
//! works untouched. The recording layer's displacement is worked out as the
//! mesh now minus [`LayerStack::rec_base`] (the mesh when recording began,
//! with the layer's earlier displacement removed) only when recording stops
//! or a strength or mute change needs it ([`LayerStack::freeze`]). Because it
//! is derived from the live mesh, undoing or redoing a recorded stroke leaves
//! the layer correct with no bookkeeping.

use crate::raw::RawMesh;

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scaled(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

/// One sculpt layer: a per-point displacement at its anchor level, a strength
/// and a mute.
#[derive(Debug, Clone, PartialEq)]
pub struct SculptLayer {
    /// The layer's name, as the panel shows it.
    pub name: String,
    /// One displacement per point, object space, millimetres, in the anchor
    /// level's point order.
    deltas: Vec<[f32; 3]>,
    /// How much of the displacement shows, 0 to 1 (0 removes it exactly).
    pub strength: f32,
    /// Hidden while muted, its strength untouched.
    pub muted: bool,
    /// The detail level the layer is anchored to (0 on a surface object).
    level: usize,
}

impl SculptLayer {
    fn new(name: impl Into<String>, points: usize, level: usize) -> Self {
        Self {
            name: name.into(),
            deltas: vec![[0.0; 3]; points],
            strength: 1.0,
            muted: false,
            level,
        }
    }

    /// A layer rebuilt from saved parts (`werks-io`, M08 stage 4).
    pub fn from_parts(
        name: impl Into<String>,
        deltas: Vec<[f32; 3]>,
        strength: f32,
        muted: bool,
        level: usize,
    ) -> Self {
        Self {
            name: name.into(),
            deltas,
            strength,
            muted,
            level,
        }
    }

    /// Point `p`'s displacement, or zero past the layer's points.
    pub fn delta(&self, p: usize) -> [f32; 3] {
        self.deltas.get(p).copied().unwrap_or([0.0; 3])
    }

    /// The detail level the layer is anchored to.
    pub fn level(&self) -> usize {
        self.level
    }

    /// How many points the layer's displacement covers (its anchor level's
    /// point count).
    pub fn points(&self) -> usize {
        self.deltas.len()
    }

    /// How much of the layer shows: its strength, or 0 while muted.
    fn factor(&self) -> f32 {
        if self.muted { 0.0 } else { self.strength }
    }
}

/// An object's sculpt layers, which is recording, and the base to derive the
/// recording layer's displacement against.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerStack {
    /// The layers, first applied first.
    layers: Vec<SculptLayer>,
    /// The layer taking strokes, if any.
    recording: Option<usize>,
    /// The mesh points when recording began, with the recording layer's
    /// earlier displacement removed; the recording layer's displacement is
    /// the mesh now minus these. `None` when nothing is recording.
    rec_base: Option<Vec<[f32; 3]>>,
    /// The layer the panel acts on.
    active: usize,
}

impl Default for LayerStack {
    fn default() -> Self {
        Self::new()
    }
}

impl LayerStack {
    /// A new stack with no layers.
    pub fn new() -> Self {
        Self {
            layers: Vec::new(),
            recording: None,
            rec_base: None,
            active: 0,
        }
    }

    /// A stack rebuilt from saved layers (`werks-io`, M08 stage 4): nothing
    /// recording, the active layer kept within range.
    pub fn from_parts(layers: Vec<SculptLayer>, active: usize) -> Self {
        let active = active.min(layers.len().saturating_sub(1));
        Self {
            layers,
            recording: None,
            rec_base: None,
            active,
        }
    }

    /// Whether the stack holds no layers.
    pub fn is_empty(&self) -> bool {
        self.layers.is_empty()
    }

    /// The number of layers.
    pub fn len(&self) -> usize {
        self.layers.len()
    }

    /// The layers, first applied first.
    pub fn layers(&self) -> &[SculptLayer] {
        &self.layers
    }

    /// Each layer's shown displacement tagged by its anchor level: `(level,
    /// delta · factor per point)`, for composing the layers onto the detail
    /// base ([`crate::detail::DetailStack::reconstruct_with`]). A muted or
    /// zero-strength layer still appears, as a zero field that adds nothing.
    pub fn injections(&self) -> Vec<(usize, Vec<[f32; 3]>)> {
        self.layers
            .iter()
            .map(|l| {
                let f = l.factor();
                (l.level, l.deltas.iter().map(|d| scaled(*d, f)).collect())
            })
            .collect()
    }

    /// The layer the panel acts on, kept within the layers there are.
    pub fn active(&self) -> usize {
        self.active.min(self.layers.len().saturating_sub(1))
    }

    /// The layer taking strokes, if any.
    pub fn recording(&self) -> Option<usize> {
        self.recording.filter(|&i| i < self.layers.len())
    }

    /// Layer `i`'s contribution removed from `pos`.
    fn without(&self, i: usize, pos: &[[f32; 3]]) -> Vec<[f32; 3]> {
        let f = self.layers[i].factor();
        pos.iter()
            .enumerate()
            .map(|(p, &q)| sub(q, scaled(self.layers[i].delta(p), f)))
            .collect()
    }

    /// Settles the recording layer's displacement from `mesh` (its points now
    /// minus [`Self::rec_base`]) and stops recording. A no-op if nothing is
    /// recording or the point count has changed (dynamic topology).
    pub fn freeze(&mut self, mesh: &RawMesh) {
        if let (Some(i), Some(base)) = (self.recording, self.rec_base.take())
            && i < self.layers.len()
            && base.len() == mesh.vertex_count()
        {
            for (p, &b) in base.iter().enumerate() {
                self.layers[i].deltas[p] = sub(mesh.positions()[p], b);
            }
        }
        self.recording = None;
    }

    /// Adds an empty layer anchored at `level`, recording from `mesh`, freezing
    /// any current recording first; makes it active. Returns its index.
    pub fn add_layer(&mut self, name: impl Into<String>, mesh: &RawMesh, level: usize) -> usize {
        self.freeze(mesh);
        self.layers
            .push(SculptLayer::new(name, mesh.vertex_count(), level));
        let at = self.layers.len() - 1;
        self.active = at;
        self.recording = Some(at);
        self.rec_base = Some(mesh.positions().to_vec());
        at
    }

    /// Makes layer `i` the one the panel acts on.
    pub fn set_active(&mut self, i: usize) {
        if i < self.layers.len() {
            self.active = i;
        }
    }

    /// Records into layer `i` from `mesh` (or stops, with `None`), freezing
    /// any current recording first.
    pub fn set_recording(&mut self, i: Option<usize>, mesh: &RawMesh) {
        self.freeze(mesh);
        if let Some(i) = i.filter(|&i| i < self.layers.len()) {
            self.rec_base = Some(self.without(i, mesh.positions()));
            self.recording = Some(i);
        }
    }

    /// Turns recording on the active layer on or off, against `mesh`.
    pub fn toggle_record(&mut self, mesh: &RawMesh) {
        if self.recording.is_some() {
            self.set_recording(None, mesh);
        } else if !self.layers.is_empty() {
            self.set_recording(Some(self.active()), mesh);
        }
    }

    /// Moves `mesh` by layer `i`'s displacement times `change` (new factor
    /// minus old), so a strength or mute change shows at once.
    fn apply_change(&self, i: usize, mesh: &mut RawMesh, change: f32) {
        if change == 0.0 {
            return;
        }
        let deltas = &self.layers[i].deltas;
        let n = mesh.vertex_count();
        for (p, &d) in deltas.iter().enumerate().take(n) {
            let moved = add(mesh.positions()[p], scaled(d, change));
            mesh.set_position(p, moved);
        }
    }

    /// Sets layer `i`'s strength (clamped 0–1), moving `mesh` to match; the
    /// recording layer is frozen first.
    pub fn set_strength(&mut self, i: usize, strength: f32, mesh: &mut RawMesh) {
        self.freeze(mesh);
        if i >= self.layers.len() {
            return;
        }
        let old = self.layers[i].factor();
        self.layers[i].strength = strength.clamp(0.0, 1.0);
        let change = self.layers[i].factor() - old;
        self.apply_change(i, mesh, change);
    }

    /// Mutes or unmutes layer `i`, moving `mesh` to match; the recording layer
    /// is frozen first.
    pub fn set_muted(&mut self, i: usize, muted: bool, mesh: &mut RawMesh) {
        self.freeze(mesh);
        if i >= self.layers.len() {
            return;
        }
        let old = self.layers[i].factor();
        self.layers[i].muted = muted;
        let change = self.layers[i].factor() - old;
        self.apply_change(i, mesh, change);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_meshes::quad_box;

    /// Moves point `p` of a copy of `m` by `by`.
    fn bump(m: &RawMesh, p: usize, by: [f32; 3]) -> RawMesh {
        let mut out = m.clone();
        out.set_position(p, add(m.positions()[p], by));
        out
    }

    #[test]
    fn a_new_stack_has_no_layers() {
        let s = LayerStack::new();
        assert!(s.is_empty());
        assert_eq!(s.recording(), None);
    }

    #[test]
    fn adding_a_layer_records_into_it_without_moving_the_mesh() {
        let mesh = quad_box(10.0);
        let mut s = LayerStack::new();
        assert_eq!(s.add_layer("Layer 1", &mesh, 0), 0);
        assert_eq!((s.active(), s.recording()), (0, Some(0)));
    }

    #[test]
    fn strength_zero_removes_a_layers_change_exactly() {
        // M08 acceptance. The mesh stands in for the object's mesh.
        let base = quad_box(10.0);
        let mut mesh = base.clone();
        let mut s = LayerStack::new();
        s.add_layer("bump", &mesh, 0);
        // A stroke: the sculpt session moves the mesh.
        mesh = bump(&mesh, 0, [1.0, 2.0, 3.0]);
        let sculpted = mesh.positions()[0];
        // Stop recording: the layer now holds the move.
        s.set_recording(None, &mesh);
        assert_eq!(s.layers()[0].delta(0), [1.0, 2.0, 3.0]);
        // Strength 0 takes the mesh back to the base exactly.
        s.set_strength(0, 0.0, &mut mesh);
        assert_eq!(mesh.positions(), base.positions());
        // Strength 1 restores it.
        s.set_strength(0, 1.0, &mut mesh);
        assert_eq!(mesh.positions()[0], sculpted);
    }

    #[test]
    fn a_layer_carries_its_anchor_level_into_its_injection() {
        // M08 detail-tier: a layer records the detail level it is anchored to,
        // and injections() reports that level with the strength-scaled deltas.
        let base = quad_box(10.0);
        let mut mesh = base.clone();
        let mut s = LayerStack::new();
        s.add_layer("deep", &mesh, 2); // anchored at detail level 2
        assert_eq!(s.layers()[0].level(), 2);
        mesh = bump(&mesh, 0, [4.0, 0.0, 0.0]);
        s.set_recording(None, &mesh); // freeze the delta
        s.set_strength(0, 0.5, &mut mesh);
        let inj = s.injections();
        assert_eq!(inj.len(), 1);
        assert_eq!(inj[0].0, 2); // the anchor level
        assert!((inj[0].1[0][0] - 2.0).abs() < 1e-5); // 4.0 scaled by 0.5
        // A muted layer injects zero.
        s.set_muted(0, true, &mut mesh);
        assert_eq!(s.injections()[0].1[0], [0.0, 0.0, 0.0]);
    }

    #[test]
    fn mute_hides_the_layer_and_unmute_restores_it() {
        let base = quad_box(10.0);
        let mut mesh = base.clone();
        let mut s = LayerStack::new();
        s.add_layer("m", &mesh, 0);
        mesh = bump(&mesh, 1, [0.0, 0.0, 4.0]);
        let sculpted = mesh.positions()[1];
        s.set_recording(None, &mesh);
        s.set_muted(0, true, &mut mesh);
        assert_eq!(mesh.positions(), base.positions());
        s.set_muted(0, false, &mut mesh);
        assert_eq!(mesh.positions()[1], sculpted);
    }

    #[test]
    fn two_layers_add_and_scale_independently() {
        let base = quad_box(10.0);
        let mut mesh = base.clone();
        let mut s = LayerStack::new();
        s.add_layer("a", &mesh, 0);
        mesh = bump(&mesh, 0, [2.0, 0.0, 0.0]);
        s.set_recording(None, &mesh); // freeze a
        s.add_layer("b", &mesh, 0);
        mesh = bump(&mesh, 0, [0.0, 4.0, 0.0]);
        s.set_recording(None, &mesh); // freeze b
        let b = base.positions()[0];
        assert!(
            (mesh.positions()[0][0] - (b[0] + 2.0)).abs() < 1e-5
                && (mesh.positions()[0][1] - (b[1] + 4.0)).abs() < 1e-5
        );
        // Half of layer a; b untouched.
        s.set_strength(0, 0.5, &mut mesh);
        assert!(
            (mesh.positions()[0][0] - (b[0] + 1.0)).abs() < 1e-5
                && (mesh.positions()[0][1] - (b[1] + 4.0)).abs() < 1e-5
        );
    }

    #[test]
    fn an_undone_recorded_stroke_leaves_the_layer_empty() {
        // Recording is derived from the live mesh, so a stroke that the
        // session undid (the mesh back to the base) is not in the layer.
        let base = quad_box(10.0);
        let mut mesh = base.clone();
        let mut s = LayerStack::new();
        s.add_layer("x", &mesh, 0);
        mesh.set_position(0, [5.0, 0.0, 0.0]); // a stroke moves the mesh
        mesh = base.clone(); // the session undoes it, the mesh back to the base
        s.set_recording(None, &mesh); // freeze from the reverted mesh
        assert_eq!(s.layers()[0].delta(0), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn toggle_record_flips_the_active_layer() {
        let mesh = quad_box(10.0);
        let mut s = LayerStack::new();
        s.add_layer("1", &mesh, 0);
        assert_eq!(s.recording(), Some(0));
        s.toggle_record(&mesh);
        assert_eq!(s.recording(), None);
        s.toggle_record(&mesh);
        assert_eq!(s.recording(), Some(0));
    }
}
