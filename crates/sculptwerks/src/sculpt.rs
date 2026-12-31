//! SculptWerks — sculpting on the canvas | v0.0.68 | Wednesday 23 December 2026
//!
//! The Sculpt tab's brushes at work (production notes §3 M03, §4.1–§4.3):
//!
//! * **The session.** Choosing a brush makes the active object's sculpt
//!   mesh (`werks_surface`) on a worker thread; the status line says so
//!   until it is ready. The session lasts while that object stays active
//!   and unchanged from outside; opening a file, making another object
//!   active, Combine or an undone Combine ends it, and its strokes can no
//!   longer be undone one by one.
//! * **Strokes.** The pen's samples (every one the device sent, its
//!   pressure calibrated and curved, `pen.rs`) or, without a pen, the
//!   mouse's moves at full pressure, go to the brush engine
//!   (`werks_brush::engine`). A stroke starts where the left button or the
//!   pen tip goes down on the surface; Ctrl inverts the brush and Shift
//!   smooths, as in Blender. Each stroke is carried into the object's raw
//!   mesh as it ends, so saving, exporting and the statistics see it, and
//!   is one undo step.
//! * **Upload.** The canvas draws the sculpt mesh from buffers laid out in
//!   slots, one per spatial node with a quarter more room than it holds;
//!   after a stroke changes some nodes, only their slots and the points that
//!   moved go up again, and of the triangles only those whose shading the
//!   moved points change. With dynamic topology the buffers keep half as
//!   much again spare: a node grown past its slot moves to a new one in the
//!   spare room; only when that runs out, or nodes are halved, are the
//!   slots laid out again.
//! * **Dynamic topology** (0.0.8) works on triangles only: an object of
//!   quads or larger faces is made triangles first, after a question, as
//!   one undo step (`shell.rs`).
//! * **Masking** (0.0.9): the Mask brush paints the sculpt mask, drawn
//!   darker; Mask Expand grows it from where the button goes down over the
//!   surface as far as the pointer, kept when the button is let go (Esc puts
//!   it back, Ctrl at the start clears instead); the masks from cavity,
//!   curvature and angle and Clear and Invert are applied from Operation
//!   Inputs ([`Sculpting::mask_op`]). Each is one undo step.
//! * **Symmetry** (0.0.9) reaches every brush through the engine.
//! * **Curve strokes** (0.0.12): with the Curve stroke mode, clicks on the
//!   surface place the curve's points (Backspace takes back the last, Esc
//!   clears them); Enter lays the stroke along a Catmull-Rom curve through
//!   them. The other stroke modes are the engine's.
//! * **Tips**: each brush's alpha or vector map, read once from the library
//!   (`werks_brush::library`) and kept.
//! * **Radius and strength keys.** F sets the radius and Shift + F the
//!   strength, by moving the pointer; a click keeps it, Esc or the right
//!   button puts it back (Blender's keys).
//! * **Volume brushes** (0.0.16, `volume.rs`): a volume brush on a volume
//!   object works in a volume session in place of the sculpt mesh, its
//!   strokes taken the same way (the pen, or the mouse at full pressure;
//!   Ctrl inverts; the Space stroke mode). Each kept stroke goes to the
//!   shell as its bricks before and after, an undo step of its own.
//! * **Scene Project and Shrinkwrap Mode** (0.0.44, M11): Scene Project's
//!   targets are every other shown object, or those checked by name;
//!   Shrinkwrap Mode's is one shown object picked by name. Each is the
//!   objects' own meshes merged with their BVH (`werks_brush::project`),
//!   made as a stroke starts and kept while those meshes do not change.
//!   The names are the session's, put down on New and Open.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use egui::{Color32, Pos2, Rect, Stroke as Line, Ui};
use rayon::prelude::*;
use werks_brush::engine::{Stroke, StrokeSetup, View};
use werks_brush::mask::{Expand, MaskFromSettings};
use werks_brush::project::Targets;
use werks_brush::settings::{
    BrushKind, BrushSettings, DetailMode, DetailSettings, FALLOFFS, RadiusUnit, WrapSettings,
    falloff_preset,
};
use werks_brush::symmetry::SymmetrySettings;
use werks_geom::{DVec2, DVec3};
use werks_input::Sample;
use werks_input::stabilizer::StabilizerSettings;
use werks_mesh::raw::RawMesh;
use werks_mesh::scene::Scene;
use werks_render::camera::{Camera, Projection};
use werks_render::mesh::{EDGE_BITS_PER_WORD, SculptArrays, pack_normal};
use werks_render::renderer::CanvasRenderer;
use werks_surface::mesh::{DEAD, SculptMesh};
use werks_surface::undo::Strokes;

use crate::keymap::{Action, Keymap};
use crate::volume::VolumeSession;

/// How long after a pen sample the pen, not the mouse, drives strokes.
const PEN_HOLDS_POINTER: Duration = Duration::from_millis(250);
/// Pixels of pointer travel for the whole strength range (Shift + F).
const STRENGTH_PIXELS: f32 = 200.0;
/// Points this close in number go up in one write.
const RUN_GAP: usize = 256;
/// The brush cursor's colour.
const CURSOR: Color32 = Color32::from_rgb(40, 40, 40);

/// The canvas as the brush engine sees it.
pub struct CanvasView {
    camera: Camera,
    rect: Rect,
    ppp: f32,
    /// How far back a parallel view's ray starts, mm.
    reach: f64,
}

impl CanvasView {
    /// The view through `camera` of canvas area `rect` (points), `ppp`
    /// pixels per point; `reach` is how far a parallel view's ray starts
    /// back.
    pub fn new(camera: Camera, rect: Rect, ppp: f32, reach: f64) -> Self {
        Self {
            camera,
            rect,
            ppp,
            reach,
        }
    }

    fn aspect(&self) -> f64 {
        f64::from(self.rect.width()) / f64::from(self.rect.height().max(1.0))
    }
}

impl View for CanvasView {
    fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
        let ppp = f64::from(self.ppp);
        let r = self.rect;
        let ndc = DVec2::new(
            (x / ppp - f64::from(r.min.x)) / f64::from(r.width()) * 2.0 - 1.0,
            1.0 - (y / ppp - f64::from(r.min.y)) / f64::from(r.height()) * 2.0,
        );
        let (mut o, d) = self.camera.ray(ndc, self.aspect());
        if self.camera.projection == Projection::Parallel {
            o -= d * self.reach;
        }
        (o, d)
    }

    fn mm_per_pixel(&self, at: DVec3) -> f64 {
        let height = f64::from(self.rect.height() * self.ppp).max(1.0);
        match self.camera.projection {
            Projection::Perspective => {
                let depth = (at - self.camera.eye())
                    .dot(self.camera.forward())
                    .max(1e-6);
                2.0 * depth * (self.camera.fov_y * 0.5).tan() / height
            }
            Projection::Parallel => self.camera.world_per_pixel(height),
        }
    }

    fn forward(&self) -> DVec3 {
        self.camera.forward()
    }
}

/// Where each node's triangles sit in the GPU buffers.
struct Slots {
    base: Vec<usize>,
    room: Vec<usize>,
    /// Slots laid out so far; the rest up to `total` is spare.
    used: usize,
    total: usize,
    point_room: usize,
    angle: f32,
}

impl Slots {
    fn of(mesh: &SculptMesh, angle: f32) -> Self {
        let mut base = Vec::with_capacity(mesh.nodes().len());
        let mut room = Vec::with_capacity(mesh.nodes().len());
        let mut used = 0;
        for n in mesh.nodes() {
            let r = (n.tris.len() * 5 / 4 + 50).next_multiple_of(EDGE_BITS_PER_WORD);
            base.push(used);
            room.push(r);
            used += r;
        }
        let grows = mesh.is_triangulated();
        let points = mesh.point_count();
        Self {
            base,
            room,
            used,
            total: if grows {
                (used + used / 2).next_multiple_of(EDGE_BITS_PER_WORD)
            } else {
                used
            },
            point_room: if grows {
                points * 3 / 2 + 65_536
            } else {
                points * 5 / 4 + 4096
            },
            angle,
        }
    }

    /// Whether `mesh` still fits, nodes grown past their slots aside.
    fn fits(&self, mesh: &SculptMesh, angle: f32) -> bool {
        self.angle == angle
            && self.base.len() == mesh.nodes().len()
            && mesh.point_count() <= self.point_room
    }

    /// Moves node `n`, now holding `len` triangles, to a new slot in the
    /// spare room; returns its old slot, or `None` with no room left.
    fn relocate(&mut self, n: usize, len: usize) -> Option<(usize, usize)> {
        let room = (len * 3 / 2 + 50).next_multiple_of(EDGE_BITS_PER_WORD);
        if self.used + room > self.total {
            return None;
        }
        let old = (self.base[n], self.room[n]);
        self.base[n] = self.used;
        self.room[n] = room;
        self.used += room;
        Some(old)
    }
}

/// A node's slot: corners, normals and edge bits, `room` triangles.
fn node_arrays(
    mesh: &SculptMesh,
    node: usize,
    room: usize,
    cos: f64,
) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let mut tris = vec![0u32; room * 3];
    let mut normals = vec![0u32; room * 3];
    let mut edges = vec![0u32; room / EDGE_BITS_PER_WORD];
    for (i, &t) in mesh.nodes()[node].tris.iter().enumerate() {
        let c = mesh.triangle(t);
        if c[0] == DEAD {
            continue;
        }
        tris[i * 3..i * 3 + 3].copy_from_slice(&c);
        let own = mesh.area_vector(t).normalize_or_zero();
        for k in 0..3 {
            normals[i * 3 + k] = pack_normal(mesh.corner_normal(t, k, own, cos));
        }
        edges[i / EDGE_BITS_PER_WORD] |=
            u32::from(mesh.real_edges(t)) << (3 * (i % EDGE_BITS_PER_WORD));
    }
    (tris, normals, edges)
}

/// The cosine for a smooth angle in degrees; below −1 at 180 or more.
fn smooth_cos(angle: f32) -> f64 {
    if angle >= 180.0 {
        -2.0
    } else {
        f64::from(angle.max(0.0)).to_radians().cos() - 1e-9
    }
}

/// One object being sculpted.
pub struct Session {
    /// Numbers sessions, so undo steps of an ended one are known.
    pub id: u64,
    /// The object, by its place in the scene.
    pub object: usize,
    mesh: SculptMesh,
    strokes: Strokes,
    stroke: Option<Stroke>,
    /// The stroke is the pen's (else the mouse's).
    pen_stroke: bool,
    slots: Option<Slots>,
    /// The normals as uploaded, three per slot, so a few can be redone and
    /// a run of them written again.
    normals: Vec<u32>,
    /// The raw mesh's points and faces when last carried to, to see changes
    /// made from outside.
    raw_counts: (usize, usize),
}

impl Session {
    fn new(id: u64, object: usize, mesh: SculptMesh, raw: &RawMesh) -> Self {
        Self {
            id,
            object,
            mesh,
            strokes: Strokes::default(),
            stroke: None,
            pen_stroke: false,
            slots: None,
            normals: Vec::new(),
            raw_counts: (raw.vertex_count(), raw.face_count()),
        }
    }

    /// Whether `scene` still has this session's object active, unchanged
    /// from outside.
    fn matches(&self, scene: &Scene) -> bool {
        scene.active == Some(self.object)
            && scene
                .objects
                .get(self.object)
                .is_some_and(|o| (o.mesh.vertex_count(), o.mesh.face_count()) == self.raw_counts)
    }

    /// Sends the mesh to `renderer`: whole when it no longer fits its
    /// slots, else only what changed.
    fn upload(
        &mut self,
        renderer: &mut CanvasRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        angle: f32,
    ) {
        let cos = smooth_cos(angle);
        let mut fits = self
            .slots
            .as_ref()
            .is_some_and(|s| s.fits(&self.mesh, angle));
        // Nodes grown past their slots move to spare room.
        let mut emptied = Vec::new();
        if fits && let Some(slots) = &mut self.slots {
            for (n, node) in self.mesh.nodes().iter().enumerate() {
                if node.tris.len() > slots.room[n] {
                    match slots.relocate(n, node.tris.len()) {
                        Some(old) => emptied.push(old),
                        None => {
                            fits = false;
                            break;
                        }
                    }
                }
            }
        }
        if !fits {
            let started = Instant::now();
            let slots = Slots::of(&self.mesh, angle);
            let mesh = &self.mesh;
            let parts: Vec<_> = (0..mesh.nodes().len())
                .into_par_iter()
                .map(|n| node_arrays(mesh, n, slots.room[n], cos))
                .collect();
            let mut tris = Vec::with_capacity(slots.total * 3);
            let mut normals = Vec::with_capacity(slots.total * 3);
            let mut edges = Vec::with_capacity(slots.total / EDGE_BITS_PER_WORD);
            for (t, n, e) in parts {
                tris.extend(t);
                normals.extend(n);
                edges.extend(e);
            }
            tris.resize(slots.total * 3, 0);
            normals.resize(slots.total * 3, 0);
            edges.resize(slots.total / EDGE_BITS_PER_WORD, 0);
            renderer.set_sculpt(
                device,
                &SculptArrays {
                    points: mesh.positions(),
                    point_room: slots.point_room,
                    triangles: &tris,
                    normals: &normals,
                    edges: &edges,
                    mask: mesh.masks(),
                },
            );
            self.mesh.take_changed();
            self.mesh.take_dirty_points();
            self.mesh.take_dirty_mask();
            self.normals = normals;
            log::info!(
                "sculpt: uploaded {} triangles in {} nodes in {} ms",
                self.mesh.live_triangle_count(),
                self.mesh.nodes().len(),
                started.elapsed().as_millis()
            );
            self.slots = Some(slots);
            return;
        }
        let Some(slots) = &self.slots else { return };
        for (first, last) in runs(&self.mesh.take_dirty_mask()) {
            renderer.write_sculpt_mask(queue, first, &self.mesh.masks()[first..=last]);
        }
        // Slots left behind: emptied.
        for (base, room) in emptied {
            let zeros = vec![0u32; room * 3];
            let edges = vec![0u32; room / EDGE_BITS_PER_WORD];
            renderer.write_sculpt_triangles(queue, base, Some((&zeros, &edges)), &zeros);
            self.normals[base * 3..(base + room) * 3].fill(0);
        }
        // Nodes whose triangles changed: their whole slots again.
        let changed = self.mesh.take_changed();
        let mesh = &self.mesh;
        let parts: Vec<_> = changed
            .par_iter()
            .map(|&(n, topology)| {
                let n = n as usize;
                (n, topology, node_arrays(mesh, n, slots.room[n], cos))
            })
            .collect();
        let mut whole = vec![false; slots.base.len()];
        for (n, topology, (tris, normals, edges)) in &parts {
            let corners = topology.then_some((tris.as_slice(), edges.as_slice()));
            renderer.write_sculpt_triangles(queue, slots.base[*n], corners, normals);
            let at = slots.base[*n] * 3;
            self.normals[at..at + normals.len()].copy_from_slice(normals);
            whole[*n] = true;
        }
        // Points moved: their places, then the normals they change.
        let dirty = self.mesh.take_dirty_points();
        for (first, last) in runs(&dirty) {
            renderer.write_sculpt_points(queue, first, &self.mesh.positions()[first..=last]);
        }
        let tris = self.mesh.shading_triangles(&dirty);
        for (n, first, last) in shade(&self.mesh, slots, &whole, &tris, cos, &mut self.normals) {
            let range = &self.normals[(slots.base[n] + first) * 3..(slots.base[n] + last + 1) * 3];
            renderer.write_sculpt_triangles(queue, slots.base[n] + first, None, range);
        }
    }
}

/// Works the normals of triangles `tris` out again into `normals` (three
/// per slot), leaving out nodes marked in `whole`; returns, per node, the
/// first and last slot redone.
fn shade(
    mesh: &SculptMesh,
    slots: &Slots,
    whole: &[bool],
    tris: &[u32],
    cos: f64,
    normals: &mut [u32],
) -> Vec<(usize, usize, usize)> {
    let redone: Vec<(usize, usize, [u32; 3])> = tris
        .par_iter()
        .filter_map(|&t| {
            let n = mesh.node_of(t) as usize;
            if whole[n] || !mesh.is_live(t) {
                return None;
            }
            let own = mesh.area_vector(t).normalize_or_zero();
            let c = [0, 1, 2].map(|k| pack_normal(mesh.corner_normal(t, k, own, cos)));
            Some((n, mesh.slot_of(t) as usize, c))
        })
        .collect();
    let mut ranges: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for (n, slot, c) in redone {
        let at = (slots.base[n] + slot) * 3;
        normals[at..at + 3].copy_from_slice(&c);
        let r = ranges.entry(n).or_insert((slot, slot));
        r.0 = r.0.min(slot);
        r.1 = r.1.max(slot);
    }
    ranges.into_iter().map(|(n, (a, b))| (n, a, b)).collect()
}

/// Points that moved, sorted, as runs to write: first and last of each,
/// joining points up to [`RUN_GAP`] apart, as one write costs more than a
/// few points' bytes.
fn runs(dirty: &[u32]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &v in dirty {
        let v = v as usize;
        match out.last_mut() {
            Some((_, last)) if v <= *last + RUN_GAP => *last = v,
            _ => out.push((v, v)),
        }
    }
    out
}

/// A mask operation applied from Operation Inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MaskOp {
    /// Mask From Cavity.
    Cavity(MaskFromSettings),
    /// Mask From Curvature.
    Curvature(MaskFromSettings),
    /// Mask From Angle (toward the viewer).
    Angle(MaskFromSettings),
    /// Clear the mask.
    Clear,
    /// Invert the mask.
    Invert,
}

/// Points along a Catmull-Rom curve through `points` (window pixels),
/// about `step` pixels apart; the ends repeated so it passes through them.
fn curve_samples(points: &[[f64; 2]], step: f64) -> Vec<[f64; 2]> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    let mut out = vec![points[0]];
    for i in 0..points.len() as isize - 1 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let len = (p2[0] - p1[0]).hypot(p2[1] - p1[1]);
        let n = (len / step).ceil().max(1.0) as usize;
        for k in 1..=n {
            let t = k as f64 / n as f64;
            let (t2, t3) = (t * t, t * t * t);
            let c = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * (2.0 * b
                    + (c - a) * t
                    + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (3.0 * b - a - 3.0 * c + d) * t3)
            };
            out.push([c(p0[0], p1[0], p2[0], p3[0]), c(p0[1], p1[1], p2[1], p3[1])]);
        }
    }
    out
}

/// What F or Shift + F is setting.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Adjust {
    Radius { centre: Pos2, before: f32 },
    Strength { centre: Pos2, before: f32 },
}

/// The brushes' settings and the pen's, as the canvas uses them.
#[derive(Debug, Clone, Default)]
pub struct Setup {
    /// Each brush's settings.
    pub brushes: BTreeMap<BrushKind, BrushSettings>,
    /// The stabilizer.
    pub stabilizer: StabilizerSettings,
    /// The pressure the mouse gives (the pen's curve at full pressure).
    pub mouse_pressure: f32,
    /// Dynamic topology.
    pub detail: DetailSettings,
    /// Symmetry.
    pub symmetry: SymmetrySettings,
    /// The tips read so far, by name.
    pub tips: BTreeMap<String, std::sync::Arc<werks_brush::alpha::Tip>>,
    /// Shrinkwrap Mode.
    pub wrap: WrapSettings,
    /// Shrinkwrap Mode's target, by object name; empty for none.
    pub wrap_target: String,
    /// Scene Project's targets by name; `None` for every shown object.
    pub project_targets: Option<Vec<String>>,
}

impl Setup {
    fn brush(&self, kind: BrushKind) -> BrushSettings {
        self.brushes
            .get(&kind)
            .cloned()
            .unwrap_or_else(|| BrushSettings::for_kind(kind))
    }
}

/// A volume session's grid and surface on their way from a worker: the
/// object, its points and faces, the result.
type VolumePreparing = (
    usize,
    (usize, usize),
    Receiver<(werks_volume::grid::Grid, werks_volume::extract::Surface)>,
);

/// The canvas's sculpting.
#[derive(Default)]
pub struct Sculpting {
    /// The brush chosen, if any.
    pub brush: Option<BrushKind>,
    /// Mask Expand chosen (no brush then).
    pub expand: bool,
    /// Keep a session ready though no tool is chosen (a mask operation is
    /// open in Operation Inputs).
    pub ready: bool,
    /// Mask Expand under way.
    expanding: Option<Expand>,
    /// The brushes' and pen's settings.
    pub setup: Setup,
    session: Option<Session>,
    /// The sculpt mesh being made: the object, its raw counts, the result.
    preparing: Option<(usize, (usize, usize), Receiver<SculptMesh>)>,
    next_id: u64,
    /// Pen samples not yet taken, window physical pixels, pressure curved.
    pen: Vec<Sample>,
    last_pen: Option<Instant>,
    adjust: Option<Adjust>,
    /// A brush setting changed on the canvas (F, Shift + F).
    changed_brush: Option<(BrushKind, BrushSettings)>,
    /// Strokes kept since the shell last asked, by session.
    new_steps: Vec<u64>,
    /// The pointer over the canvas, points.
    hover: Option<Pos2>,
    /// The Curve stroke's points so far, window pixels.
    curve: Vec<[f64; 2]>,
    /// The volume session, when a volume brush works on a volume object.
    volume: Option<VolumeSession>,
    /// A volume session's grid and surface being made.
    volume_preparing: Option<VolumePreparing>,
    /// A grid and surface handed over by Surface To Volume: the object, its
    /// points and faces, and them.
    handed: Option<(
        usize,
        (usize, usize),
        werks_volume::grid::Grid,
        werks_volume::extract::Surface,
    )>,
    /// Volume strokes kept since the shell last asked: the object and the
    /// bricks before and after.
    new_volume_steps: Vec<(usize, werks_volume::grid::BrickEdit)>,
    /// Targets made, newest last, by a fingerprint of their meshes.
    targets: Vec<(u64, std::sync::Arc<Targets>)>,
}

/// The targets kept at once.
const TARGETS_KEPT: usize = 4;

/// Scene Project's targets in `scene` for `setup`: every shown object but
/// the active one, or those checked of them.
pub fn project_places(scene: &Scene, setup: &Setup) -> Vec<usize> {
    scene
        .objects
        .iter()
        .enumerate()
        .filter(|&(i, o)| {
            Some(i) != scene.active
                && o.visible
                && setup
                    .project_targets
                    .as_ref()
                    .is_none_or(|names| names.contains(&o.mesh.name))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Shrinkwrap Mode's target in `scene` for `setup`: the object named, if
/// it is shown and not the active one.
pub fn wrap_place(scene: &Scene, setup: &Setup) -> Option<usize> {
    if setup.wrap_target.is_empty() {
        return None;
    }
    scene
        .objects
        .iter()
        .position(|o| o.mesh.name == setup.wrap_target)
        .filter(|&i| Some(i) != scene.active && scene.objects[i].visible)
}

/// A fingerprint of `mesh`'s points and faces.
fn fingerprint(mesh: &RawMesh, h: &mut u64) {
    let mut eat = |x: u64| {
        *h ^= x;
        *h = h.wrapping_mul(0x0000_0100_0000_01B3).rotate_left(7);
    };
    eat(mesh.vertex_count() as u64);
    eat(mesh.face_count() as u64);
    for p in mesh.positions() {
        eat(u64::from(p[0].to_bits()) | (u64::from(p[1].to_bits()) << 32));
        eat(u64::from(p[2].to_bits()));
    }
    for f in 0..mesh.face_count() {
        if mesh.is_live(f) {
            for &v in mesh.face(f) {
                eat(u64::from(v));
            }
        }
        eat(u64::MAX);
    }
}

impl Sculpting {
    /// Takes pen samples (window physical pixels, pressure calibrated and
    /// curved).
    pub fn take_pen(&mut self, samples: Vec<Sample>) {
        if !samples.is_empty() {
            self.last_pen = Some(Instant::now());
            self.pen.extend(samples);
        }
    }

    /// The session's id, if one is under way.
    pub fn session_id(&self) -> Option<u64> {
        self.session.as_ref().map(|s| s.id)
    }

    /// The object being sculpted.
    pub fn object(&self) -> Option<usize> {
        match &self.volume {
            Some(v) => Some(v.object),
            None => self.session.as_ref().map(|s| s.object),
        }
    }

    /// The object being sculpted and its mesh as it stands mid-stroke, for
    /// its modifier stack to follow live (0.0.39): the object's own faces
    /// with the sculpt mesh's points while no triangle was added or
    /// removed, else the sculpt mesh's live triangles.
    pub fn live_mesh(&self, scene: &Scene) -> Option<(usize, RawMesh)> {
        if let Some(v) = &self.volume {
            let mut m = v.surface_mesh().clone();
            if let Some(o) = scene.objects.get(v.object) {
                m.name = o.mesh.name.clone();
            }
            return Some((v.object, m));
        }
        let s = self.session.as_ref()?;
        let raw = &scene.objects.get(s.object)?.mesh;
        let points = werks_surface::convert::raw_points(&s.mesh);
        let same = points.len() == raw.vertex_count()
            && points.iter().all(|&p| (p as usize) < raw.vertex_count())
            && s.mesh.live_triangle_count() == raw.triangle_count();
        let mesh = if same {
            let mut m = raw.clone();
            for (v, &p) in points.iter().enumerate() {
                m.set_position(p as usize, s.mesh.position(v as u32));
            }
            m
        } else {
            let mut m = werks_surface::convert::to_raw(&s.mesh);
            m.name = raw.name.clone();
            m
        };
        Some((s.object, mesh))
    }

    /// Whether a stroke (or a Mask Expand) is under way.
    pub fn stroking(&self) -> bool {
        self.expanding.is_some()
            || self.session.as_ref().is_some_and(|s| s.stroke.is_some())
            || self.volume.as_ref().is_some_and(VolumeSession::stroking)
    }

    /// Whether the stroke under way is the pen's.
    fn pen_stroking(&self) -> bool {
        match &self.volume {
            Some(v) if v.stroking() => v.pen_stroke,
            _ => self.session.as_ref().is_some_and(|s| s.pen_stroke),
        }
    }

    /// Takes a grid and surface Surface To Volume made for the object at
    /// `object`, so a volume brush need not make them again.
    pub fn offer_volume(
        &mut self,
        object: usize,
        scene: &Scene,
        grid: werks_volume::grid::Grid,
        surface: werks_volume::extract::Surface,
    ) {
        if let Some(o) = scene.objects.get(object) {
            let counts = (o.mesh.vertex_count(), o.mesh.face_count());
            self.handed = Some((object, counts, grid, surface));
        }
    }

    /// Volume strokes kept since the last call: the object and its bricks.
    pub fn take_new_volume_steps(&mut self) -> Vec<(usize, werks_volume::grid::BrickEdit)> {
        std::mem::take(&mut self.new_volume_steps)
    }

    /// Takes a volume stroke back (`undo`) or does it again on the object
    /// at `place`: `Some(true)` in the session (the canvas shows it),
    /// `Some(false)` without one (the scene must be uploaded again), `None`
    /// if it could not.
    pub fn volume_step(
        &mut self,
        scene: &mut Scene,
        place: usize,
        edit: &werks_volume::grid::BrickEdit,
        undo: bool,
    ) -> Option<bool> {
        if let Some(v) = &mut self.volume
            && v.object == place
            && v.matches(scene)
        {
            v.step(scene, edit, undo);
            return Some(true);
        }
        if self.handed.as_ref().is_some_and(|h| h.0 == place) {
            self.handed = None;
        }
        crate::volume::step_without_session(scene, place, edit, undo).then_some(false)
    }

    /// Edits the field of the volume object at `place` with `edit`, the
    /// surface following: on the session's grid while one is on it (`Some(true)`),
    /// else on a grid made from its field, the surface worked out whole
    /// (`Some(false)`). The undo step, if anything changed; `None` with no
    /// volume object there.
    pub fn volume_edit(
        &mut self,
        scene: &mut Scene,
        place: usize,
        edit: impl FnOnce(&mut werks_volume::grid::Grid) -> werks_volume::grid::BrickEdit,
    ) -> Option<(werks_volume::grid::BrickEdit, bool)> {
        if let Some(v) = &mut self.volume
            && v.object == place
            && v.matches(scene)
        {
            return Some((v.edit(scene, edit), true));
        }
        if self.handed.as_ref().is_some_and(|h| h.0 == place) {
            self.handed = None;
        }
        crate::volume::edit_without_session(scene, place, edit).map(|e| (e, false))
    }

    /// Whether the object sculpted has a mask (it is drawn).
    pub fn masking(&self) -> bool {
        self.session.is_some()
    }

    /// Applies mask operation `op` to the object sculpted, as one undo step;
    /// `toward` is toward the viewer. Returns whether there was a session.
    pub fn mask_op(&mut self, scene: &mut Scene, op: MaskOp, toward: DVec3) -> bool {
        let Some(s) = &mut self.session else {
            return false;
        };
        let mut log = werks_surface::undo::StrokeLog::start(&s.mesh);
        use werks_brush::mask;
        match op {
            MaskOp::Cavity(f) => {
                let v = mask::from_cavity(&s.mesh, &f);
                mask::put(&mut s.mesh, &v, f.combine, &mut log);
            }
            MaskOp::Curvature(f) => {
                let v = mask::from_curvature(&s.mesh, &f);
                mask::put(&mut s.mesh, &v, f.combine, &mut log);
            }
            MaskOp::Angle(f) => {
                let v = mask::from_angle(&s.mesh, toward, &f);
                mask::put(&mut s.mesh, &v, f.combine, &mut log);
            }
            MaskOp::Clear => mask::clear(&mut s.mesh, &mut log),
            MaskOp::Invert => mask::invert(&mut s.mesh, &mut log),
        }
        self.keep(scene, log);
        true
    }

    /// Carries a finished change into the raw mesh and keeps it for undo.
    fn keep(&mut self, scene: &mut Scene, log: werks_surface::undo::StrokeLog) {
        let Some(s) = &mut self.session else { return };
        let raw = &mut scene.objects[s.object].mesh;
        werks_surface::convert::carry(&mut s.mesh, &log, raw);
        s.raw_counts = (raw.vertex_count(), raw.face_count());
        if s.strokes.push(log.finish(&s.mesh)) {
            self.new_steps.push(s.id);
        }
    }

    /// Mask Expand's input: the button down on the surface starts it, the
    /// pointer sets how far, letting go keeps it, Esc puts it back.
    fn expand_input(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        view: &CanvasView,
        scene: &mut Scene,
    ) -> bool {
        let ppp = view.ppp;
        let free =
            |p: Pos2| view.rect.contains(p) && ui.ctx().layer_id_at(p) == Some(response.layer_id);
        let (pressed, released, pos, ctrl, esc) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_released(),
                i.pointer.hover_pos(),
                i.modifiers.command,
                i.key_pressed(egui::Key::Escape),
            )
        });
        let Some(session) = &mut self.session else {
            return false;
        };
        let corner = |mesh: &SculptMesh, p: Pos2| {
            let (o, d) = view.ray(f64::from(p.x * ppp), f64::from(p.y * ppp));
            let hit = mesh.ray_cast(o, d)?;
            mesh.triangle(hit.triangle).into_iter().min_by(|&a, &b| {
                mesh.at(a)
                    .distance(hit.point)
                    .total_cmp(&mesh.at(b).distance(hit.point))
            })
        };
        if self.expanding.is_none() {
            if pressed
                && let Some(p) = pos.filter(|p| free(*p))
                && let Some(v) = corner(&session.mesh, p)
            {
                self.expanding = Some(Expand::start(&session.mesh, v, ctrl));
            }
            return false;
        }
        if esc && let Some(e) = self.expanding.take() {
            e.cancel(&mut session.mesh);
            return false;
        }
        if let Some(p) = pos
            && let Some(v) = corner(&session.mesh, p)
            && let Some(e) = &mut self.expanding
        {
            e.reach(&mut session.mesh, v);
        }
        ui.ctx().request_repaint();
        if released && let Some(e) = self.expanding.take() {
            self.keep(scene, e.into_log());
            return true;
        }
        false
    }

    /// Whether dynamic topology is on but the object sculpted is not all
    /// triangles.
    pub fn needs_triangles(&self) -> bool {
        self.setup.detail.on
            && self
                .session
                .as_ref()
                .is_some_and(|s| !s.mesh.is_triangulated())
    }

    /// Whether the sculpt mesh is being made.
    pub fn preparing(&self) -> bool {
        self.preparing.is_some()
    }

    /// Whether F or Shift + F is under way.
    pub fn adjusting(&self) -> bool {
        self.adjust.is_some()
    }

    /// Strokes kept since the last call, by session.
    pub fn take_new_steps(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.new_steps)
    }

    /// A brush setting changed on the canvas since the last call.
    pub fn take_changed_brush(&mut self) -> Option<(BrushKind, BrushSettings)> {
        self.changed_brush.take()
    }

    /// Ends the session (its strokes can no longer be undone). Returns
    /// whether there was one.
    pub fn end(&mut self) -> bool {
        self.preparing = None;
        self.volume_preparing = None;
        self.adjust = None;
        self.expanding = None;
        let volume = self.volume.take().is_some();
        self.session.take().is_some() || volume
    }

    /// Checks the session against `scene` and starts making one when a
    /// brush is chosen. Returns whether a session ended (the canvas shows
    /// the raw mesh again).
    pub fn settle(&mut self, scene: &Scene, ctx: &egui::Context) -> bool {
        let mut ended = false;
        if self.session.as_ref().is_some_and(|s| !s.matches(scene)) {
            log::info!("sculpt: the object changed; session ended");
            self.session = None;
            ended = true;
        }
        if let Some((object, counts, rx)) = &self.preparing {
            let still = scene.active == Some(*object)
                && scene
                    .objects
                    .get(*object)
                    .is_some_and(|o| (o.mesh.vertex_count(), o.mesh.face_count()) == *counts);
            if !still {
                self.preparing = None;
            } else if let Ok(mesh) = rx.try_recv() {
                let (object, raw) = (*object, &scene.objects[*object].mesh);
                self.next_id += 1;
                self.session = Some(Session::new(self.next_id, object, mesh, raw));
                self.preparing = None;
            }
        }
        ended |= self.settle_volume(scene, ctx);
        let surface_tool = self.brush.is_some_and(|b| !b.is_volume()) || self.expand || self.ready;
        if surface_tool && self.volume.take().is_some() {
            self.volume_preparing = None;
            ended = true;
        }
        if surface_tool
            && self.session.is_none()
            && self.preparing.is_none()
            && let Some(object) = scene.active
        {
            let raw = scene.objects[object].mesh.clone();
            let counts = (raw.vertex_count(), raw.face_count());
            let (send, receive) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let started = Instant::now();
                let mesh = werks_surface::convert::from_raw(&raw);
                log::info!(
                    "sculpt: {} triangles in {} nodes made ready in {} ms",
                    mesh.live_triangle_count(),
                    mesh.nodes().len(),
                    started.elapsed().as_millis()
                );
                let _ = send.send(mesh);
                ctx.request_repaint();
            });
            self.preparing = Some((object, counts, receive));
        }
        ended
    }

    /// Checks the volume session against `scene` and starts making one when
    /// a volume brush is chosen on a volume object. Returns whether a
    /// session ended.
    fn settle_volume(&mut self, scene: &Scene, ctx: &egui::Context) -> bool {
        let mut ended = false;
        if self.volume.as_ref().is_some_and(|v| !v.matches(scene)) {
            log::info!("volume: the object changed; session ended");
            self.volume = None;
            ended = true;
        }
        let counts_of = |o: usize| {
            scene
                .objects
                .get(o)
                .map(|m| (m.mesh.vertex_count(), m.mesh.face_count()))
        };
        if let Some((object, counts, rx)) = &self.volume_preparing {
            if scene.active != Some(*object) || counts_of(*object) != Some(*counts) {
                self.volume_preparing = None;
            } else if let Ok((grid, surface)) = rx.try_recv() {
                let object = *object;
                self.volume = Some(VolumeSession::new(object, grid, surface, scene));
                self.volume_preparing = None;
            }
        }
        let wanted = self.brush.is_some_and(BrushKind::is_volume);
        let Some(object) = scene.active else {
            return ended;
        };
        if !wanted
            || self.volume.is_some()
            || self.volume_preparing.is_some()
            || scene.objects[object].volume.is_none()
        {
            return ended;
        }
        // A volume brush works in place of the sculpt mesh.
        if self.session.take().is_some() {
            self.preparing = None;
            ended = true;
        }
        if let Some((o, counts, grid, surface)) = self.handed.take()
            && o == object
            && counts_of(o) == Some(counts)
        {
            self.volume = Some(VolumeSession::new(o, grid, surface, scene));
            return true;
        }
        let Some(field) = scene.objects[object].volume.as_deref().cloned() else {
            return ended;
        };
        let counts = counts_of(object).unwrap_or_default();
        let (send, receive) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(crate::volume::prepare(field));
            ctx.request_repaint();
        });
        self.volume_preparing = Some((object, counts, receive));
        ended
    }

    /// The nearest point of the sculpt mesh along a ray, if sculpting.
    pub fn ray_cast(&self, origin: DVec3, dir: DVec3) -> Option<DVec3> {
        if let Some(v) = &self.volume {
            return v.ray_cast(origin, dir);
        }
        self.session
            .as_ref()?
            .mesh
            .ray_cast(origin, dir)
            .map(|h| h.point)
    }

    /// Sends the sculpt mesh to `renderer`, if sculpting. Returns whether it
    /// did (the canvas then leaves the active object's raw mesh out).
    pub fn upload(
        &mut self,
        renderer: &mut CanvasRenderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        angle: f32,
    ) -> bool {
        if let Some(v) = &mut self.volume {
            v.upload(renderer, device, queue, angle);
            return true;
        }
        match &mut self.session {
            Some(s) => {
                s.upload(renderer, device, queue, angle);
                true
            }
            None => false,
        }
    }

    /// Marks the sculpt mesh for a whole upload (the renderer showed the
    /// raw mesh meanwhile).
    pub fn reupload(&mut self) {
        if let Some(s) = &mut self.session {
            s.slots = None;
        }
        if let Some(v) = &mut self.volume {
            v.reupload();
        }
    }

    /// Takes back the session's last stroke. Returns whether there was one.
    pub fn undo(&mut self, scene: &mut Scene) -> bool {
        let Some(s) = &mut self.session else {
            return false;
        };
        let raw = &mut scene.objects[s.object].mesh;
        let done = s.strokes.undo(&mut s.mesh, raw);
        s.raw_counts = (raw.vertex_count(), raw.face_count());
        done
    }

    /// Does the session's last stroke taken back again.
    pub fn redo(&mut self, scene: &mut Scene) -> bool {
        let Some(s) = &mut self.session else {
            return false;
        };
        let raw = &mut scene.objects[s.object].mesh;
        let done = s.strokes.redo(&mut s.mesh, raw);
        s.raw_counts = (raw.vertex_count(), raw.face_count());
        done
    }

    /// The canvas's input while a brush is chosen: F and Shift + F, and
    /// strokes from the pen or the mouse. `response` is the canvas's.
    /// Returns whether a stroke ended (the scene changed).
    pub fn input(
        &mut self,
        ui: &Ui,
        response: &egui::Response,
        view: &CanvasView,
        scene: &mut Scene,
        keymap: &Keymap,
    ) -> bool {
        if self.expand {
            self.pen.clear();
            return self.expand_input(ui, response, view, scene);
        }
        let Some(kind) = self.brush else {
            return false;
        };
        let ppp = view.ppp;
        let pen_recent = self
            .last_pen
            .is_some_and(|t| t.elapsed() < PEN_HOLDS_POINTER);
        let free =
            |p: Pos2| view.rect.contains(p) && ui.ctx().layer_id_at(p) == Some(response.layer_id);
        if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
            self.hover = view.rect.contains(p).then_some(p);
        }
        if self.adjust_keys(ui, kind, view, keymap) {
            self.pen.clear();
            return false;
        }
        if !kind.is_volume()
            && self.setup.brush(kind).stroke == werks_brush::settings::StrokeMode::Curve
        {
            self.pen.clear();
            return self.curve_input(ui, view, kind, scene, &free);
        }
        let modifiers = ui.input(|i| i.modifiers);
        let mut ended = false;
        // The pen.
        for s in std::mem::take(&mut self.pen) {
            let at = Pos2::new((s.x / f64::from(ppp)) as f32, (s.y / f64::from(ppp)) as f32);
            self.hover = view.rect.contains(at).then_some(at);
            let stroking = self.stroking();
            if s.touching() {
                if stroking {
                    self.push(view, s);
                } else if free(at) {
                    self.begin(view, kind, modifiers, s, true, scene);
                }
            } else if stroking {
                ended |= self.end_stroke(scene);
            }
        }
        // The mouse, when the pen is not in use.
        if !pen_recent {
            let pressure = self.setup.mouse_pressure;
            let events = ui.input(|i| i.events.clone());
            for e in events {
                match e {
                    egui::Event::PointerMoved(p) if self.stroking() => {
                        let mut s =
                            Sample::mouse(0, f64::from(p.x * ppp), f64::from(p.y * ppp), true);
                        s.pressure = pressure;
                        self.push(view, s);
                    }
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers,
                    } if !self.stroking() && free(pos) => {
                        let mut s =
                            Sample::mouse(0, f64::from(pos.x * ppp), f64::from(pos.y * ppp), true);
                        s.pressure = pressure;
                        self.begin(view, kind, modifiers, s, false, scene);
                    }
                    egui::Event::PointerButton {
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } if self.stroking() && !self.pen_stroking() => {
                        ended |= self.end_stroke(scene);
                    }
                    _ => {}
                }
            }
        }
        if self.stroking() {
            ui.ctx().request_repaint();
        }
        ended
    }

    /// The Curve stroke mode: clicks place points, Enter lays the stroke.
    fn curve_input(
        &mut self,
        ui: &Ui,
        view: &CanvasView,
        kind: BrushKind,
        scene: &mut Scene,
        free: &dyn Fn(Pos2) -> bool,
    ) -> bool {
        let ppp = f64::from(view.ppp);
        let (click, enter, esc, back, modifiers) = ui.input(|i| {
            (
                i.pointer
                    .primary_pressed()
                    .then(|| i.pointer.interact_pos())
                    .flatten(),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Backspace),
                i.modifiers,
            )
        });
        if let Some(p) = click.filter(|p| free(*p)) {
            self.curve
                .push([f64::from(p.x) * ppp, f64::from(p.y) * ppp]);
        }
        if esc {
            self.curve.clear();
        }
        if back {
            self.curve.pop();
        }
        if !enter || self.curve.len() < 2 {
            return false;
        }
        let path = curve_samples(&std::mem::take(&mut self.curve), 2.0);
        let pressure = self.setup.mouse_pressure;
        let sample = |q: [f64; 2]| {
            let mut s = Sample::mouse(0, q[0], q[1], true);
            s.pressure = pressure;
            s
        };
        let first = sample(path[0]);
        self.begin(view, kind, modifiers, first, false, scene);
        for &q in &path[1..] {
            let s = sample(q);
            self.push(view, s);
        }
        self.end_stroke(scene)
    }

    /// The targets of objects `places` in `scene`, made or kept.
    fn targets(&mut self, scene: &Scene, places: &[usize]) -> Option<std::sync::Arc<Targets>> {
        if places.is_empty() {
            return None;
        }
        let mut key: u64 = 0xcbf2_9ce4_8422_2325;
        for &i in places {
            fingerprint(&scene.objects[i].mesh, &mut key);
        }
        if let Some((_, t)) = self.targets.iter().find(|(k, _)| *k == key) {
            return Some(t.clone());
        }
        let meshes: Vec<&RawMesh> = places.iter().map(|&i| &scene.objects[i].mesh).collect();
        let made = std::sync::Arc::new(Targets::build(&meshes)?);
        self.targets.push((key, made.clone()));
        if self.targets.len() > TARGETS_KEPT {
            self.targets.remove(0);
        }
        Some(made)
    }

    /// Starts a stroke at `s`: Shift smooths, Ctrl inverts.
    fn begin(
        &mut self,
        view: &CanvasView,
        kind: BrushKind,
        modifiers: egui::Modifiers,
        s: Sample,
        pen: bool,
        scene: &Scene,
    ) {
        if kind.is_volume() {
            let settings = self.setup.brush(kind);
            let setup = StrokeSetup {
                stabilizer: self.setup.stabilizer,
                detail: None,
                symmetry: self.setup.symmetry,
                ..StrokeSetup::default()
            };
            if let Some(v) = &mut self.volume {
                v.begin(view, kind, &settings, modifiers.command, &setup, s, pen);
            }
            return;
        }
        if self.session.is_none() {
            return;
        }
        let kind = if modifiers.shift {
            BrushKind::Smooth
        } else {
            kind
        };
        let settings = self.setup.brush(kind);
        let targets = if kind == BrushKind::SceneProject {
            let places = project_places(scene, &self.setup);
            self.targets(scene, &places)
        } else {
            None
        };
        let wrap = if self.setup.wrap.on {
            let w = self.setup.wrap;
            wrap_place(scene, &self.setup)
                .and_then(|i| self.targets(scene, &[i]))
                .map(|t| {
                    (
                        t,
                        werks_brush::project::values(w.mode, w.max_distance, w.offset),
                    )
                })
        } else {
            None
        };
        let Some(session) = &mut self.session else {
            return;
        };
        session.stroke = Stroke::start(
            &mut session.mesh,
            view,
            kind,
            &settings,
            modifiers.command,
            &StrokeSetup {
                stabilizer: self.setup.stabilizer,
                detail: Some(self.setup.detail),
                symmetry: self.setup.symmetry,
                tip: self.setup.tips.get(&settings.alpha).cloned(),
                targets,
                wrap,
            },
            s,
        );
        session.pen_stroke = pen;
    }

    fn push(&mut self, view: &CanvasView, s: Sample) {
        if let Some(v) = &mut self.volume
            && v.stroking()
        {
            v.push(view, s);
            return;
        }
        if let Some(session) = &mut self.session
            && let Some(stroke) = &mut session.stroke
        {
            stroke.push(&mut session.mesh, view, s);
        }
    }

    /// Ends the stroke: carried to the raw mesh and kept for undo.
    fn end_stroke(&mut self, scene: &mut Scene) -> bool {
        if let Some(v) = &mut self.volume
            && v.stroking()
        {
            let object = v.object;
            return match v.end(scene) {
                Some(edit) => {
                    self.new_volume_steps.push((object, edit));
                    true
                }
                None => false,
            };
        }
        let Some(session) = &mut self.session else {
            return false;
        };
        let Some(stroke) = session.stroke.take() else {
            return false;
        };
        let raw = &mut scene.objects[session.object].mesh;
        let step = stroke.finish(&mut session.mesh, raw);
        session.raw_counts = (raw.vertex_count(), raw.face_count());
        let kept = session.strokes.push(step);
        if kept {
            self.new_steps.push(session.id);
        }
        kept
    }

    /// Brush Radius and Brush Strength, as the active keymap binds them
    /// (Blender's F and Shift + F by default): start, follow the pointer,
    /// keep or put back. Returns whether they hold the pointer.
    fn adjust_keys(
        &mut self,
        ui: &Ui,
        kind: BrushKind,
        view: &CanvasView,
        keymap: &Keymap,
    ) -> bool {
        let mut settings = self.setup.brush(kind);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let typing = ui.ctx().egui_wants_keyboard_input();
        if self.adjust.is_none()
            && !typing
            && !self.stroking()
            && let Some(p) = pointer.filter(|p| view.rect.contains(*p))
        {
            // Most-specific-first (keymap `ordered`), so Shift + F (strength)
            // wins over F (radius): egui's match ignores an extra Shift.
            let started = keymap.ordered().into_iter().find(|(action, chord)| {
                matches!(action, Action::BrushStrength | Action::BrushRadius)
                    && ui.input_mut(|i| i.consume_key(chord.modifiers, chord.key))
            });
            if let Some((action, _)) = started {
                self.adjust = Some(if action == Action::BrushStrength {
                    Adjust::Strength {
                        centre: p - egui::vec2(settings.strength * STRENGTH_PIXELS, 0.0),
                        before: settings.strength,
                    }
                } else {
                    let r = self.radius_points(&settings, view, p);
                    Adjust::Radius {
                        centre: p - egui::vec2(r, 0.0),
                        before: self.radius_value(&settings),
                    }
                });
                return true;
            }
        }
        let Some(adjust) = self.adjust else {
            return false;
        };
        let (keep, cancel) = ui.input(|i| {
            (
                i.pointer.primary_pressed() || i.key_pressed(egui::Key::Enter),
                i.pointer.secondary_pressed() || i.key_pressed(egui::Key::Escape),
            )
        });
        if let Some(p) = pointer {
            match adjust {
                Adjust::Radius { centre, .. } => {
                    let d = (p - centre).length().max(1.0);
                    match settings.unit {
                        RadiusUnit::Screen => settings.radius_px = (d * view.ppp).round(),
                        RadiusUnit::Scene => {
                            let at = self.surface_at(view, centre).unwrap_or(view.camera.target);
                            settings.radius_mm =
                                (f64::from(d * view.ppp) * view.mm_per_pixel(at)) as f32;
                        }
                    }
                }
                Adjust::Strength { centre, .. } => {
                    settings.strength = ((p - centre).length() / STRENGTH_PIXELS).clamp(0.0, 1.0);
                }
            }
        }
        if cancel {
            match adjust {
                Adjust::Radius { before, .. } => match settings.unit {
                    RadiusUnit::Screen => settings.radius_px = before,
                    RadiusUnit::Scene => settings.radius_mm = before,
                },
                Adjust::Strength { before, .. } => settings.strength = before,
            }
        }
        if keep || cancel {
            self.adjust = None;
        }
        if self.setup.brush(kind) != settings {
            self.setup.brushes.insert(kind, settings.clone());
            self.changed_brush = Some((kind, settings));
        }
        ui.ctx().request_repaint();
        true
    }

    /// The brush's radius value in its own unit.
    fn radius_value(&self, s: &BrushSettings) -> f32 {
        match s.unit {
            RadiusUnit::Screen => s.radius_px,
            RadiusUnit::Scene => s.radius_mm,
        }
    }

    /// The surface point under canvas position `p` (points).
    fn surface_at(&self, view: &CanvasView, p: Pos2) -> Option<DVec3> {
        let (o, d) = view.ray(f64::from(p.x * view.ppp), f64::from(p.y * view.ppp));
        if let Some(v) = &self.volume {
            return v.ray_cast(o, d);
        }
        let session = self.session.as_ref()?;
        session.mesh.ray_cast(o, d).map(|h| h.point)
    }

    /// The brush's radius on the screen at `p`, in points.
    fn radius_points(&self, s: &BrushSettings, view: &CanvasView, p: Pos2) -> f32 {
        match s.unit {
            RadiusUnit::Screen => s.radius_px / view.ppp,
            RadiusUnit::Scene => {
                let at = self.surface_at(view, p).unwrap_or(view.camera.target);
                (f64::from(s.radius_mm) / view.mm_per_pixel(at).max(1e-12)) as f32 / view.ppp
            }
        }
    }

    /// Draws the brush cursor: a circle the brush's size at the pointer, or
    /// while F or Shift + F is held, round the place it was pressed.
    pub fn draw_cursor(&self, ui: &Ui, view: &CanvasView) {
        let Some(kind) = self.brush else { return };
        let settings = self.setup.brush(kind);
        let painter = ui.painter_at(view.rect);
        if !self.curve.is_empty() {
            let ppp = f64::from(view.ppp);
            let to = |q: [f64; 2]| Pos2::new((q[0] / ppp) as f32, (q[1] / ppp) as f32);
            let mut pts = self.curve.clone();
            if let Some(h) = self.hover {
                pts.push([f64::from(h.x) * ppp, f64::from(h.y) * ppp]);
            }
            let line: Vec<Pos2> = curve_samples(&pts, 3.0).into_iter().map(to).collect();
            painter.add(egui::Shape::line(line, Line::new(1.5, CURSOR)));
            for &q in &self.curve {
                painter.circle_filled(to(q), 3.0, CURSOR);
            }
        }
        match self.adjust {
            Some(Adjust::Radius { centre, .. }) => {
                let r = self.radius_points(&settings, view, centre);
                painter.circle_stroke(centre, r, Line::new(1.5, CURSOR));
            }
            Some(Adjust::Strength { centre, .. }) => {
                let r = settings.strength * STRENGTH_PIXELS;
                painter.circle_stroke(
                    centre,
                    STRENGTH_PIXELS,
                    Line::new(1.0, CURSOR.gamma_multiply(0.4)),
                );
                painter.circle_filled(centre, r, CURSOR.gamma_multiply(0.25));
                painter.circle_stroke(centre, r, Line::new(1.5, CURSOR));
            }
            None => {
                if let Some(p) = self.hover {
                    let r = self.radius_points(&settings, view, p);
                    painter.circle_stroke(p, r, Line::new(1.0, CURSOR));
                }
            }
        }
    }
}

/// Dynamic topology's settings as Operation Inputs shows them. Returns
/// whether anything changed.
pub fn detail_inputs(ui: &mut Ui, d: &mut DetailSettings) -> bool {
    let before = *d;
    ui.separator();
    ui.strong("Dynamic Topology");
    egui::Grid::new("detail_inputs")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label("Detail");
            ui.horizontal(|ui| {
                match d.mode {
                    DetailMode::Relative => ui.add(
                        egui::DragValue::new(&mut d.relative_px)
                            .range(0.5..=200.0)
                            .speed(0.2)
                            .suffix(" px"),
                    ),
                    DetailMode::Constant => ui.add(
                        egui::DragValue::new(&mut d.constant_mm)
                            .range(0.0001..=1000.0)
                            .speed(0.01)
                            .suffix(" mm"),
                    ),
                    DetailMode::Brush => ui.add(
                        egui::DragValue::new(&mut d.brush_percent)
                            .range(1.0..=100.0)
                            .speed(0.5)
                            .suffix(" %"),
                    ),
                }
                .on_hover_text("The Longest Edge Left Under The Brush");
                egui::ComboBox::from_id_salt("detail_mode")
                    .selected_text(match d.mode {
                        DetailMode::Relative => "Screen",
                        DetailMode::Constant => "Scene",
                        DetailMode::Brush => "Brush",
                    })
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut d.mode, DetailMode::Relative, "Screen");
                        ui.selectable_value(&mut d.mode, DetailMode::Constant, "Scene");
                        ui.selectable_value(&mut d.mode, DetailMode::Brush, "Brush");
                    });
            });
            ui.end_row();
            ui.label("Topology Rake");
            ui.add(egui::Slider::new(&mut d.rake, 0.0..=1.0));
            ui.end_row();
        });
    *d != before
}

/// The Project's rows, for Scene Project and Shrinkwrap Mode: Mode, Max
/// Distance and Offset.
fn wrap_rows(
    ui: &mut Ui,
    id: &str,
    mode: &mut werks_mesh::modifier::WrapMode,
    max_distance: &mut f32,
    offset: &mut f32,
) {
    use werks_mesh::modifier::WrapMode;
    ui.label("Mode");
    egui::ComboBox::from_id_salt(id)
        .selected_text(mode.name())
        .show_ui(ui, |ui| {
            for m in WrapMode::ALL {
                ui.selectable_value(mode, m, m.name());
            }
        });
    ui.end_row();
    ui.label("Max Distance");
    ui.add(
        egui::DragValue::new(max_distance)
            .range(0.0..=100_000.0)
            .speed(0.1)
            .suffix(" mm"),
    )
    .on_hover_text("Points Further Than This Stay Put; 0 No Limit");
    ui.end_row();
    ui.label("Offset");
    ui.add(
        egui::DragValue::new(offset)
            .range(-1000.0..=1000.0)
            .speed(0.01)
            .suffix(" mm"),
    )
    .on_hover_text("Left This Far Off The Target, Along Its Normal");
    ui.end_row();
}

/// Scene Project's targets as Operation Inputs shows them: All Visible, or
/// the objects checked of `others` (the other objects' names). Returns
/// whether anything changed.
pub fn project_target_inputs(
    ui: &mut Ui,
    targets: &mut Option<Vec<String>>,
    others: &[String],
) -> bool {
    let before = targets.clone();
    ui.horizontal(|ui| {
        ui.label("Targets");
        let mut all = targets.is_none();
        if ui
            .radio_value(&mut all, true, "All Visible")
            .on_hover_text("Every Other Shown Object")
            .changed()
            || ui
                .radio_value(&mut all, false, "Checked")
                .on_hover_text("The Objects Checked Below")
                .changed()
        {
            *targets = if all { None } else { Some(Vec::new()) };
        }
    });
    if let Some(names) = targets {
        if others.is_empty() {
            ui.weak("No Other Object In The Scene");
        }
        for name in others {
            let mut on = names.contains(name);
            if ui.checkbox(&mut on, name).changed() {
                if on {
                    names.push(name.clone());
                } else {
                    names.retain(|x| x != name);
                }
            }
        }
    }
    ui.weak("Hidden Objects Are Not Targets; Each Is Taken As Its Own Mesh");
    *targets != before
}

/// Shrinkwrap Mode's values and target as Operation Inputs shows them.
/// Returns whether its values (not the target) changed.
pub fn wrap_inputs(
    ui: &mut Ui,
    w: &mut WrapSettings,
    target: &mut String,
    others: &[String],
) -> bool {
    let before = *w;
    ui.separator();
    ui.strong("Shrinkwrap Mode");
    egui::Grid::new("wrap_inputs")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label("Target");
            egui::ComboBox::from_id_salt("wrap_target")
                .selected_text(if target.is_empty() {
                    "None"
                } else {
                    target.as_str()
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(target, String::new(), "None");
                    for name in others {
                        ui.selectable_value(target, name.clone(), name);
                    }
                });
            ui.end_row();
            wrap_rows(
                ui,
                "wrap_mode",
                &mut w.mode,
                &mut w.max_distance,
                &mut w.offset,
            );
        });
    if !target.is_empty() && !others.contains(target) {
        ui.weak(format!("{target}: Not In The Scene"));
    }
    *w != before
}

/// Radial symmetry's axis and count as Operation Inputs shows them, when
/// it is on. Returns whether anything changed.
pub fn symmetry_inputs(ui: &mut Ui, s: &mut SymmetrySettings) -> bool {
    use werks_brush::symmetry::Axis;
    if !s.radial {
        return false;
    }
    let before = *s;
    ui.separator();
    ui.horizontal(|ui| {
        ui.strong("Radial Symmetry");
        ui.add(
            egui::DragValue::new(&mut s.count)
                .range(2..=128)
                .suffix(" Copies"),
        );
        egui::ComboBox::from_id_salt("radial_axis")
            .selected_text(match s.axis {
                Axis::X => "About X",
                Axis::Y => "About Y",
                Axis::Z => "About Z",
            })
            .width(70.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut s.axis, Axis::X, "About X");
                ui.selectable_value(&mut s.axis, Axis::Y, "About Y");
                ui.selectable_value(&mut s.axis, Axis::Z, "About Z");
            });
    });
    *s != before
}

/// Which mask is made from the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskSource {
    /// From Cavity.
    Cavity,
    /// From Curvature.
    Curvature,
    /// From Angle.
    Angle,
}

impl MaskSource {
    /// The tool's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Cavity => "Mask From Cavity",
            Self::Curvature => "Mask From Curvature",
            Self::Angle => "Mask From Angle",
        }
    }

    /// The operation with settings `f`.
    pub fn op(self, f: MaskFromSettings) -> MaskOp {
        match self {
            Self::Cavity => MaskOp::Cavity(f),
            Self::Curvature => MaskOp::Curvature(f),
            Self::Angle => MaskOp::Angle(f),
        }
    }
}

/// A mask from the surface's settings as Operation Inputs shows them, and
/// Apply. Returns whether a setting changed and whether Apply was clicked.
pub fn mask_from_inputs(ui: &mut Ui, which: MaskSource, f: &mut MaskFromSettings) -> (bool, bool) {
    use werks_brush::mask::Combine;
    let before = *f;
    ui.strong(which.name());
    egui::Grid::new("mask_from_inputs")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            if which == MaskSource::Angle {
                ui.label("Limit");
                ui.add(
                    egui::DragValue::new(&mut f.limit)
                        .range(0.0..=180.0)
                        .suffix("°"),
                )
                .on_hover_text("Points Turned From The View Within This Stay Free");
                ui.end_row();
                ui.label("Falloff");
                ui.add(
                    egui::DragValue::new(&mut f.falloff)
                        .range(0.0..=180.0)
                        .suffix("°"),
                );
                ui.end_row();
            } else {
                ui.label("Factor");
                ui.add(egui::Slider::new(&mut f.factor, 0.0..=10.0));
                ui.end_row();
                ui.label("Blur");
                ui.add(
                    egui::DragValue::new(&mut f.blur)
                        .range(0..=20)
                        .suffix(" Passes"),
                );
                ui.end_row();
            }
            ui.label("Combine");
            egui::ComboBox::from_id_salt("mask_combine")
                .selected_text(format!("{:?}", f.combine))
                .show_ui(ui, |ui| {
                    for c in [
                        Combine::Replace,
                        Combine::Add,
                        Combine::Subtract,
                        Combine::Intersect,
                    ] {
                        ui.selectable_value(&mut f.combine, c, format!("{c:?}"));
                    }
                });
            ui.end_row();
        });
    let apply = ui.button("Apply").clicked();
    (*f != before, apply)
}

/// The settings of brush `kind` as Operation Inputs shows them. Returns
/// whether anything changed.
pub fn inputs(
    ui: &mut Ui,
    kind: BrushKind,
    s: &mut BrushSettings,
    tips: &[String],
    groups: &[String],
) -> bool {
    if kind.is_volume() {
        return volume_inputs(ui, kind, s);
    }
    let before = s.clone();
    ui.strong(kind.name());
    egui::Grid::new("brush_inputs")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label("Radius");
            ui.horizontal(|ui| {
                match s.unit {
                    RadiusUnit::Screen => ui.add(
                        egui::DragValue::new(&mut s.radius_px)
                            .range(1.0..=2000.0)
                            .speed(1.0)
                            .suffix(" px"),
                    ),
                    RadiusUnit::Scene => ui.add(
                        egui::DragValue::new(&mut s.radius_mm)
                            .range(0.001..=100_000.0)
                            .speed(0.1)
                            .suffix(" mm"),
                    ),
                }
                .on_hover_text("F Sets It On The Canvas");
                egui::ComboBox::from_id_salt("radius_unit")
                    .selected_text(match s.unit {
                        RadiusUnit::Screen => "Screen",
                        RadiusUnit::Scene => "Scene",
                    })
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.unit, RadiusUnit::Screen, "Screen");
                        ui.selectable_value(&mut s.unit, RadiusUnit::Scene, "Scene");
                    });
            });
            ui.end_row();
            ui.label("Strength");
            ui.add(egui::Slider::new(&mut s.strength, 0.0..=1.0))
                .on_hover_text("Shift + F Sets It On The Canvas");
            ui.end_row();
            ui.label("Pressure");
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.pressure_size, "Size");
                ui.checkbox(&mut s.pressure_strength, "Strength");
            });
            ui.end_row();
            ui.label("Spacing");
            ui.add(
                egui::DragValue::new(&mut s.spacing)
                    .range(1.0..=100.0)
                    .speed(0.5)
                    .suffix(" %"),
            );
            ui.end_row();
            use BrushKind as K;
            if !matches!(
                kind,
                K::Smooth
                    | K::Grab
                    | K::Mask
                    | K::Inflate
                    | K::ElasticGrab
                    | K::Pose
                    | K::Boundary
                    | K::Relax
                    | K::SurfaceSmooth
                    | K::SceneProject
            ) {
                ui.label("Normal Radius");
                ui.add(egui::Slider::new(&mut s.normal_radius, 0.05..=1.0));
                ui.end_row();
            }
            if kind == K::SceneProject {
                wrap_rows(
                    ui,
                    "project_mode",
                    &mut s.project_mode,
                    &mut s.project_max_distance,
                    &mut s.project_offset,
                );
            }
            if kind == K::Layer {
                ui.label("Height");
                ui.add(egui::Slider::new(&mut s.height, 0.01..=1.0))
                    .on_hover_text("A Part Of The Radius");
                ui.end_row();
            }
            if kind == K::ElasticGrab {
                use werks_brush::settings::ElasticMode as E;
                ui.label("Deform");
                egui::ComboBox::from_id_salt("elastic_mode")
                    .selected_text(format!("{:?}", s.elastic))
                    .show_ui(ui, |ui| {
                        for m in [E::Grab, E::BiScale, E::TriScale, E::Scale, E::Twist] {
                            ui.selectable_value(&mut s.elastic, m, format!("{m:?}"));
                        }
                    });
                ui.end_row();
                ui.label("Volume Kept");
                ui.add(egui::Slider::new(&mut s.volume, 0.0..=0.49));
                ui.end_row();
            }
            if kind == K::Pose {
                ui.label("Segments");
                ui.add(egui::DragValue::new(&mut s.segments).range(1..=16));
                ui.end_row();
                ui.label("Joint Offset");
                ui.add(egui::Slider::new(&mut s.pose_offset, 0.0..=2.0))
                    .on_hover_text("A Part Of The Radius");
                ui.end_row();
            }
            if kind == K::Boundary {
                use werks_brush::settings::BoundaryMode as B;
                ui.label("Deform");
                egui::ComboBox::from_id_salt("boundary_mode")
                    .selected_text(format!("{:?}", s.boundary))
                    .show_ui(ui, |ui| {
                        for m in [B::Bend, B::Expand, B::Inflate, B::Grab, B::Twist, B::Smooth] {
                            ui.selectable_value(&mut s.boundary, m, format!("{m:?}"));
                        }
                    });
                ui.end_row();
            }
            if kind == K::Relax {
                ui.label("Mode");
                ui.checkbox(&mut s.slide, "Slide Along The Stroke");
                ui.end_row();
            }
            if kind == K::SurfaceSmooth {
                ui.label("Shape Kept");
                ui.add(egui::Slider::new(&mut s.hc_alpha, 0.0..=1.0))
                    .on_hover_text("Alpha");
                ui.end_row();
                ui.label("Spread Kept");
                ui.add(egui::Slider::new(&mut s.hc_beta, 0.0..=1.0))
                    .on_hover_text("Beta");
                ui.end_row();
                ui.label("Passes");
                ui.add(egui::DragValue::new(&mut s.passes).range(1..=20));
                ui.end_row();
            }
            if matches!(kind, K::Crease | K::DamStandard | K::Blob | K::SnakeHook) {
                ui.label(if kind == K::Blob { "Swell" } else { "Pinch" });
                ui.add(egui::Slider::new(&mut s.pinch, 0.0..=1.0));
                ui.end_row();
            }
            if kind == K::MultiplaneScrape {
                ui.label("Plane Angle");
                ui.add(
                    egui::DragValue::new(&mut s.plane_angle)
                        .range(1.0..=179.0)
                        .suffix("°"),
                );
                ui.end_row();
            }
            if kind == K::Polish {
                ui.label("Hold Edges");
                ui.add(egui::Slider::new(&mut s.edge_hold, 0.0..=1.0));
                ui.end_row();
            }
            let planar = matches!(
                kind,
                K::Clay
                    | K::ClayBuildup
                    | K::ClayStrips
                    | K::ClayTubes
                    | K::Flatten
                    | K::Fill
                    | K::Scrape
                    | K::Polish
                    | K::MultiplaneScrape
            );
            if planar {
                ui.label("Tip");
                ui.checkbox(&mut s.square, "Square, Along The Stroke");
                ui.end_row();
                ui.label("Plane Offset");
                ui.add(egui::Slider::new(&mut s.plane_offset, -1.0..=1.0));
                ui.end_row();
                ui.checkbox(&mut s.use_plane_trim, "Plane Trim");
                ui.add_enabled(
                    s.use_plane_trim,
                    egui::Slider::new(&mut s.plane_trim, 0.0..=1.0),
                );
                ui.end_row();
            }
        });
    egui::CollapsingHeader::new("Auto-Masking")
        .id_salt("brush_automask")
        .show(ui, |ui| {
            ui.checkbox(&mut s.auto_connected, "Connected")
                .on_hover_text("Only The Surface Joined To The Point Under The Brush");
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.auto_cavity, "Cavity")
                    .on_hover_text("Hollows Held");
                ui.add_enabled(
                    s.auto_cavity,
                    egui::Slider::new(&mut s.cavity_factor, 0.0..=5.0),
                );
                ui.add_enabled(
                    s.auto_cavity,
                    egui::Checkbox::new(&mut s.cavity_invert, "Invert"),
                )
                .on_hover_text("Only Hollows Move");
            });
            ui.horizontal(|ui| {
                ui.label("Vertex Group");
                egui::ComboBox::from_id_salt("auto_group")
                    .selected_text(if s.auto_group.is_empty() {
                        "None"
                    } else {
                        s.auto_group.as_str()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.auto_group, String::new(), "None");
                        for g in groups {
                            ui.selectable_value(&mut s.auto_group, g.clone(), g);
                        }
                    })
                    .response
                    .on_hover_text("Each Point Moves By Its Weight In The Group");
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.auto_normal, "Normal")
                    .on_hover_text("Points Turned From The Stroke's Starting Direction Held");
                ui.add_enabled(
                    s.auto_normal,
                    egui::DragValue::new(&mut s.normal_limit)
                        .range(0.0..=180.0)
                        .suffix("°"),
                )
                .on_hover_text("Limit");
                ui.add_enabled(
                    s.auto_normal,
                    egui::DragValue::new(&mut s.normal_falloff)
                        .range(0.0..=180.0)
                        .suffix("°"),
                )
                .on_hover_text("Falloff");
            });
        });
    ui.horizontal(|ui| {
        if !kind.captures() && kind != BrushKind::Mask {
            ui.checkbox(&mut s.accumulate, "Accumulate").on_hover_text(
                "Off: The Brush Follows The Surface As It Was When The Stroke Began",
            );
        }
        ui.checkbox(&mut s.front_faces_only, "Front Faces Only");
    });
    if !kind.captures() {
        ui.horizontal(|ui| {
            ui.label("Stroke");
            egui::ComboBox::from_id_salt("stroke_mode")
                .selected_text(s.stroke.name())
                .show_ui(ui, |ui| {
                    for m in werks_brush::settings::StrokeMode::ALL {
                        ui.selectable_value(&mut s.stroke, m, m.name());
                    }
                });
        });
        if s.stroke == werks_brush::settings::StrokeMode::Curve {
            ui.weak("Click Points On The Surface · Enter Lays The Stroke · Backspace · Esc");
        }
        egui::CollapsingHeader::new("Tip")
            .id_salt("brush_tip")
            .show(ui, |ui| {
                egui::ComboBox::from_id_salt("brush_alpha")
                    .selected_text(if s.alpha.is_empty() {
                        "None"
                    } else {
                        s.alpha.as_str()
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.alpha, String::new(), "None");
                        // Stamp takes alphas, Vector Displacement vector
                        // maps (0.0.48); the others either.
                        let vector = werks_brush::alpha::is_vector_name;
                        for t in tips.iter().filter(|t| match kind {
                            BrushKind::Stamp => !vector(t),
                            BrushKind::VectorDisplacement => vector(t),
                            _ => true,
                        }) {
                            ui.selectable_value(&mut s.alpha, t.clone(), t);
                        }
                    });
                ui.horizontal(|ui| {
                    ui.label("Angle");
                    ui.add(
                        egui::DragValue::new(&mut s.alpha_angle)
                            .range(-360.0..=360.0)
                            .suffix("°"),
                    );
                    ui.checkbox(&mut s.alpha_follow, "With The Stroke");
                });
                ui.checkbox(&mut s.alpha_tiled, "Tiled");
                ui.weak("PNG Alphas And EXR Vector Maps: The Library's Alphas Folder");
            });
    }
    egui::CollapsingHeader::new("Falloff")
        .id_salt("brush_falloff")
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (name, _) in FALLOFFS {
                    if ui.small_button(name).clicked() {
                        s.falloff = falloff_preset(name);
                    }
                }
            });
            crate::pen::curve_editor(ui, "Edge → Centre", &mut s.falloff, 160.0, false);
        });
    *s != before
}

/// A volume brush's settings as Operation Inputs shows them: radius,
/// strength, pressure, spacing and blend, and the falloff for the brushes
/// that use it. Returns whether anything changed.
fn volume_inputs(ui: &mut Ui, kind: BrushKind, s: &mut BrushSettings) -> bool {
    let before = s.clone();
    ui.strong(kind.name());
    egui::Grid::new("volume_brush_inputs")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label("Radius");
            ui.horizontal(|ui| {
                match s.unit {
                    RadiusUnit::Screen => ui.add(
                        egui::DragValue::new(&mut s.radius_px)
                            .range(1.0..=2000.0)
                            .speed(1.0)
                            .suffix(" px"),
                    ),
                    RadiusUnit::Scene => ui.add(
                        egui::DragValue::new(&mut s.radius_mm)
                            .range(0.001..=100_000.0)
                            .speed(0.1)
                            .suffix(" mm"),
                    ),
                }
                .on_hover_text("F Sets It On The Canvas");
                egui::ComboBox::from_id_salt("volume_radius_unit")
                    .selected_text(match s.unit {
                        RadiusUnit::Screen => "Screen",
                        RadiusUnit::Scene => "Scene",
                    })
                    .width(70.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut s.unit, RadiusUnit::Screen, "Screen");
                        ui.selectable_value(&mut s.unit, RadiusUnit::Scene, "Scene");
                    });
            });
            ui.end_row();
            ui.label("Strength");
            ui.add(egui::Slider::new(&mut s.strength, 0.0..=1.0))
                .on_hover_text(match kind {
                    BrushKind::Snake => "How Fast The Tube Tapers",
                    BrushKind::Spikes => "How Tall Each Spike Stands",
                    _ => "Shift + F Sets It On The Canvas",
                });
            ui.end_row();
            ui.label("Pressure");
            ui.horizontal(|ui| {
                ui.checkbox(&mut s.pressure_size, "Size");
                ui.checkbox(&mut s.pressure_strength, "Strength");
            });
            ui.end_row();
            ui.label("Spacing");
            ui.add(
                egui::DragValue::new(&mut s.spacing)
                    .range(1.0..=200.0)
                    .speed(0.5)
                    .suffix(" %"),
            );
            ui.end_row();
            ui.label("Blend");
            ui.add(
                egui::DragValue::new(&mut s.blend)
                    .range(0.0..=100.0)
                    .speed(0.5)
                    .suffix(" %"),
            )
            .on_hover_text("How Far Each Addition Rounds Into The Surface, A Part Of The Radius");
            ui.end_row();
        });
    if kind != BrushKind::Snake {
        ui.checkbox(&mut s.accumulate, "Accumulate")
            .on_hover_text("Off: The Brush Follows The Surface As It Was When The Stroke Began");
    }
    if matches!(kind, BrushKind::VolumeFill | BrushKind::Extrude) {
        egui::CollapsingHeader::new("Falloff")
            .id_salt("volume_brush_falloff")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (name, _) in FALLOFFS {
                        if ui.small_button(name).clicked() {
                            s.falloff = falloff_preset(name);
                        }
                    }
                });
                crate::pen::curve_editor(ui, "Edge → Centre", &mut s.falloff, 160.0, false);
            });
    }
    *s != before
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_brush::engine::Stroke;
    use werks_mesh::test_meshes::wavy_surface;

    #[test]
    fn targets_are_the_shown_others_and_kept_while_unchanged() {
        use werks_mesh::scene::SceneObject;
        let mut scene = Scene::default();
        for name in ["A", "B", "C"] {
            let mut m = wavy_surface(200);
            m.name = name.into();
            scene.objects.push(SceneObject::new(m));
        }
        scene.active = Some(0);
        scene.objects[2].visible = false;
        let mut setup = Setup::default();
        assert_eq!(project_places(&scene, &setup), vec![1]);
        setup.project_targets = Some(vec!["C".into()]);
        assert!(project_places(&scene, &setup).is_empty(), "hidden");
        scene.objects[2].visible = true;
        assert_eq!(project_places(&scene, &setup), vec![2]);

        assert_eq!(wrap_place(&scene, &setup), None);
        setup.wrap_target = "A".into();
        assert_eq!(wrap_place(&scene, &setup), None, "never its own target");
        setup.wrap_target = "B".into();
        assert_eq!(wrap_place(&scene, &setup), Some(1));

        let mut s = Sculpting::default();
        let first = s.targets(&scene, &[1]).expect("triangles");
        let again = s.targets(&scene, &[1]).unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &again), "kept");
        scene.objects[1].mesh.set_position(0, [0.0, 0.0, 50.0]);
        let changed = s.targets(&scene, &[1]).unwrap();
        assert!(!std::sync::Arc::ptr_eq(&first, &changed), "made again");
        assert!(s.targets(&scene, &[]).is_none());
    }

    /// Looking straight down on the wavy surface, 0.1 mm a pixel.
    struct Down;

    impl View for Down {
        fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
            (DVec3::new(x * 0.1, -y * 0.1, 100.0), DVec3::NEG_Z)
        }
        fn mm_per_pixel(&self, _: DVec3) -> f64 {
            0.1
        }
        fn forward(&self) -> DVec3 {
            DVec3::NEG_Z
        }
    }

    #[test]
    fn a_grown_node_moves_to_spare_room() {
        let m = werks_surface::convert::from_raw(&wavy_surface(50_000));
        assert!(m.is_triangulated());
        let mut slots = Slots::of(&m, 30.0);
        assert!(slots.total >= slots.used * 3 / 2 - 10);
        let old = (slots.base[0], slots.room[0]);
        let used = slots.used;
        assert_eq!(slots.relocate(0, old.1 + 1), Some(old));
        assert_eq!(slots.base[0], used);
        assert!(slots.room[0] > old.1 && slots.base[0].is_multiple_of(EDGE_BITS_PER_WORD));
        assert_eq!(slots.relocate(1, slots.total), None, "no room left");
        // Quads keep no spare room.
        let q = werks_surface::convert::from_raw(&werks_mesh::test_meshes::quad_box(10.0));
        let qs = Slots::of(&q, 30.0);
        assert_eq!(qs.total, qs.used);
    }

    #[test]
    fn a_curve_passes_through_its_points() {
        let pts = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        let c = curve_samples(&pts, 1.0);
        for p in pts {
            assert!(
                c.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < 1e-9),
                "{p:?}"
            );
        }
        for w in c.windows(2) {
            assert!((w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) < 1.6);
        }
    }

    #[test]
    fn runs_join_near_points() {
        assert_eq!(runs(&[]), vec![]);
        assert_eq!(runs(&[3, 4, 10, 200, 500]), vec![(3, 200), (500, 500)]);
    }

    #[test]
    fn a_stroke_marks_only_the_nodes_it_reaches() {
        let mut m = werks_surface::convert::from_raw(&wavy_surface(200_000));
        let slots = Slots::of(&m, 30.0);
        assert!(slots.fits(&m, 30.0) && !slots.fits(&m, 45.0));
        assert!(slots.base.iter().all(|b| b % EDGE_BITS_PER_WORD == 0));
        m.take_changed();
        m.take_dirty_points();
        let nodes = m.nodes().len();
        let brush = werks_brush::settings::BrushSettings::for_kind(BrushKind::Draw);
        let sample = |x: f64| Sample {
            x,
            pressure: 1.0,
            buttons: 1,
            ..Sample::default()
        };
        let mut s = Stroke::start(
            &mut m,
            &Down,
            BrushKind::Draw,
            &brush,
            false,
            &StrokeSetup::default(),
            sample(0.0),
        )
        .expect("on the surface");
        s.push(&mut m, &Down, sample(40.0));
        assert!(m.take_changed().is_empty(), "no node's triangles changed");
        let dirty = m.take_dirty_points();
        assert!(!dirty.is_empty() && dirty.len() < m.point_count() / 20);
        let mut reached: Vec<u32> = m
            .shading_triangles(&dirty)
            .iter()
            .map(|&t| m.node_of(t))
            .collect();
        reached.sort_unstable();
        reached.dedup();
        assert!(reached.len() * 4 < nodes, "{} of {nodes}", reached.len());
        // A node's slot: its triangles, then empty places with no area.
        let n = reached[0];
        let room = slots.room[n as usize];
        let (tris, normals, edges) = node_arrays(&m, n as usize, room, smooth_cos(30.0));
        let held = m.nodes()[n as usize].tris.len();
        assert_eq!(
            (tris.len(), normals.len(), edges.len()),
            (room * 3, room * 3, room / 10)
        );
        assert!(tris[held * 3..].iter().all(|&c| c == 0));
        assert!(tris[..held * 3].iter().any(|&c| c != 0));
        // Redoing only the triangles the moved points shade gives the same
        // normals as redoing every node whole.
        let cos = smooth_cos(30.0);
        let fresh = Slots::of(&m, 30.0);
        let mut normals: Vec<u32> = (0..m.nodes().len())
            .flat_map(|n| node_arrays(&m, n, fresh.room[n], cos).1)
            .collect();
        // Spoil the normals the stroke changed, then redo just those.
        let shaded = m.shading_triangles(&dirty);
        for &t in &shaded {
            let at = (fresh.base[m.node_of(t) as usize] + m.slot_of(t) as usize) * 3;
            normals[at..at + 3].fill(0);
        }
        let whole = vec![false; m.nodes().len()];
        let ranges = shade(&m, &fresh, &whole, &shaded, cos, &mut normals);
        assert!(!ranges.is_empty());
        let want: Vec<u32> = (0..m.nodes().len())
            .flat_map(|n| node_arrays(&m, n, fresh.room[n], cos).1)
            .collect();
        assert_eq!(normals, want);
    }
}
