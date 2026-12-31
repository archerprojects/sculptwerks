//! SculptWerks — 3D canvas | v0.0.68 | Wednesday 23 December 2026
//!
//! Hosts the camera and the renderer, and turns input into camera moves:
//!
//! * middle drag orbits; middle + right drag, or Shift + middle drag, pans
//!   (Overwatch, Tuesday 17 November 2026: the right button pressed while the
//!   middle is held); with the wheel or a two-finger drag, Shift orbits and
//!   Ctrl pans (SD-SW-016);
//! * the wheel zooms toward the point under the cursor: the active
//!   object's surface there, found by a ray cast through a BVH
//!   (`werks_geom::bvh`); with no surface under the cursor, or while the BVH
//!   is still being built, the plane through the camera's target facing the
//!   camera;
//! * the navigation tools (Orbit, Pan, Zoom icons) make left drag orbit, pan
//!   or zoom; Esc stops them.
//!
//! **View pie.** Eight choices round a centre, in Blender's layout: Right,
//! Back, Top, Front, Left, Iso, Bottom and Zoom Extents. It opens at the
//! canvas centre from the Operations Bar's icon, and at the cursor from a
//! tap of right Alt (a second tap closes it); moving toward a choice
//! highlights it, a click chooses it, and a click in the centre or Esc
//! closes it. Zoom Extents frames every shown object; with none it is
//! shown faded.
//!
//! **Scene.** The canvas holds the scene's objects ([`Canvas::set_scene`],
//! production notes §4.9): the active object is drawn as it is, the other
//! shown objects faded behind it, hidden ones not at all. Each is uploaded
//! to the GPU once; a change to the scene ([`Canvas::edit_scene`]) uploads
//! them again and keeps the view. [`Canvas::set_scene`] frames the view on
//! what is shown; a scene with nothing shown (File → New) puts the view
//! back to its start.
//!
//! **Picking.** The active object's BVH is built on a worker thread each
//! time the scene changes (a ten-million-triangle mesh takes a moment); a
//! newer change drops a build still running. Its result arrives with the
//! next frame ([`Canvas::ui`]).
//!
//! **Display.** The display switch's choices reach the renderer each frame
//! ([`Canvas::set_display`]); [`Canvas::full_display`] says whether this GPU
//! and mesh can show more than Solid and Flat.
//!
//! **Sculpting** (`sculpt.rs`): with a brush chosen and no navigation tool
//! on, left drag or the pen sculpts the active object, whose sculpt mesh
//! the canvas then draws in place of its raw mesh; the wheel and middle
//! drag still move the view. Picking uses the sculpt mesh while there is
//! one. A volume brush on a volume object works the same way on the
//! object's field, the canvas drawing its surface as the strokes change it
//! (`volume.rs`, 0.0.16).
//!
//! **Selection** (`select.rs`, 0.0.13). With a select tool on, left button
//! input selects points, edges or faces of the active object, by the
//! select mode ([`Canvas::set_select_kind`]): a click (Tweak), a dragged
//! box, a drawn lasso or a painted circle. In Solid, what shows is found in
//! a face-ID image of the view (`werks_render::renderer`), drawn again only
//! when the view, the canvas size or the mesh has changed since; in X-Ray
//! and Wireframe, by where things fall on screen, front and back. Box,
//! Lasso and Tweak hand their flips to the shell when the drag ends
//! ([`Canvas::take_selection`]), which applies them as one undo step
//! ([`Canvas::edit_marks`]); Circle shows what it paints as it goes and
//! hands the flips over when the button goes up. Tweak lights the face,
//! point or edge it would take. A select tool works on the raw mesh, so
//! while one is on the canvas shows the raw mesh in place of the sculpt
//! mesh, and sends the sculpt mesh up again when a brush is chosen; so
//! too while a vertex group's weights are drawn (0.0.14).
//!
//! **Pivot Point, active element and 3D cursor** (0.0.30, SD-SW-010;
//! `UI_STANDARD.md` §2). The select history (`werks_mesh::selection`):
//! a plain Tweak click starts it afresh, Ctrl makes the item active even
//! when already selected, Shift takes it out; the active element, the last
//! item still selected on the active object, is drawn faint yellow. `.`
//! opens the Pivot Point pie and Shift + S the 3D cursor's snap pie:
//! release the key over a choice, or click one; Esc closes. Shift +
//! right-click puts the cursor on the surface under the pointer, or on
//! empty canvas in the plane through it facing the view; it is drawn as
//! Blender's red and white ring. A snap that moves the selection is handed
//! over as a Tweak move is, and is refused on a volume object. The active
//! object's origin is drawn as a small orange dot.
//!
//! **Modifier stacks** (0.0.39, M10; `modifiers.rs`). An object whose
//! stack changes it is drawn as the stack's result ([`Canvas::set_result`]),
//! worked out on a worker by the shell and handed over as it arrives, the
//! newest kept; while it is being sculpted, too, the stroke working on the
//! object's own mesh under it. With a select tool on, or weights drawn, the
//! active object shows its own mesh, its points where the modifiers up to
//! the last with its edit cage on leave them ([`Canvas::set_cage`]), and
//! the select tools work on what shows. An object a shown object's
//! Boolean cuts with is drawn as wire, its edges with depth, in place of a
//! faded solid, unless it is the active one (0.0.40).
//!
//! **Modifier handles** (0.0.42; [`Canvas::set_handles`]): the picked
//! modifier's handles (Curve's points, Lattice's cage, Hook's points) drawn
//! as dots joined by lines; a click on one picks it and a move-only gizmo
//! moves it, handed to the shell as it goes ([`Canvas::take_handle_move`]).
//! Not while a brush, select tool, Construct tool or navigation tool is on.
//!
//! The scene is rendered into an offscreen texture (`werks_render::renderer`)
//! and shown as an image filling the canvas area.

use std::sync::mpsc::{Receiver, channel};

use egui::{Color32, Key, Modifiers, Pos2, Rect, Sense, Stroke, Ui, pos2};
use werks_geom::bvh::TriangleBvh;
use werks_geom::{DVec2, DVec3};
use werks_mesh::raw::RawMesh;
use werks_mesh::scene::Scene;
use werks_mesh::selection::{self, Element, Flips, Found, Kind, Mode, SelectHistory, Snapshot};
use werks_render::camera::{Camera, Projection, StandardView};
use werks_render::renderer::{CanvasRenderer, DrawMode, RenderStyle, Shade};

use crate::keymap::{Action, Keymap};
use crate::sculpt::{CanvasView, Sculpting, Setup};
use crate::select::{
    IdImage, SelectTool, Shape, TWEAK_REACH, face_triangles, faces_by_centre, faces_of, nearest,
    segment_distance,
};
use crate::settings::{DisplayMode, Shading};
use werks_brush::settings::{BrushKind, BrushSettings};

/// Wheel zoom sensitivity: factor = exp(−scroll_points × this).
const WHEEL_ZOOM: f64 = 0.0015;
/// Zoom-tool drag sensitivity, per point of vertical drag.
const DRAG_ZOOM: f64 = 0.01;

/// How long after the camera last moved the canvas keeps rendering at the
/// lighter navigating size before it restores full detail (M12).
const NAV_SETTLE: std::time::Duration = std::time::Duration::from_millis(120);

/// What left drag does while a navigation tool is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavTool {
    /// No navigation tool: left drag is free for the work tools.
    None,
    /// Left drag orbits.
    Orbit,
    /// Left drag pans.
    Pan,
    /// Left drag zooms toward the orbit target.
    Zoom,
}

/// A view pie choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PieChoice {
    View(StandardView),
    /// Frames the shown mesh.
    ZoomExtents,
}

/// View pie layout, Blender's: W Left, E Right, S Bottom, N Top, NW Front,
/// NE Back, SW Iso, SE Zoom Extents. Angles in screen degrees, 0° = east,
/// counter-clockwise (y up).
const PIE: [(&str, f32, PieChoice); 8] = [
    ("Right", 0.0, PieChoice::View(StandardView::Right)),
    ("Back", 45.0, PieChoice::View(StandardView::Back)),
    ("Top", 90.0, PieChoice::View(StandardView::Top)),
    ("Front", 135.0, PieChoice::View(StandardView::Front)),
    ("Left", 180.0, PieChoice::View(StandardView::Left)),
    ("Iso", 225.0, PieChoice::View(StandardView::Iso)),
    ("Bottom", 270.0, PieChoice::View(StandardView::Bottom)),
    ("Zoom Extents", 315.0, PieChoice::ZoomExtents),
];
/// Pie radius in points.
const PIE_RADIUS: f32 = 95.0;
/// Inner dead zone: the cursor must leave this circle to highlight a choice.
const PIE_DEAD: f32 = 22.0;

/// How near a point or edge a face of it must show for it to count as
/// showing, in points.
const SHOWS_REACH: f32 = 2.0;
/// A click this near Trim Polyline's first point closes it, in points.
const POLYLINE_CLOSE: f32 = 6.0;
/// A lasso takes a new point once the cursor has moved this far, in points.
const LASSO_STEP: f32 = 3.0;
/// How far the pointer moves between Curve Insert's points, in points.
const CURVE_STEP: f32 = 6.0;
/// Colour of the select shapes drawn over the canvas.
const SHAPE: Color32 = Color32::from_rgb(40, 40, 40);

/// What identifies the view a face-ID image was drawn for: the camera's
/// matrix, the image's size and the mesh upload.
/// A Curve Insert drag: its screen points, and the surface's points and
/// normals under them.
type CurveDrag = (Vec<Pos2>, Vec<(DVec3, DVec3)>);

type IdKey = ([f64; 16], u32, u32, u64);

/// A select drag under way.
enum Drag {
    /// A box from this corner, in points, joining by this mode.
    Box(Pos2, Mode),
    /// A lasso through these points, joining by this mode.
    Lasso(Vec<Pos2>, Mode),
    /// A circle painting: the selection when it started, the mode, what
    /// it has found so far, and in X-Ray where everything is on screen.
    Circle {
        start: Snapshot,
        mode: Mode,
        found: Found,
        screen: Option<Screen>,
    },
    /// A Tweak drag begun on the selection, moving it (SD-SW-015): the
    /// point under the press, the plane facing the camera through it (its
    /// normal), the points moving and where they started.
    Move {
        anchor: DVec3,
        normal: DVec3,
        points: Vec<u32>,
        before: Vec<[f32; 3]>,
    },
}

/// Above this many points a Tweak move is not shown live: the mesh would
/// be sent to the GPU again every frame. It moves when the button is let
/// go, a guide line showing the way meanwhile.
const LIVE_MOVE_LIMIT: usize = 200_000;

/// Where the active object falls on screen, in face-ID image pixels;
/// `None` for what is removed or behind the camera.
struct Screen {
    /// Each point; only points of live faces.
    points: Vec<Option<Pos2>>,
    /// Each face's centre.
    centres: Vec<Option<Pos2>>,
    /// Every edge of a live face.
    edges: Vec<[u32; 2]>,
}

/// What Tweak would take.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Picked {
    Face(u32),
    Point(u32),
    Edge([u32; 2]),
}

/// The active element's colour: faint yellow `#fff2a0` (SD-SW-010; the
/// suite's, as SketchSmith 1.8.0's).
const ACTIVE: Color32 = Color32::from_rgb(0xff, 0xf2, 0xa0);
/// The 3D cursor's ring colours, Blender's.
const CURSOR_RED: Color32 = Color32::from_rgb(230, 40, 40);
/// The object origin's dot.
const ORIGIN_DOT: Color32 = Color32::from_rgb(255, 122, 0);
/// Measurement overlays (Distance, Caliper): amber (0.0.49).
const MEASURE: Color32 = Color32::from_rgb(255, 176, 0);

/// Highlight colour of the chosen pie entry.
const PIE_HIGHLIGHT: Color32 = Color32::from_rgb(60, 110, 230);

/// The 3D canvas.
pub struct Canvas {
    camera: Camera,
    /// The camera as it stood last frame, to notice navigation (M12).
    prev_camera: Option<Camera>,
    /// While set and not yet past, the canvas renders at the lighter
    /// navigating size (M12 adaptive canvas quality).
    motion_until: Option<std::time::Instant>,
    /// Render fraction to use while navigating; 1.0 turns it off. Set from
    /// the performance preferences each frame.
    nav_scale: f32,
    style: RenderStyle,
    render_state: Option<egui_wgpu::RenderState>,
    renderer: Option<CanvasRenderer>,
    /// The GPU can draw the shader-drawn display (`gpu::full_display`).
    full: bool,
    /// The rendered frame's handle in egui, once registered.
    texture: Option<egui::TextureId>,
    /// The canvas area of the last frame, in points.
    rect: Rect,
    nav: NavTool,
    /// Centre of the open view pie, if open.
    pie: Option<Pos2>,
    /// Set when the pie is asked for, with where it opens (`true`: at the
    /// cursor); it opens on the canvas's next frame.
    pie_requested: Option<bool>,
    /// The scene's objects and the active one.
    scene: Scene,
    /// The scene changed since it was last uploaded.
    scene_changed: bool,
    /// The active object's display triangles and their BVH, once built.
    pick: Option<Pick>,
    /// The BVH being built for the active object, if any.
    building: Option<Receiver<Pick>>,
    /// Counts changes to the scene, for figures worked out from it.
    revision: u64,
    /// View → Smooth Angle, degrees: smooth shading blends faces within it.
    smooth_angle: f32,
    /// The brushes, and the object being sculpted.
    sculpting: Sculpting,
    /// Pixels per point, last frame.
    ppp: f32,
    /// The select tool in use, if any.
    select: Option<SelectTool>,
    /// The Trim tool in use, if any (0.0.45).
    trim: Option<crate::trim::TrimTool>,
    /// A Trim drag under way: where it began and, for Lasso, its points.
    trim_drag: Option<Vec<Pos2>>,
    /// Trim Polyline's points so far.
    polyline: Vec<Pos2>,
    /// A Trim shape finished, for the shell.
    trim_done: Option<crate::trim::TrimShape>,
    /// The Trim mode Operation Inputs gives, for the hint.
    trim_mode: crate::trim::TrimMode,
    /// Insert Mesh is on (0.0.46).
    insert: bool,
    /// A click of Insert Mesh, for the shell: where, or `None` off the
    /// active object.
    insert_done: Option<Option<crate::insert::Placement>>,
    /// Curve Insert is on (0.0.47).
    curve: bool,
    /// A Curve Insert drag under way: its screen points, and the surface's
    /// points and normals under them.
    curve_drag: Option<CurveDrag>,
    /// A Curve Insert stroke finished, for the shell (empty: it missed).
    curve_done: Option<Vec<(DVec3, DVec3)>>,
    /// The measurement tool in use, if any (Distance, Caliper; 0.0.49).
    measure: Option<crate::measure::MeasureKind>,
    /// Measurements placed on the active object, drawn and re-resolved as the
    /// surface changes.
    measurements: Vec<crate::measure::Measurement>,
    /// A Distance's first point, while it waits for the second.
    measure_pending: Option<crate::measure::Anchor>,
    /// The scene revision the measurements were last resolved at (`u64::MAX`
    /// forces a resolve).
    measure_at: u64,
    /// The active object the measurements belong to; a change clears them.
    measure_active: Option<usize>,
    /// What the select tools pick.
    kind: Kind,
    /// The mode Operation Inputs gives the select tool in use.
    select_mode: Mode,
    /// Select Circle's diameter, in points.
    circle_diameter: f32,
    /// A select drag under way.
    drag: Option<Drag>,
    /// The face-ID image of the view, and what it was drawn for.
    ids: Option<(IdKey, IdImage)>,
    /// Each display triangle's face, for the active object, once worked
    /// out.
    triangle_face: Option<Vec<u32>>,
    /// Counts the raw mesh's uploads, so an old face-ID image is not used.
    uploads: u64,
    /// The selection changed since it was last sent to the GPU.
    selection_changed: bool,
    /// Flips a select tool has finished, for the shell to apply.
    selection_done: Option<Flips>,
    /// A Tweak move finished, once: the shell applies it as one undo step.
    move_done: Option<werks_mesh::history::Edit>,
    /// The last item a Tweak click picked, where a path pick starts.
    last_pick: Option<Found>,
    /// A message for the bottom line, once (a move refused).
    note: Option<&'static str>,
    /// What Tweak would take, as lit.
    hover: Option<Picked>,
    /// The display triangles of the face Tweak would take.
    hover_triangles: (u32, u32),
    /// Each display triangle's three points, once worked out.
    triangle_corners: Option<Vec<u32>>,
    /// The vertex group whose weights are drawn, if any.
    weight_group: Option<usize>,
    /// The Construct tool at work, if any (0.0.18).
    construct: Option<crate::construct::Construct>,
    /// Which unweighted points show black (View → Zero Weights).
    zero_weights: werks_render::mesh::ZeroWeights,
    /// The renderer shows the sculpt mesh (else the raw mesh).
    sculpt_shown: bool,
    /// The select history and the object it belongs to (0.0.30).
    history: (SelectHistory, Option<usize>),
    /// The Pivot Point pie, open at this point (`.`).
    pivot_pie: Option<Pos2>,
    /// The Pivot Point in use.
    pivot: crate::pivot::PivotPoint,
    /// A Pivot Point chosen in the pie, once.
    pivot_chosen: Option<crate::pivot::PivotPoint>,
    /// The 3D cursor, mm.
    cursor: DVec3,
    /// The snap pie, open at this point (Shift + S).
    snap_pie: Option<Pos2>,
    /// Each object's modifier stack result, by place (0.0.39).
    results: std::collections::HashMap<usize, std::sync::Arc<RawMesh>>,
    /// The active object's edit cage: its own mesh with its points where
    /// the cage's modifiers leave them, and its place.
    cage: Option<(usize, std::sync::Arc<RawMesh>)>,
    /// The active object's shown mesh must go to the GPU again.
    active_changed: bool,
    /// The other objects must go to the GPU again.
    others_changed: bool,
    /// Counts changes to what is drawn without a change to the scene (a
    /// result arriving), for figures worked out from it.
    drawn: u64,
    /// The active object shows its stack's result (so no selection marks).
    result_shown: bool,
    /// The picked modifier's handles (0.0.42).
    handles: Option<Handles>,
}

/// A modifier's handles on the canvas (0.0.42).
struct Handles {
    /// The object, and the modifier in its stack.
    place: usize,
    index: usize,
    /// The handles' places, mm.
    points: Vec<DVec3>,
    /// The lines drawn between them.
    links: Vec<[usize; 2]>,
    /// The handle picked, and its gizmo.
    picked: Option<(usize, crate::gizmo::Gizmo)>,
    /// A handle moved, once: which and where.
    moved: Option<(usize, DVec3)>,
}

/// How near the pointer must be to pick a handle, points.
const HANDLE_REACH: f32 = 8.0;

impl Canvas {
    /// Creates the canvas. Without a render state nothing is drawn and a
    /// message says so.
    pub fn new(render_state: Option<egui_wgpu::RenderState>) -> Self {
        let full = render_state
            .as_ref()
            .is_some_and(|rs| crate::gpu::full_display(&rs.adapter, &rs.device));
        log::info!("canvas: full display {}", if full { "on" } else { "off" });
        Self {
            full,
            camera: Camera::default(),
            prev_camera: None,
            motion_until: None,
            nav_scale: 0.5,
            style: RenderStyle::default(),
            render_state,
            renderer: None,
            texture: None,
            rect: Rect::NOTHING,
            nav: NavTool::None,
            pie: None,
            pie_requested: None,
            scene: Scene::default(),
            scene_changed: false,
            pick: None,
            building: None,
            revision: 0,
            smooth_angle: werks_render::renderer::DEFAULT_SMOOTH_ANGLE,
            sculpting: Sculpting::default(),
            ppp: 1.0,
            select: None,
            trim: None,
            trim_drag: None,
            polyline: Vec::new(),
            trim_done: None,
            trim_mode: crate::trim::TrimMode::Cut,
            insert: false,
            insert_done: None,
            curve: false,
            curve_drag: None,
            curve_done: None,
            measure: None,
            measurements: Vec::new(),
            measure_pending: None,
            measure_at: u64::MAX,
            measure_active: None,
            kind: Kind::Faces,
            select_mode: Mode::Set,
            circle_diameter: 50.0,
            drag: None,
            ids: None,
            triangle_face: None,
            uploads: 0,
            selection_changed: false,
            selection_done: None,
            move_done: None,
            last_pick: None,
            note: None,
            hover: None,
            hover_triangles: (0, 0),
            triangle_corners: None,
            weight_group: None,
            construct: None,
            zero_weights: werks_render::mesh::ZeroWeights::None,
            sculpt_shown: false,
            history: (SelectHistory::default(), None),
            pivot_pie: None,
            pivot: crate::pivot::PivotPoint::MedianPoint,
            pivot_chosen: None,
            cursor: DVec3::ZERO,
            snap_pie: None,
            results: std::collections::HashMap::new(),
            cage: None,
            active_changed: false,
            others_changed: false,
            drawn: 0,
            result_shown: false,
            handles: None,
        }
    }

    /// The select tool in use, if any.
    pub fn select_tool(&self) -> Option<SelectTool> {
        self.select
    }

    /// Turns select tool `tool` on, or off if it is already on. A
    /// navigation tool, a brush and Mask Expand go off.
    pub fn toggle_select(&mut self, tool: SelectTool) {
        self.cancel_drag();
        if self.select == Some(tool) {
            self.select = None;
        } else {
            self.select = Some(tool);
            self.trim = None;
            self.insert = false;
            self.curve = false;
            self.nav = NavTool::None;
            self.sculpting.brush = None;
            self.sculpting.expand = false;
            self.construct = None;
            self.measure = None;
        }
    }

    /// The Trim tool in use, if any.
    pub fn trim_tool(&self) -> Option<crate::trim::TrimTool> {
        self.trim
    }

    /// Turns Trim tool `tool` on, or off if it is already on. A navigation
    /// tool, a brush, a select tool, a Construct tool and Mask Expand go
    /// off.
    pub fn toggle_trim(&mut self, tool: crate::trim::TrimTool) {
        self.cancel_drag();
        if self.trim == Some(tool) {
            self.trim = None;
            self.insert = false;
            self.curve = false;
        } else {
            self.select = None;
            self.insert = false;
            self.curve = false;
            self.trim = Some(tool);
            self.nav = NavTool::None;
            self.sculpting.brush = None;
            self.sculpting.expand = false;
            self.construct = None;
            self.measure = None;
        }
    }

    /// Whether Insert Mesh is on.
    pub fn insert_on(&self) -> bool {
        self.insert
    }

    /// Turns Insert Mesh on, or off if it is on. A navigation tool, a
    /// brush, a select tool, a Trim tool, a Construct tool and Mask Expand
    /// go off.
    pub fn toggle_insert(&mut self) {
        self.cancel_drag();
        if self.insert {
            self.insert = false;
        } else {
            self.insert = true;
            self.curve = false;
            self.select = None;
            self.trim = None;
            self.nav = NavTool::None;
            self.sculpting.brush = None;
            self.sculpting.expand = false;
            self.construct = None;
            self.measure = None;
        }
    }

    /// Whether Curve Insert is on.
    pub fn curve_on(&self) -> bool {
        self.curve
    }

    /// Turns Curve Insert on, or off if it is on; every other tool goes
    /// off.
    pub fn toggle_curve(&mut self) {
        self.cancel_drag();
        if self.curve {
            self.curve = false;
        } else {
            self.curve = true;
            self.insert = false;
            self.select = None;
            self.trim = None;
            self.nav = NavTool::None;
            self.sculpting.brush = None;
            self.sculpting.expand = false;
            self.construct = None;
            self.measure = None;
        }
    }

    /// A Curve Insert stroke since the shell last asked: the surface's
    /// points and normals along it (empty when it missed the object).
    pub fn take_curve(&mut self) -> Option<Vec<(DVec3, DVec3)>> {
        self.curve_done.take()
    }

    /// An Insert Mesh click since the shell last asked: where, or `None`
    /// when it missed the active object.
    pub fn take_insert(&mut self) -> Option<Option<crate::insert::Placement>> {
        self.insert_done.take()
    }

    /// The measurement tool in use, if any (0.0.49).
    pub fn measure_tool(&self) -> Option<crate::measure::MeasureKind> {
        self.measure
    }

    /// Turns measurement tool `kind` on, or off if it is already on; every
    /// other tool goes off. Measurements already placed stay on the canvas.
    pub fn toggle_measure(&mut self, kind: crate::measure::MeasureKind) {
        self.cancel_drag();
        self.measure_pending = None;
        if self.measure == Some(kind) {
            self.measure = None;
        } else {
            self.measure = Some(kind);
            self.insert = false;
            self.curve = false;
            self.select = None;
            self.trim = None;
            self.nav = NavTool::None;
            self.sculpting.brush = None;
            self.sculpting.expand = false;
            self.construct = None;
        }
    }

    /// The measurements placed, for Operation Inputs: each kind and its
    /// reading in mm (`None` for a Caliper with no far wall).
    pub fn measurements(&self) -> Vec<(crate::measure::MeasureKind, Option<f64>)> {
        self.measurements
            .iter()
            .map(|m| (m.kind(), m.value()))
            .collect()
    }

    /// Clears every measurement placed.
    pub fn clear_measurements(&mut self) {
        self.measurements.clear();
        self.measure_pending = None;
    }

    /// Changes objects other than the active one with `edit` (which
    /// returns whether it changed anything): uploaded again, the active
    /// object's picking kept. Returns whether it changed.
    pub fn edit_others(&mut self, edit: impl FnOnce(&mut Scene) -> bool) -> bool {
        if !edit(&mut self.scene) {
            return false;
        }
        self.scene_changed = true;
        self.revision += 1;
        true
    }

    /// The Trim mode from Operation Inputs (each frame).
    pub fn set_trim_mode(&mut self, mode: crate::trim::TrimMode) {
        self.trim_mode = mode;
    }

    /// A Trim shape finished since the shell last asked.
    pub fn take_trim(&mut self) -> Option<crate::trim::TrimShape> {
        self.trim_done.take()
    }

    /// The Construct tool at work, if any.
    pub fn construct_tool(&self) -> Option<crate::construct::ConstructTool> {
        self.construct.as_ref().map(|c| c.tool)
    }

    /// Turns Construct tool `tool` on, or off if it is already on. A
    /// navigation tool, a brush, a select tool and Mask Expand go off.
    pub fn toggle_construct(
        &mut self,
        tool: crate::construct::ConstructTool,
        values: crate::settings::ConstructValues,
    ) {
        self.cancel_drag();
        if self.construct_tool() == Some(tool) {
            self.construct = None;
        } else {
            self.construct = Some(crate::construct::Construct::new(tool, values));
            self.nav = NavTool::None;
            self.select = None;
            self.trim = None;
            self.insert = false;
            self.curve = false;
            self.sculpting.brush = None;
            self.sculpting.expand = false;
            self.measure = None;
        }
    }

    /// The Construct values from Operation Inputs (each frame).
    pub fn set_construct_values(&mut self, values: crate::settings::ConstructValues) {
        if let Some(c) = &mut self.construct {
            c.values = values;
        }
    }

    /// Asks for the Construct tool's shape (Apply), `invert` doing the
    /// other of Add and Subtract.
    pub fn request_construct(&mut self, invert: bool) {
        if let Some(c) = &mut self.construct {
            c.request(invert);
        }
    }

    /// Whether the Construct tool has a shape gathered.
    pub fn construct_started(&self) -> bool {
        self.construct.as_ref().is_some_and(|c| c.started())
    }

    /// The shape asked for, with whether to invert.
    pub fn take_construct(&mut self) -> Option<(crate::construct::Built, bool)> {
        self.construct.as_mut().and_then(|c| c.take_apply())
    }

    /// The gizmo's view of the canvas.
    fn lens(&self) -> crate::gizmo::Lens {
        crate::gizmo::Lens {
            camera: self.camera,
            rect: self.rect,
        }
    }

    /// What the select tools pick.
    pub fn select_kind(&self) -> Kind {
        self.kind
    }

    /// Makes the select tools pick `kind`, dropping a drag under way. The
    /// shell changes the selection to suit (`selection::switch`).
    pub fn set_select_kind(&mut self, kind: Kind) {
        self.cancel_drag();
        self.kind = kind;
        self.hover = None;
    }

    /// The select tool's mode from Operation Inputs, and Select Circle's
    /// diameter in points.
    pub fn set_select_values(&mut self, mode: Mode, circle_diameter: f32) {
        self.select_mode = mode;
        self.circle_diameter = circle_diameter.max(1.0);
    }

    /// Flips a select tool has finished, once: the shell applies them as one
    /// undo step through [`Self::edit_marks`].
    pub fn take_selection(&mut self) -> Option<Flips> {
        self.selection_done.take()
    }

    /// A Tweak move finished, once: the shell applies it as one undo step.
    pub fn take_move(&mut self) -> Option<werks_mesh::history::Edit> {
        self.move_done.take()
    }

    /// A message for the bottom line, once.
    pub fn take_note(&mut self) -> Option<&'static str> {
        self.note.take()
    }

    /// The active object's points have moved (a Tweak move, or its undo):
    /// upload it again and rebuild picking.
    pub fn geometry_changed(&mut self) {
        self.scene_edited();
    }

    /// Changes object `place`'s selection or groups with `edit`, which
    /// returns whether it changed anything; only those go to the GPU again.
    pub fn edit_marks(&mut self, place: usize, edit: impl FnOnce(&mut RawMesh) -> bool) -> bool {
        let Some(o) = self.scene.objects.get_mut(place) else {
            return false;
        };
        let changed = edit(&mut o.mesh);
        self.selection_changed |= changed;
        changed
    }

    /// Draws the weights of the active object's vertex group `group`, or
    /// none, with Zero Weights `zero`.
    pub fn set_weight_group(
        &mut self,
        group: Option<usize>,
        zero: werks_render::mesh::ZeroWeights,
    ) {
        if self.weight_group != group || self.zero_weights != zero {
            self.weight_group = group;
            self.zero_weights = zero;
            self.selection_changed = true;
        }
        self.style.groups = group.is_some();
    }

    /// Ends a drag under way without selecting; a circle's painting is
    /// taken back.
    fn cancel_drag(&mut self) {
        self.trim_drag = None;
        self.curve_drag = None;
        self.polyline.clear();
        match (
            self.drag.take(),
            self.scene
                .active
                .and_then(|i| self.scene.objects.get_mut(i)),
        ) {
            (Some(Drag::Circle { start, .. }), Some(o)) => {
                start.restore(&mut o.mesh);
                self.selection_changed = true;
            }
            (Some(Drag::Move { points, before, .. }), Some(o)) => {
                for (&p, &q) in points.iter().zip(&before) {
                    o.mesh.set_position(p as usize, q);
                }
                self.scene_changed = true;
            }
            _ => {}
        }
    }

    /// Where the pointer at `pos` meets the plane through `anchor` with
    /// normal `normal`.
    fn on_plane(&self, pos: Pos2, anchor: DVec3, normal: DVec3) -> Option<DVec3> {
        let (o, d) = self.camera.ray(self.ndc(pos), self.aspect());
        let den = d.dot(normal);
        (den.abs() > 1e-12).then(|| o + d * ((anchor - o).dot(normal) / den))
    }

    /// Starts a Tweak drag at `from`: a move when it begins on the
    /// selection of a surface object, else a box joining by `mode`.
    fn start_tweak_drag(&mut self, from: Pos2, mode: Mode) -> Drag {
        let picked = self.pick_at(from);
        let Some(o) = self.scene.active() else {
            return Drag::Box(from, mode);
        };
        let on_selection = picked.is_some_and(|picked| {
            let found = match picked {
                Picked::Face(f) => Found::Faces(vec![f]),
                Picked::Point(v) => Found::Points(vec![v]),
                Picked::Edge(e) => Found::Edges(vec![e]),
            };
            selection::is_selected(&o.mesh, &found)
        });
        if !on_selection {
            return Drag::Box(from, mode);
        }
        if o.volume.is_some() {
            // Moving the surface would leave the field behind.
            self.note = Some("Make It A Surface First: Volume To Surface");
            return Drag::Box(from, mode);
        }
        let points = selection::moving_points(&o.mesh);
        if points.is_empty() {
            return Drag::Box(from, mode);
        }
        let before = points
            .iter()
            .map(|&p| o.mesh.positions()[p as usize])
            .collect();
        let anchor = self.surface_point(from);
        let normal = self.camera.forward();
        Drag::Move {
            anchor,
            normal,
            points,
            before,
        }
    }

    /// Moves a Tweak drag's points with the pointer at `p`, shown live.
    fn move_to(&mut self, p: Pos2) {
        let Some(Drag::Move {
            anchor,
            normal,
            points,
            before,
        }) = &self.drag
        else {
            return;
        };
        let Some(i) = self.scene.active else { return };
        if self.scene.objects[i].mesh.vertex_count() > LIVE_MOVE_LIMIT {
            return;
        }
        let Some(hit) = self.on_plane(p, *anchor, *normal) else {
            return;
        };
        let d = hit - *anchor;
        let moved: Vec<(usize, [f32; 3])> = points
            .iter()
            .zip(before)
            .map(|(&v, q)| {
                (
                    v as usize,
                    [0, 1, 2].map(|k| (f64::from(q[k]) + d[k]) as f32),
                )
            })
            .collect();
        let mesh = &mut self.scene.objects[i].mesh;
        for (v, q) in moved {
            mesh.set_position(v, q);
        }
        self.scene_changed = true;
    }

    /// The path pick: from the last item picked to the one in `found`, the
    /// shortest way, in order. `None` with nothing picked before, a
    /// different kind, or no way between.
    fn path_to(&self, found: &Found) -> Option<Found> {
        let mesh = &self.scene.active()?.mesh;
        match (self.last_pick.as_ref()?, found) {
            (Found::Points(a), Found::Points(b)) => Some(Found::Points(selection::point_path(
                mesh,
                *a.first()?,
                *b.first()?,
            )?)),
            (Found::Edges(a), Found::Edges(b)) => Some(Found::Edges(selection::edge_path(
                mesh,
                *a.first()?,
                *b.first()?,
            )?)),
            (Found::Faces(a), Found::Faces(b)) => Some(Found::Faces(selection::face_path(
                mesh,
                *a.first()?,
                *b.first()?,
            )?)),
            _ => None,
        }
    }

    /// The brush chosen, if any.
    pub fn brush(&self) -> Option<BrushKind> {
        self.sculpting.brush
    }

    /// Chooses brush `kind`, or none; a brush turns the navigation tools
    /// off.
    pub fn set_brush(&mut self, kind: Option<BrushKind>) {
        self.sculpting.brush = kind;
        if kind.is_some() {
            self.nav = NavTool::None;
            self.sculpting.expand = false;
            self.cancel_drag();
            self.select = None;
            self.trim = None;
            self.insert = false;
            self.curve = false;
            self.construct = None;
            self.measure = None;
        }
    }

    /// Whether Mask Expand is chosen.
    pub fn expand_on(&self) -> bool {
        self.sculpting.expand
    }

    /// Chooses Mask Expand, or puts it down; it puts the brush down.
    pub fn set_expand(&mut self, on: bool) {
        self.sculpting.expand = on;
        if on {
            self.cancel_drag();
            self.select = None;
            self.trim = None;
            self.insert = false;
            self.curve = false;
            self.sculpting.brush = None;
            self.nav = NavTool::None;
            self.construct = None;
            self.measure = None;
        }
    }

    /// Keeps the active object ready to sculpt though no tool is chosen.
    pub fn set_ready(&mut self, ready: bool) {
        self.sculpting.ready = ready;
    }

    /// Whether the active object is ready to sculpt (mask operations work).
    pub fn sculpt_ready(&self) -> bool {
        self.sculpting.session_id().is_some()
    }

    /// Applies a mask operation, as one undo step. Returns whether it did.
    pub fn mask_op(&mut self, op: crate::sculpt::MaskOp) -> bool {
        let toward = -self.camera.forward();
        let done = self.sculpting.mask_op(&mut self.scene, op, toward);
        if done {
            self.revision += 1;
        }
        done
    }

    /// The brushes' and pen's settings, each frame.
    pub fn set_sculpt_setup(&mut self, setup: Setup) {
        self.sculpting.setup = setup;
    }

    /// Pen samples for strokes (window physical pixels, pressure curved).
    pub fn take_pen(&mut self, samples: Vec<werks_input::Sample>) {
        self.sculpting.take_pen(samples);
    }

    /// The sculpting session under way, by id.
    pub fn sculpt_session(&self) -> Option<u64> {
        self.sculpting.session_id()
    }

    /// Strokes kept since the last call, by session.
    pub fn take_new_steps(&mut self) -> Vec<u64> {
        self.sculpting.take_new_steps()
    }

    /// A brush setting changed on the canvas (F, Shift + F).
    pub fn take_changed_brush(&mut self) -> Option<(BrushKind, BrushSettings)> {
        self.sculpting.take_changed_brush()
    }

    /// Whether dynamic topology is on but the object sculpted is not all
    /// triangles.
    pub fn needs_triangles(&self) -> bool {
        self.sculpting.needs_triangles()
    }

    /// Whether a stroke is under way.
    pub fn stroking(&self) -> bool {
        self.sculpting.stroking()
    }

    /// Volume strokes kept since the last call: the object and its bricks.
    pub fn take_new_volume_steps(&mut self) -> Vec<(usize, werks_volume::grid::BrickEdit)> {
        self.sculpting.take_new_volume_steps()
    }

    /// Takes Surface To Volume's grid and surface for the object at
    /// `place`, for a volume brush.
    pub fn offer_volume(
        &mut self,
        place: usize,
        grid: werks_volume::grid::Grid,
        surface: werks_volume::extract::Surface,
    ) {
        self.sculpting
            .offer_volume(place, &self.scene, grid, surface);
    }

    /// Takes a volume stroke back (`undo`) or does it again on the object
    /// at `place`. Returns whether it did.
    pub fn volume_step(
        &mut self,
        place: usize,
        edit: &werks_volume::grid::BrickEdit,
        undo: bool,
    ) -> bool {
        match self
            .sculpting
            .volume_step(&mut self.scene, place, edit, undo)
        {
            Some(true) => {
                self.revision += 1;
                true
            }
            Some(false) => {
                self.scene_edited();
                true
            }
            None => false,
        }
    }

    /// Edits the field of the volume object at `place` with `edit` (a
    /// Construct tool). The undo step; `None` with no volume object there.
    pub fn volume_edit(
        &mut self,
        place: usize,
        edit: impl FnOnce(&mut werks_volume::grid::Grid) -> werks_volume::grid::BrickEdit,
    ) -> Option<werks_volume::grid::BrickEdit> {
        let (e, live) = self.sculpting.volume_edit(&mut self.scene, place, edit)?;
        if live {
            self.revision += 1;
        } else {
            self.scene_edited();
        }
        Some(e)
    }

    /// Takes back the last stroke. Returns whether there was one.
    pub fn undo_stroke(&mut self) -> bool {
        let done = self.sculpting.undo(&mut self.scene);
        if done {
            self.revision += 1;
        }
        done
    }

    /// Does the last stroke taken back again.
    pub fn redo_stroke(&mut self) -> bool {
        let done = self.sculpting.redo(&mut self.scene);
        if done {
            self.revision += 1;
        }
        done
    }

    /// Ends the sculpting session, if any: the raw mesh is drawn again.
    pub fn end_sculpt(&mut self) {
        if self.sculpting.end() {
            self.scene_edited();
        }
    }

    /// The canvas as the brush engine sees it.
    fn view(&self) -> CanvasView {
        let reach = self.camera.distance * 1e4 + 1e4;
        CanvasView::new(self.camera, self.rect, self.ppp, reach)
    }

    /// The navigation tool in use.
    pub fn nav_tool(&self) -> NavTool {
        self.nav
    }

    /// Turns navigation tool `tool` on, or off if it is already on.
    pub fn toggle_nav(&mut self, tool: NavTool) {
        self.nav = if self.nav == tool {
            NavTool::None
        } else {
            tool
        };
        if self.nav != NavTool::None {
            self.cancel_drag();
            self.select = None;
            self.trim = None;
            self.insert = false;
            self.curve = false;
            self.measure = None;
        }
    }

    /// Shows `scene` on the canvas: framed in the view, or with the view
    /// back at its start when nothing is shown.
    pub fn set_scene(&mut self, scene: Scene) {
        self.drag = None;
        self.sculpting.end();
        self.scene = scene;
        self.results.clear();
        self.cage = None;
        self.history = (SelectHistory::default(), None);
        self.snap_pie = None;
        self.pivot_pie = None;
        self.cursor = DVec3::ZERO;
        self.measurements.clear();
        self.measure_pending = None;
        self.measure_active = self.scene.active;
        self.scene_edited();
        if self.shown_bounds().is_some() {
            self.zoom_extents();
        } else {
            self.camera = Camera::default();
            self.pie = None;
        }
    }

    /// Changes the scene with `edit`, which returns whether it changed
    /// anything; if so the objects are uploaded again and picking rebuilt,
    /// the view kept. Returns whether it changed.
    pub fn edit_scene(&mut self, edit: impl FnOnce(&mut Scene) -> bool) -> bool {
        self.cancel_drag();
        if !edit(&mut self.scene) {
            return false;
        }
        self.scene_edited();
        true
    }

    /// After any change to the scene: upload it again, rebuild picking.
    fn scene_edited(&mut self) {
        self.scene_changed = true;
        self.revision += 1;
        self.pick = None;
        self.building = self.edit_mesh().map(build_pick);
    }

    /// Counts changes to the scene (set or edited).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Frames every shown object, keeping the view's direction.
    pub fn frame_shown(&mut self) {
        self.zoom_extents();
    }

    /// The scene.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Sets the scene's profiles, default and each object's own; returns
    /// them as they were. Nothing is drawn differently, so nothing is sent
    /// again (0.0.27).
    pub fn swap_profiles(
        &mut self,
        state: werks_mesh::scene::ProfileState,
    ) -> werks_mesh::scene::ProfileState {
        self.scene.set_profile_state(state)
    }

    /// Puts object `place`'s origin at `at`, mm; returns where it was.
    /// Nothing is sent to the GPU again: only the dot moves (0.0.30).
    pub fn swap_origin(&mut self, place: usize, at: [f64; 3]) -> Option<[f64; 3]> {
        let o = self.scene.objects.get_mut(place)?;
        Some(std::mem::replace(&mut o.origin, at))
    }

    /// The active object's mesh, if any.
    pub fn active_mesh(&self) -> Option<&RawMesh> {
        self.scene.active().map(|o| &o.mesh)
    }

    /// The active object's mesh as the select tools see it: its edit cage
    /// when it has one, else its own mesh.
    fn edit_mesh(&self) -> Option<&RawMesh> {
        edit_mesh_of(&self.scene, &self.cage)
    }

    /// Object `place` as drawn: its stack's result, else its own mesh.
    pub fn drawn_mesh(&self, place: usize) -> Option<&RawMesh> {
        match self.results.get(&place) {
            Some(r) => Some(r.as_ref()),
            None => self.scene.objects.get(place).map(|o| &o.mesh),
        }
    }

    /// Counts changes to what is drawn: the scene's revision and results
    /// arriving.
    pub fn drawn_revision(&self) -> (u64, u64) {
        (self.revision, self.drawn)
    }

    /// Shows `result` as object `place`'s stack result, or its own mesh
    /// with `None` (0.0.39).
    pub fn set_result(&mut self, place: usize, result: Option<std::sync::Arc<RawMesh>>) {
        let changed = match &result {
            Some(r) => self
                .results
                .insert(place, r.clone())
                .is_none_or(|old| !std::sync::Arc::ptr_eq(&old, r)),
            None => self.results.remove(&place).is_some(),
        };
        if changed {
            self.drawn += 1;
            if self.scene.active == Some(place) {
                self.active_changed = true;
            } else {
                self.others_changed = true;
            }
        }
    }

    /// Forgets the stack results of places from `n` on (objects gone).
    pub fn drop_results_from(&mut self, n: usize) {
        let before = self.results.len();
        self.results.retain(|&p, _| p < n);
        if self.results.len() != before {
            self.drawn += 1;
            self.others_changed = true;
            self.active_changed = true;
        }
        if self.cage.as_ref().is_some_and(|(p, _)| *p >= n) {
            self.cage = None;
        }
    }

    /// Whether object `place` shows a stack result.
    pub fn has_result(&self, place: usize) -> bool {
        self.results.contains_key(&place)
    }

    /// Sets the active object's edit cage (`place`, its mesh with its
    /// points moved), or none; picking follows it.
    pub fn set_cage(&mut self, cage: Option<(usize, std::sync::Arc<RawMesh>)>) {
        let same = match (&self.cage, &cage) {
            (None, None) => true,
            (Some((a, x)), Some((b, y))) => a == b && std::sync::Arc::ptr_eq(x, y),
            _ => false,
        };
        if same {
            return;
        }
        self.cage = cage;
        self.active_changed = true;
        self.pick = None;
        self.building = self.edit_mesh().map(build_pick);
    }

    /// Changes object `place`'s modifier stack with `edit`, which returns
    /// whether it changed anything; nothing is sent to the GPU until the
    /// stack's result arrives. Returns whether it changed.
    pub fn edit_stack(
        &mut self,
        place: usize,
        edit: impl FnOnce(&mut Vec<werks_mesh::modifier::Modifier>) -> bool,
    ) -> bool {
        let Some(o) = self.scene.objects.get_mut(place) else {
            return false;
        };
        let cutters = |s: &[werks_mesh::modifier::Modifier]| -> Vec<(bool, Vec<String>)> {
            s.iter()
                .map(|m| (m.canvas, m.values.cutters().to_vec()))
                .collect()
        };
        let before = cutters(&o.modifiers);
        if !edit(&mut o.modifiers) {
            return false;
        }
        self.revision += 1;
        // A cutter checked or cleared changes how others are drawn (0.0.40).
        if cutters(&o.modifiers) != before {
            self.others_changed = true;
        }
        true
    }

    /// The object being sculpted, and its mesh as the stroke under way has
    /// it, for its stack to follow live; `None` with no stroke.
    pub fn live_mesh(&self) -> Option<(usize, RawMesh)> {
        if !self.sculpting.stroking() {
            return None;
        }
        self.sculpting.live_mesh(&self.scene)
    }

    /// Shows the handles of modifier `index` of object `place` at
    /// `points`, joined by `links`, or none (0.0.42). The pick is kept
    /// while it is the same modifier; a handle being dragged is left as the
    /// gizmo has it.
    pub fn set_handles(&mut self, handles: Option<(usize, usize, werks_mesh::modifier::Handles)>) {
        let Some((place, index, (points, links))) = handles else {
            self.handles = None;
            return;
        };
        let points: Vec<DVec3> = points.into_iter().map(DVec3::from_array).collect();
        match &mut self.handles {
            Some(h) if h.place == place && h.index == index => {
                let dragging = h.picked.as_ref().is_some_and(|(_, g)| g.dragging());
                if !dragging {
                    if let Some((i, g)) = &mut h.picked {
                        match points.get(*i) {
                            Some(p) => g.centre = *p,
                            None => h.picked = None,
                        }
                    }
                    h.points = points;
                    h.links = links;
                }
            }
            _ => {
                self.handles = Some(Handles {
                    place,
                    index,
                    points,
                    links,
                    picked: None,
                    moved: None,
                });
            }
        }
    }

    /// The handle picked, if any.
    pub fn picked_handle(&self) -> Option<usize> {
        self.handles.as_ref()?.picked.as_ref().map(|(i, _)| *i)
    }

    /// A handle moved since last asked: the object, the modifier, the
    /// handle and its place, mm.
    pub fn take_handle_move(&mut self) -> Option<(usize, usize, usize, [f64; 3])> {
        let h = self.handles.as_mut()?;
        let (i, at) = h.moved.take()?;
        Some((h.place, h.index, i, at.to_array()))
    }

    /// Picks and drags handles with the left button; returns whether it
    /// took the pointer.
    fn handles_input(&mut self, ui: &Ui, response: &egui::Response) -> bool {
        let lens = self.lens();
        let Some(h) = &mut self.handles else {
            return false;
        };
        if let Some((i, g)) = &mut h.picked {
            let before = g.centre;
            let used = g.input(ui, response, &lens);
            if g.centre != before {
                h.moved = Some((*i, g.centre));
            }
            if used {
                return true;
            }
        }
        if response.clicked_by(egui::PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            let near = h
                .points
                .iter()
                .enumerate()
                .filter_map(|(k, &q)| lens.screen_of(q).map(|s| (k, (s - p).length())))
                .filter(|&(_, d)| d < HANDLE_REACH)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, _)) = near {
                h.picked = Some((k, crate::gizmo::Gizmo::mover(h.points[k])));
                return true;
            }
        }
        false
    }

    /// Draws the handles: lines, dots, the picked one's gizmo.
    fn draw_handles(&self, ui: &Ui) {
        let Some(h) = &self.handles else {
            return;
        };
        let lens = self.lens();
        let painter = ui.painter_at(self.rect);
        let line = Stroke::new(1.2, Color32::from_rgb(255, 160, 40));
        for &[a, b] in &h.links {
            if let (Some(p), Some(q)) = (
                h.points.get(a).and_then(|&x| lens.screen_of(x)),
                h.points.get(b).and_then(|&x| lens.screen_of(x)),
            ) {
                painter.line_segment([p, q], line);
            }
        }
        let picked = h.picked.as_ref().map(|(i, _)| *i);
        for (k, &q) in h.points.iter().enumerate() {
            if let Some(s) = lens.screen_of(q) {
                let fill = if picked == Some(k) {
                    Color32::from_rgb(255, 205, 40)
                } else {
                    Color32::from_gray(245)
                };
                painter.circle_filled(s, 4.5, fill);
                painter.circle_stroke(s, 4.5, Stroke::new(1.0, Color32::from_gray(30)));
            }
        }
        if let Some((_, g)) = &h.picked {
            g.draw(&painter, &lens);
        }
    }

    /// The object being sculpted, if any.
    pub fn sculpt_object(&self) -> Option<usize> {
        self.sculpting.object()
    }

    /// The box round every shown object, if any shows.
    fn shown_bounds(&self) -> Option<(DVec3, DVec3)> {
        let v = |p: [f32; 3]| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
        self.scene
            .objects
            .iter()
            .filter(|o| o.visible)
            .filter_map(|o| o.mesh.bounds())
            .map(|(lo, hi)| (v(lo), v(hi)))
            .reduce(|(a, b), (c, d)| (a.min(c), b.max(d)))
    }

    /// Frames every shown object; does nothing with none.
    fn zoom_extents(&mut self) {
        let Some(bounds) = self.shown_bounds() else {
            return;
        };
        let aspect = if self.rect.is_positive() {
            self.aspect()
        } else {
            1.5
        };
        self.camera.zoom_extents(bounds, aspect);
    }

    /// The display switch's choices.
    pub fn set_display(&mut self, mode: DisplayMode, shading: Shading, xray: bool) {
        self.style.mode = match mode {
            DisplayMode::Wireframe => DrawMode::Wireframe,
            DisplayMode::Solid => DrawMode::Solid,
            DisplayMode::SolidEdges => DrawMode::SolidEdges,
        };
        self.style.shade = match shading {
            Shading::Flat => Shade::Flat,
            Shading::Smooth => Shade::Smooth,
            Shading::Matcap => Shade::Matcap,
        };
        self.style.xray = xray;
    }

    /// Whether more than Solid and Flat can be shown: the GPU allows it, and
    /// the shown mesh fits its buffers.
    pub fn full_display(&self) -> bool {
        match &self.renderer {
            Some(r) => r.full_display(),
            None => self.full,
        }
    }

    /// View → Smooth Angle, degrees; the meshes go up again when it
    /// changes.
    pub fn set_smooth_angle(&mut self, degrees: f32) {
        self.smooth_angle = degrees;
    }

    /// The render fraction used while navigating (M12 adaptive canvas
    /// quality); 1.0 turns it off. Taken from the performance preferences.
    pub fn set_nav_scale(&mut self, factor: f32) {
        self.nav_scale = factor.clamp(0.1, 1.0);
    }

    /// Shows or hides the axes (View → Show Axes).
    pub fn set_show_axes(&mut self, show: bool) {
        self.style.show_axes = show;
    }

    /// Export Canvas Image (SD-SW-008): the scene rendered afresh at
    /// `size` through the camera as it is, with `background` and, if
    /// `overlays`, the selection, hover and sculpt mask; sRGB RGBA rows and
    /// the size in pixels, or why not. What the interface paints over the
    /// canvas (the 3D cursor, the gizmo, the brush, hints) is never in it.
    pub fn export_image(
        &mut self,
        size: werks_render::export::Size,
        background: werks_render::export::Background,
        overlays: bool,
    ) -> Result<(Vec<u8>, u32, u32), String> {
        let (Some(rs), Some(renderer)) = (self.render_state.as_ref(), self.renderer.as_mut())
        else {
            return Err("No GPU Renderer".into());
        };
        let canvas = (
            (self.rect.width() * self.ppp).round().max(1.0) as u32,
            (self.rect.height() * self.ppp).round().max(1.0) as u32,
        );
        let max = rs.device.limits().max_texture_dimension_2d;
        let (w, h) = size.pixels(canvas, max)?;
        let mut style = self.style;
        style.background = background.clear(style.background);
        style.overlays = overlays;
        // Points and wire keep their look at the larger size.
        style.point_size *= w as f32 / canvas.0 as f32;
        let rgba = renderer
            .read_image(&rs.device, &rs.queue, &self.camera, &style, w, h)
            .ok_or_else(|| "The Image Could Not Be Read From The GPU".to_owned())?;
        Ok((rgba, w, h))
    }

    /// Asks for the view pie, at the canvas centre.
    pub fn open_pie(&mut self) {
        self.pie_requested = Some(false);
    }

    /// Opens the view pie at the cursor (the canvas centre if the cursor is
    /// off the canvas), or closes it if open.
    pub fn toggle_pie_at_cursor(&mut self) {
        if self.pie.is_some() {
            self.pie = None;
        } else {
            self.pie_requested = Some(true);
        }
    }

    /// The camera's projection.
    pub fn projection(&self) -> Projection {
        self.camera.projection
    }

    /// Switches between perspective and parallel projection.
    pub fn toggle_projection(&mut self) {
        self.camera.toggle_projection();
    }

    /// The hint for the status line: how to use what is active, without
    /// naming it.
    pub fn hint(&self) -> &'static str {
        if self.pie.is_some() || self.pie_requested.is_some() {
            return "Move Toward A View And Click · Esc Closes";
        }
        if self.pivot_pie.is_some() {
            return "Pivot Point: Release . Over A Choice, Or Click One · Esc Closes";
        }
        if self.snap_pie.is_some() {
            return "3D Cursor: Release S Over A Choice, Or Click One · Esc Closes";
        }
        if let Some(tool) = self.select {
            return tool.hint();
        }
        if let Some(tool) = self.trim
            && self.nav == NavTool::None
        {
            if self.scene.active.is_none() {
                return "No Active Object To Trim";
            }
            return tool.hint(self.trim_mode, !self.polyline.is_empty());
        }
        if self.insert && self.nav == NavTool::None {
            if self.scene.active.is_none() {
                return "No Active Object To Insert On";
            }
            return "Click On The Active Object: Inserts The Part As A New Object · Scale, Turn And Offset In Operation Inputs";
        }
        if self.curve && self.nav == NavTool::None {
            if self.scene.active.is_none() {
                return "No Active Object To Draw On";
            }
            return "Drag Along The Active Object: Lays A Tube, Beads Or Links · Values In Operation Inputs · Esc Stops";
        }
        if let Some(kind) = self.measure
            && self.nav == NavTool::None
        {
            if self.scene.active.is_none() {
                return "No Active Object To Measure";
            }
            return kind.hint(self.measure_pending.is_some());
        }
        if let Some(c) = &self.construct
            && self.nav == NavTool::None
        {
            return c.tool.hint(c.started());
        }
        if self.sculpting.expand && self.nav == NavTool::None {
            if self.sculpting.preparing() {
                return "Getting Ready To Sculpt…";
            }
            return "Press On The Surface And Drag Out To Grow The Mask · Ctrl Clears · Esc Puts It Back";
        }
        if self.sculpting.brush.is_some() && self.nav == NavTool::None {
            if self.sculpting.adjusting() {
                return "Move To Set · Click Keeps · Esc Or Right Click Puts Back";
            }
            if self.sculpting.preparing() {
                return "Getting Ready To Sculpt…";
            }
            if self.scene.active.is_none() {
                return "No Active Object To Sculpt";
            }
            let kind = self.sculpting.brush.unwrap_or(BrushKind::Draw);
            let setup = &self.sculpting.setup;
            if kind == BrushKind::SceneProject
                && crate::sculpt::project_places(&self.scene, setup).is_empty()
            {
                return "Scene Project: No Shown Target · Show Another Object Or Check One In Operation Inputs";
            }
            if setup.wrap.on
                && !kind.is_volume()
                && !kind.paints_mask()
                && crate::sculpt::wrap_place(&self.scene, setup).is_none()
            {
                return "Shrinkwrap Mode: Choose A Shown Target In Operation Inputs · Strokes Run Unwrapped";
            }
            if kind == BrushKind::SceneProject {
                return "Drag On The Surface Pulls It Onto The Targets · F Radius · Shift + F Strength";
            }
            return "Drag On The Surface Sculpts · Ctrl Inverts · Shift Smooths · F Radius · Shift + F Strength";
        }
        match self.nav {
            NavTool::Orbit | NavTool::Pan => "Drag With The Left Button · Esc Stops",
            NavTool::Zoom => "Drag Up Or Down With The Left Button · Esc Stops",
            NavTool::None => {
                "Middle Drag Orbits · Middle + Right Or Shift + Middle Drag Pans · Wheel Zooms · Shift + Wheel Orbits · Ctrl + Wheel Pans · Shift + Right-Click Places The 3D Cursor"
            }
        }
    }

    /// The Pivot Point in use.
    pub fn set_pivot(&mut self, pivot: crate::pivot::PivotPoint) {
        self.pivot = pivot;
    }

    /// A Pivot Point chosen in the `.` pie, once.
    pub fn take_pivot_choice(&mut self) -> Option<crate::pivot::PivotPoint> {
        self.pivot_chosen.take()
    }

    /// The active element of the active object, if any: the last item of
    /// the select history still selected.
    pub fn active_element(&self) -> Option<Element> {
        let (history, owner) = &self.history;
        let place = self.scene.active?;
        if *owner != Some(place) {
            return None;
        }
        let mesh = &self.scene.objects.get(place)?.mesh;
        history.active(mesh).filter(|e| match *e {
            Element::Point(v) => (v as usize) < mesh.vertex_count(),
            Element::Edge([a, b]) => (a.max(b) as usize) < mesh.vertex_count(),
            Element::Face(f) => (f as usize) < mesh.face_count(),
        })
    }

    /// The 3D cursor, mm.
    pub fn cursor(&self) -> [f64; 3] {
        self.cursor.to_array()
    }

    /// Puts the 3D cursor at `at`, mm.
    pub fn set_cursor(&mut self, at: [f64; 3]) {
        self.cursor = DVec3::from(at);
    }

    /// What Transform turns about, for the Pivot Point in use: the active
    /// element's centre falls back to the median with none.
    pub fn transform_pivot(&self) -> werks_mesh::transform::Pivot {
        use crate::pivot::PivotPoint;
        use werks_mesh::transform::Pivot;
        match self.pivot {
            PivotPoint::MedianPoint => Pivot::Median,
            PivotPoint::BoundingBoxCenter => Pivot::BoundingBox,
            PivotPoint::Cursor => Pivot::At(self.cursor.to_array()),
            PivotPoint::IndividualOrigins => Pivot::Individual,
            PivotPoint::ActiveElement => self
                .active_centre()
                .map_or(Pivot::Median, |c| Pivot::At(c.to_array())),
        }
    }

    /// The active element's centre, mm.
    fn active_centre(&self) -> Option<DVec3> {
        let e = self.active_element()?;
        e.centre(&self.scene.active()?.mesh).map(DVec3::from)
    }

    /// What the Construct gizmo turns and sizes about: the cursor, or the
    /// active element's centre; `None` for its own centre.
    fn gizmo_pivot(&self) -> Option<DVec3> {
        use crate::pivot::PivotPoint;
        match self.pivot {
            PivotPoint::Cursor => Some(self.cursor),
            PivotPoint::ActiveElement => self.active_centre(),
            _ => None,
        }
    }

    /// Whether snap item `s` can run now: a selection for those that use
    /// it, an active element for those that go to it.
    pub fn can_snap(&self, s: crate::pivot::Snap) -> bool {
        use crate::pivot::Snap;
        let Some(mesh) = self.active_mesh() else {
            return s == Snap::CursorToWorldOrigin;
        };
        let selected = || !selection::moving_points(mesh).is_empty();
        match s {
            Snap::CursorToWorldOrigin => true,
            Snap::CursorToActive => self.active_element().is_some(),
            Snap::SelectionToActive => self.active_element().is_some() && selected(),
            Snap::CursorToSelected | Snap::SelectionToCursor | Snap::SelectionToCursorKeep => {
                selected()
            }
        }
    }

    /// Runs snap item `s`. The cursor moves at once; a move of the
    /// selection is handed over as a Tweak move is ([`Self::take_move`]),
    /// refused on a volume object.
    pub fn snap(&mut self, s: crate::pivot::Snap) {
        use crate::pivot::{PivotPoint, Snap};
        if !self.can_snap(s) {
            self.note = Some(match s {
                Snap::CursorToActive | Snap::SelectionToActive
                    if self.scene.active.is_some() && self.active_element().is_none() =>
                {
                    "There Is No Active Element"
                }
                _ => "Nothing Is Selected",
            });
            return;
        }
        if s == Snap::CursorToWorldOrigin {
            self.cursor = DVec3::ZERO;
            return;
        }
        let moves = matches!(
            s,
            Snap::SelectionToCursor | Snap::SelectionToCursorKeep | Snap::SelectionToActive
        );
        if moves && self.scene.active().is_some_and(|o| o.volume.is_some()) {
            self.note = Some("Make It A Surface First: Volume To Surface");
            return;
        }
        let active = self.active_centre();
        let Some(mesh) = self.active_mesh() else {
            return;
        };
        let points = selection::moving_points(mesh);
        let centre = if self.pivot == PivotPoint::BoundingBoxCenter {
            selection::box_centre(mesh, &points)
        } else {
            selection::median(mesh, &points)
        };
        let edit = match s {
            Snap::CursorToSelected => {
                if let Some(c) = centre {
                    self.cursor = DVec3::from(c);
                }
                None
            }
            Snap::CursorToActive => {
                if let Some(a) = active {
                    self.cursor = a;
                }
                None
            }
            Snap::SelectionToCursor => Some(selection::gather_edit(
                mesh,
                &points,
                self.cursor.to_array(),
            )),
            Snap::SelectionToActive => {
                active.map(|a| selection::gather_edit(mesh, &points, a.to_array()))
            }
            Snap::SelectionToCursorKeep => selection::median(mesh, &points).map(|m| {
                let d = self.cursor - DVec3::from(m);
                selection::move_edit(mesh, &points, d.to_array())
            }),
            Snap::CursorToWorldOrigin => None,
        };
        self.move_done = edit.filter(|e| !e.is_empty());
    }

    /// Shift + right-click: the 3D cursor onto the surface under `pos`, or
    /// on empty canvas in the plane through the cursor facing the view
    /// (Blender's).
    fn place_cursor(&mut self, pos: Pos2) {
        let (ndc, aspect) = (self.ndc(pos), self.aspect());
        let at = self.surface_hit(ndc, aspect).or_else(|| {
            let normal = self.camera.ray(DVec2::ZERO, aspect).1;
            self.on_plane(pos, self.cursor, normal)
        });
        if let Some(at) = at {
            self.cursor = at;
        }
    }

    /// Where `q` (mm) shows on the canvas, points; `None` behind the eye.
    fn project(&self, q: DVec3) -> Option<Pos2> {
        self.lens().screen_of(q)
    }

    /// Lays out the canvas over the whole of `ui` and handles its input.
    pub fn ui(&mut self, ui: &mut Ui, keymap: &Keymap) {
        let rect = ui.max_rect();
        self.rect = rect;
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        self.ppp = ui.ctx().pixels_per_point();
        if let Some(built) = self.building.as_ref().and_then(|r| r.try_recv().ok()) {
            self.pick = Some(built);
            self.building = None;
        }
        if self.sculpting.settle(&self.scene, ui.ctx()) {
            self.scene_edited();
        }
        // The Pivot Point pie and the 3D cursor's snap pie, as the active
        // keymap binds them (0.0.68, M13); never while a value is being typed
        // or a pie is open. Matched most-specific-first so a bound modifier
        // wins (keymap `ordered`).
        if !ui.ctx().egui_wants_keyboard_input()
            && self.pie.is_none()
            && self.pivot_pie.is_none()
            && self.snap_pie.is_none()
        {
            let at = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|p| rect.contains(*p))
                .unwrap_or_else(|| rect.center());
            for (action, chord) in keymap.ordered() {
                match action {
                    Action::PivotPie
                        if ui.input_mut(|i| i.consume_key(chord.modifiers, chord.key)) =>
                    {
                        self.pivot_pie = Some(at);
                        break;
                    }
                    Action::SnapPie
                        if ui.input_mut(|i| i.consume_key(chord.modifiers, chord.key)) =>
                    {
                        self.snap_pie = Some(at);
                        break;
                    }
                    _ => {}
                }
            }
        }
        let pivot = self.gizmo_pivot();
        if let Some(c) = &mut self.construct {
            c.set_pivot(pivot);
        }
        if !self.snap_pie_input(ui) && !self.pivot_pie_input(ui) && !self.pie_input(ui) {
            if self.nav == NavTool::None
                && (self.sculpting.brush.is_some() || self.sculpting.expand)
            {
                let view = self.view();
                if self
                    .sculpting
                    .input(ui, &response, &view, &mut self.scene, keymap)
                {
                    self.revision += 1;
                }
            }
            let mut used = false;
            // A modifier's handles, with no tool on (0.0.42).
            if self.nav == NavTool::None
                && self.construct.is_none()
                && self.select.is_none()
                && self.trim.is_none()
                && !self.insert
                && !self.curve
                && self.sculpting.brush.is_none()
                && !self.sculpting.expand
            {
                used = self.handles_input(ui, &response);
            }
            if !used
                && self.nav == NavTool::None
                && let Some(mut c) = self.construct.take()
            {
                self.place_split_plane(&mut c);
                let lens = self.lens();
                let surface = |p: Pos2| self.surface_point(p);
                used = c.input(ui, &response, &lens, &surface);
                self.construct = Some(c);
            }
            if !used {
                self.handle_input(ui, &response);
            } else if response.hovered() {
                // The wheel still zooms over a Construct tool.
                let scroll = f64::from(ui.input(|i| i.smooth_scroll_delta.y));
                if scroll != 0.0
                    && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                {
                    self.zoom_at(pos, (-scroll * WHEEL_ZOOM).exp());
                }
            }
            self.select_input(ui, &response);
            self.trim_input(ui, &response);
            self.insert_input(ui, &response);
            self.curve_input(ui, &response);
            self.measure_input(ui, &response);
        }
        self.sync_measurements();
        self.draw(ui, rect);
        self.draw_curve(ui);
        self.draw_select(ui, &response);
        self.draw_trim(ui);
        self.draw_measurements(ui);
        if let Some(c) = &self.construct {
            c.draw(&ui.painter_at(rect), &self.lens());
        }
        self.draw_handles(ui);
        if self.nav == NavTool::None && self.pie.is_none() {
            let view = self.view();
            self.sculpting.draw_cursor(ui, &view);
        }
        self.draw_active(ui);
        self.draw_origin_and_cursor(ui);
        self.draw_pie(ui);
        self.draw_pivot_pie(ui);
        self.draw_snap_pie(ui);
    }

    /// Drives the Pivot Point pie: release `.` over a choice, or click one;
    /// Esc closes. Returns `true` while it is open.
    fn pivot_pie_input(&mut self, ui: &Ui) -> bool {
        let Some(centre) = self.pivot_pie else {
            return false;
        };
        let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(centre);
        let choice = pie_choice(centre, cursor).and_then(crate::pivot::PivotPoint::at_sector);
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.pivot_pie = None;
        } else if ui.input(|i| i.pointer.primary_clicked())
            || (released(ui, Key::Period) && choice.is_some())
        {
            self.pivot_pie = None;
            self.pivot_chosen = choice;
        }
        true
    }

    /// Drives the snap pie: release S over a choice, or click one; Esc
    /// closes. Returns `true` while it is open.
    fn snap_pie_input(&mut self, ui: &Ui) -> bool {
        let Some(centre) = self.snap_pie else {
            return false;
        };
        let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(centre);
        let choice = pie_choice(centre, cursor).and_then(crate::pivot::Snap::at_sector);
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.snap_pie = None;
        } else if ui.input(|i| i.pointer.primary_clicked())
            || (released(ui, Key::S) && choice.is_some())
        {
            self.snap_pie = None;
            if let Some(s) = choice {
                self.snap(s);
            }
        }
        true
    }

    /// Draws the Pivot Point pie, the current choice ringed.
    fn draw_pivot_pie(&self, ui: &Ui) {
        let Some(centre) = self.pivot_pie else { return };
        let painter = ui.painter();
        let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(centre);
        let choice = pie_choice(centre, cursor).and_then(crate::pivot::PivotPoint::at_sector);
        painter.circle_stroke(centre, PIE_DEAD, Stroke::new(1.0, Color32::from_gray(120)));
        let font = egui::FontId::proportional(14.0);
        for p in crate::pivot::PivotPoint::ALL {
            let a = (p.sector() as f32 * 45.0).to_radians();
            let at = centre + egui::vec2(a.cos(), -a.sin()) * PIE_RADIUS;
            let galley = painter.layout_no_wrap(p.label().to_owned(), font.clone(), Color32::BLACK);
            let box_rect =
                Rect::from_center_size(at, galley.size() + egui::vec2(18.0 + 22.0, 10.0));
            let selected = choice == Some(p);
            let fill = if selected {
                PIE_HIGHLIGHT
            } else {
                Color32::from_gray(248)
            };
            let text = if selected {
                Color32::WHITE
            } else {
                Color32::BLACK
            };
            painter.rect_filled(box_rect, 6.0, fill);
            let ring = if p == self.pivot {
                Stroke::new(2.0, PIE_HIGHLIGHT)
            } else {
                Stroke::new(1.0, Color32::from_gray(110))
            };
            painter.rect_stroke(box_rect, 6.0, ring, egui::StrokeKind::Inside);
            let icon =
                Rect::from_center_size(pos2(box_rect.left() + 14.0, at.y), egui::vec2(16.0, 16.0));
            crate::icons::paint(painter, icon, p.label(), text);
            painter.text(
                pos2(at.x + 11.0, at.y),
                egui::Align2::CENTER_CENTER,
                p.label(),
                font.clone(),
                text,
            );
        }
        if let Some(p) = choice {
            let a = (p.sector() as f32 * 45.0).to_radians();
            painter.line_segment(
                [
                    centre,
                    centre + egui::vec2(a.cos(), -a.sin()) * (PIE_RADIUS - 30.0),
                ],
                Stroke::new(2.0, PIE_HIGHLIGHT),
            );
        }
    }

    /// Draws the snap pie; what cannot run now is faded.
    fn draw_snap_pie(&self, ui: &Ui) {
        let Some(centre) = self.snap_pie else { return };
        let painter = ui.painter();
        let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(centre);
        let choice = pie_choice(centre, cursor).and_then(crate::pivot::Snap::at_sector);
        painter.circle_stroke(centre, PIE_DEAD, Stroke::new(1.0, Color32::from_gray(120)));
        let font = egui::FontId::proportional(14.0);
        for s in crate::pivot::Snap::ALL {
            let a = (s.sector() as f32 * 45.0).to_radians();
            let at = centre + egui::vec2(a.cos(), -a.sin()) * PIE_RADIUS;
            let galley = painter.layout_no_wrap(s.label().to_owned(), font.clone(), Color32::BLACK);
            let box_rect = Rect::from_center_size(at, galley.size() + egui::vec2(18.0, 10.0));
            let live = self.can_snap(s);
            let selected = live && choice == Some(s);
            let fill = if selected {
                PIE_HIGHLIGHT
            } else {
                Color32::from_gray(248)
            };
            let text = match (selected, live) {
                (true, _) => Color32::WHITE,
                (false, true) => Color32::BLACK,
                (false, false) => Color32::from_gray(150),
            };
            painter.rect_filled(box_rect, 6.0, fill);
            painter.rect_stroke(
                box_rect,
                6.0,
                Stroke::new(1.0, Color32::from_gray(110)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                s.label(),
                font.clone(),
                text,
            );
        }
        if let Some(s) = choice.filter(|s| self.can_snap(*s)) {
            let a = (s.sector() as f32 * 45.0).to_radians();
            painter.line_segment(
                [
                    centre,
                    centre + egui::vec2(a.cos(), -a.sin()) * (PIE_RADIUS - 30.0),
                ],
                Stroke::new(2.0, PIE_HIGHLIGHT),
            );
        }
    }

    /// Draws the active element over the canvas, faint yellow at the
    /// selection's weight (SketchSmith 1.8.0's values): a point a 7 px
    /// square, an edge a 1.5 px line, a face a 1.5 px outline.
    fn draw_active(&self, ui: &Ui) {
        let (Some(mesh), Some(e)) = (self.edit_mesh(), self.active_element()) else {
            return;
        };
        let painter = ui.painter_at(self.rect);
        let line = Stroke::new(1.5, ACTIVE);
        let at = |v: u32| {
            let p = mesh.positions()[v as usize].map(f64::from);
            self.project(DVec3::from(p))
        };
        match e {
            Element::Point(v) => {
                if let Some(p) = at(v) {
                    painter.rect_filled(
                        Rect::from_center_size(p, egui::vec2(7.0, 7.0)),
                        0.0,
                        ACTIVE,
                    );
                }
            }
            Element::Edge([a, b]) => {
                if let (Some(p), Some(q)) = (at(a), at(b)) {
                    painter.line_segment([p, q], line);
                }
            }
            Element::Face(f) => {
                let corners = mesh.face(f as usize);
                let mut ring: Vec<Pos2> = corners.iter().filter_map(|&v| at(v)).collect();
                if ring.len() == corners.len()
                    && let Some(&first) = ring.first()
                {
                    ring.push(first);
                    painter.add(egui::Shape::line(ring, line));
                }
            }
        }
    }

    /// Draws the active object's origin (a small orange dot) and the 3D
    /// cursor: Blender's ring of red and white with cross hairs.
    fn draw_origin_and_cursor(&self, ui: &Ui) {
        let painter = ui.painter_at(self.rect);
        if let Some(o) = self.scene.active()
            && let Some(p) = self.project(DVec3::from(o.origin))
        {
            painter.circle_filled(p, 3.5, ORIGIN_DOT);
            painter.circle_stroke(p, 3.5, Stroke::new(1.0, Color32::BLACK));
        }
        let Some(c) = self.project(self.cursor) else {
            return;
        };
        let r = 9.0;
        for k in 0..8 {
            let colour = if k % 2 == 0 {
                CURSOR_RED
            } else {
                Color32::WHITE
            };
            let points: Vec<Pos2> = (0..=6)
                .map(|i| {
                    let a = (k as f32 + i as f32 / 6.0) * std::f32::consts::FRAC_PI_4;
                    c + egui::vec2(a.cos(), a.sin()) * r
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(2.0, colour)));
        }
        let hair = Stroke::new(1.5, Color32::from_gray(25));
        for d in [
            egui::vec2(1.0, 0.0),
            egui::vec2(-1.0, 0.0),
            egui::vec2(0.0, 1.0),
            egui::vec2(0.0, -1.0),
        ] {
            painter.line_segment([c + d * (r + 3.0), c + d * (r + 10.0)], hair);
        }
    }

    /// Opens, drives and closes the view pie. Returns `true` while it is
    /// open, so the canvas ignores other input.
    fn pie_input(&mut self, ui: &Ui) -> bool {
        if let Some(at_cursor) = self.pie_requested.take() {
            // The click that asked for it is not a choice.
            let cursor = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|p| at_cursor && self.rect.contains(*p));
            self.pie = Some(cursor.unwrap_or_else(|| self.rect.center()));
            return true;
        }
        let Some(centre) = self.pie else { return false };
        let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(centre);
        let choice = pie_choice(centre, cursor);
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.pie = None;
        } else if ui.input(|i| i.pointer.primary_clicked()) {
            self.pie = None;
            match choice.map(|c| PIE[c].2) {
                Some(PieChoice::View(view)) => self.camera.set_view(view),
                Some(PieChoice::ZoomExtents) => self.zoom_extents(),
                None => {}
            }
        }
        true
    }

    fn draw_pie(&self, ui: &Ui) {
        let Some(centre) = self.pie else { return };
        let painter = ui.painter();
        let cursor = ui.input(|i| i.pointer.hover_pos()).unwrap_or(centre);
        let choice = pie_choice(centre, cursor);
        painter.circle_stroke(centre, PIE_DEAD, Stroke::new(1.0, Color32::from_gray(120)));
        let font = egui::FontId::proportional(14.0);
        for (i, (label, deg, what)) in PIE.iter().enumerate() {
            let a = deg.to_radians();
            let at = centre + egui::vec2(a.cos(), -a.sin()) * PIE_RADIUS;
            let galley = painter.layout_no_wrap((*label).to_owned(), font.clone(), Color32::BLACK);
            let box_rect = Rect::from_center_size(at, galley.size() + egui::vec2(18.0, 10.0));
            let live = *what != PieChoice::ZoomExtents || self.shown_bounds().is_some();
            let selected = live && choice == Some(i);
            let fill = if selected {
                PIE_HIGHLIGHT
            } else {
                Color32::from_gray(248)
            };
            let text = match (selected, live) {
                (true, _) => Color32::WHITE,
                (false, true) => Color32::BLACK,
                (false, false) => Color32::from_gray(150),
            };
            painter.rect_filled(box_rect, 6.0, fill);
            painter.rect_stroke(
                box_rect,
                6.0,
                Stroke::new(1.0, Color32::from_gray(110)),
                egui::StrokeKind::Inside,
            );
            painter.text(at, egui::Align2::CENTER_CENTER, *label, font.clone(), text);
        }
        if let Some(i) =
            choice.filter(|i| PIE[*i].2 != PieChoice::ZoomExtents || self.shown_bounds().is_some())
        {
            let a = PIE[i].1.to_radians();
            painter.line_segment(
                [
                    centre,
                    centre + egui::vec2(a.cos(), -a.sin()) * (PIE_RADIUS - 30.0),
                ],
                Stroke::new(2.0, PIE_HIGHLIGHT),
            );
        }
    }

    fn handle_input(&mut self, ui: &Ui, response: &egui::Response) {
        let shift = ui.input(|i| i.modifiers.shift);
        // Shift + right-click places the 3D cursor (0.0.30).
        if shift
            && response.clicked_by(egui::PointerButton::Secondary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.place_cursor(pos);
        }
        let delta = response.drag_delta();
        let (dx, dy) = (f64::from(delta.x), f64::from(delta.y));
        let height = f64::from(self.rect.height());

        if response.dragged_by(egui::PointerButton::Middle) {
            let right = ui.input(|i| i.pointer.button_down(egui::PointerButton::Secondary));
            match middle_drag(shift, right) {
                MiddleDrag::Pan => self.camera.pan(dx, dy, height),
                MiddleDrag::Orbit => self.camera.orbit(dx, dy),
            }
        } else if response.dragged_by(egui::PointerButton::Primary) {
            match self.nav {
                NavTool::Orbit => self.camera.orbit(dx, dy),
                NavTool::Pan => self.camera.pan(dx, dy, height),
                NavTool::Zoom => {
                    let target = self.camera.target;
                    self.camera.zoom_toward(target, (dy * DRAG_ZOOM).exp());
                }
                NavTool::None => {}
            }
        }
        if self.nav != NavTool::None
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.nav = NavTool::None;
        }

        if response.hovered() {
            // Shift and Ctrl with the wheel or a two-finger drag orbit and
            // pan (SD-SW-016), read from each wheel event and its own
            // modifiers: egui folds Ctrl + scroll into its zoom and turns
            // Shift + scroll sideways, so neither reaches the plain zoom.
            let wheels: Vec<(egui::MouseWheelUnit, egui::Vec2, Modifiers)> = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::MouseWheel {
                            unit,
                            delta,
                            modifiers,
                            ..
                        } => Some((*unit, *delta, *modifiers)),
                        _ => None,
                    })
                    .collect()
            });
            for (unit, delta, m) in wheels {
                let Some(how) = wheel_move(m.shift, m.ctrl || m.command) else {
                    continue;
                };
                let per = match unit {
                    egui::MouseWheelUnit::Point => 1.0,
                    egui::MouseWheelUnit::Line => WHEEL_LINE,
                    egui::MouseWheelUnit::Page => self.rect.height(),
                };
                let (dx, dy) = (f64::from(delta.x * per), f64::from(delta.y * per));
                match how {
                    WheelMove::Orbit => self.camera.orbit(dx, dy),
                    WheelMove::Pan => self.camera.pan(dx, dy, height),
                }
            }
            let scroll = f64::from(ui.input(|i| i.smooth_scroll_delta.y));
            if scroll != 0.0
                && !ui.input(|i| i.modifiers.shift || i.modifiers.ctrl || i.modifiers.command)
                && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            {
                self.zoom_at(pos, (-scroll * WHEEL_ZOOM).exp());
            }
        }
    }

    /// Zooms by `factor` toward whatever is under screen position `pos`.
    fn zoom_at(&mut self, pos: Pos2, factor: f64) {
        let point = self.surface_point(pos);
        self.camera.zoom_toward(point, factor);
    }

    /// Split's plane, if not yet placed: through the active object's
    /// median point (the plain median pivot), as wide as the object.
    fn place_split_plane(&self, c: &mut crate::construct::Construct) {
        if c.tool != crate::construct::ConstructTool::Split || c.started() {
            return;
        }
        let Some(m) = self.active_mesh() else { return };
        let n = m.vertex_count();
        if n == 0 {
            return;
        }
        let sum = m.positions().iter().fold(DVec3::ZERO, |a, p| {
            a + DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
        });
        let size = m.bounds().map_or(10.0, |(lo, hi)| {
            let d = |k: usize| f64::from(hi[k]) - f64::from(lo[k]);
            (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
        });
        c.place_plane(sum / n as f64, size);
    }

    /// The point under `pos`: the mesh's surface there, else the camera's
    /// target plane.
    fn surface_point(&self, pos: Pos2) -> DVec3 {
        let (ndc, aspect) = (self.ndc(pos), self.aspect());
        self.surface_hit(ndc, aspect)
            .unwrap_or_else(|| self.camera.point_on_target_plane(ndc, aspect))
    }

    /// The nearest point of the active object along the cursor ray through
    /// `ndc`, once its BVH is built.
    fn surface_hit(&self, ndc: DVec2, aspect: f64) -> Option<DVec3> {
        if self.sculpting.session_id().is_some() {
            let (mut origin, dir) = self.camera.ray(ndc, aspect);
            if self.camera.projection == Projection::Parallel {
                origin -= dir * (self.camera.distance * 1e4 + 1e4);
            }
            return self.sculpting.ray_cast(origin, dir);
        }
        let (mesh, pick) = (self.edit_mesh()?, self.pick.as_ref()?);
        let (mut origin, dir) = self.camera.ray(ndc, aspect);
        if self.camera.projection == Projection::Parallel {
            // A parallel view shows what lies behind the eye as well: start
            // the ray behind everything.
            origin -= dir * pick.reach;
        }
        let started = std::time::Instant::now();
        let hit = pick
            .bvh
            .ray_cast(mesh.positions(), &pick.triangles, origin, dir);
        log::debug!(
            "pick: {} in {} µs",
            if hit.is_some() { "hit" } else { "miss" },
            started.elapsed().as_micros()
        );
        hit.map(|h| h.point)
    }

    /// Screen position (points) → normalised device coordinates, y up.
    fn ndc(&self, pos: Pos2) -> DVec2 {
        let r = self.rect;
        DVec2::new(
            f64::from((pos.x - r.min.x) / r.width()) * 2.0 - 1.0,
            1.0 - f64::from((pos.y - r.min.y) / r.height()) * 2.0,
        )
    }

    fn aspect(&self) -> f64 {
        f64::from(self.rect.width()) / f64::from(self.rect.height().max(1.0))
    }

    /// Makes the renderer if there is none yet, and sends it the scene when
    /// it has changed: the active object, and the other shown ones faded.
    fn sync(&mut self) {
        let Some(rs) = self.render_state.as_ref() else {
            return;
        };
        let renderer = self
            .renderer
            .get_or_insert_with(|| CanvasRenderer::new(&rs.device, self.full));
        if renderer.set_smooth_angle(self.smooth_angle) {
            self.scene_changed = true;
        }
        // A select tool, or weights drawn, show the active object's own
        // mesh (or its edit cage); else an object with a stack result
        // shows the result, even while sculpted.
        let edit_view = self.select.is_some() || self.weight_group.is_some();
        let result = self
            .scene
            .active
            .filter(|_| !edit_view)
            .and_then(|i| self.results.get(&i).cloned());
        // The sculpt mesh shows while sculpting, unless a select tool is on,
        // a group's weights are drawn, or the stack's result shows.
        let sculpting = self.sculpting.object().is_some() && !edit_view && result.is_none();
        if sculpting != self.sculpt_shown {
            if sculpting {
                self.sculpting.reupload();
            } else {
                self.active_changed = true;
            }
            self.sculpt_shown = sculpting;
        }
        let scene_changed = std::mem::take(&mut self.scene_changed);
        if scene_changed || std::mem::take(&mut self.active_changed) {
            // While sculpting, the renderer's mesh is the sculpt mesh, kept.
            if !sculpting {
                let own = self.scene.active().map(|o| &o.mesh);
                let shown = match &result {
                    Some(r) => Some(r.as_ref()),
                    None if edit_view => edit_mesh_of(&self.scene, &self.cage),
                    None => own,
                };
                renderer.set_mesh(&rs.device, shown);
                self.result_shown = result.is_some();
                self.uploads += 1;
                self.ids = None;
                self.triangle_face = None;
                self.triangle_corners = None;
                self.hover = None;
                self.selection_changed = true;
            }
        }
        if scene_changed || std::mem::take(&mut self.others_changed) {
            // Cutters show as wire (0.0.40), unless active.
            let cutters = crate::modifiers::cutter_names(&self.scene);
            let is_cutter = |i: usize, o: &werks_mesh::scene::SceneObject| {
                Some(i) != self.scene.active && cutters.contains(&o.mesh.name)
            };
            let others: Vec<&RawMesh> = self
                .scene
                .objects
                .iter()
                .enumerate()
                .filter(|(i, o)| o.visible && Some(*i) != self.scene.active && !is_cutter(*i, o))
                .map(|(i, o)| self.results.get(&i).map_or(&o.mesh, |r| r.as_ref()))
                .collect();
            renderer.set_others(&rs.device, &others);
            let origin = renderer.origin();
            let wires: Vec<werks_render::lines::LineVertex> = self
                .scene
                .objects
                .iter()
                .enumerate()
                .filter(|(i, o)| o.visible && is_cutter(*i, o))
                .flat_map(|(_, o)| wire_lines(&o.mesh, origin))
                .collect();
            renderer.set_wires(&rs.device, &wires);
        }
        if sculpting {
            self.sculpting
                .upload(renderer, &rs.device, &rs.queue, self.smooth_angle);
        } else {
            if std::mem::take(&mut self.selection_changed)
                && !self.result_shown
                && let Some(o) = self.scene.active()
            {
                renderer.set_marks(&rs.queue, &o.mesh, self.weight_group, self.zero_weights);
            }
            let (first, end) = match self.hover {
                Some(Picked::Face(_)) => self.hover_triangles,
                _ => (0, 0),
            };
            renderer.set_hover(first, end);
            let (a, b) = match self.hover {
                Some(Picked::Point(p)) => (Some(p), None),
                Some(Picked::Edge([a, b])) => (Some(a), Some(b)),
                _ => (None, None),
            };
            renderer.set_hover_points(a, b);
        }
    }

    fn draw(&mut self, ui: &mut Ui, rect: Rect) {
        self.style.elements = self.kind;
        self.style.wire = self.select.is_some() && self.kind != Kind::Vertices;
        self.sync();
        // The mask shows on the sculpt mesh only (not on a stack's result).
        self.style.mask = self.sculpting.masking()
            && self.select.is_none()
            && self.weight_group.is_none()
            && self.sculpt_shown;
        let Some(rs) = self.render_state.as_ref() else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "No GPU renderer available",
                egui::FontId::proportional(14.0),
                Color32::DARK_RED,
            );
            return;
        };
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        // Adaptive canvas quality (M12): while the camera is moving, render
        // into a smaller texture that egui scales up to fill the canvas, then
        // restore full detail once movement settles. The renderer already
        // recreates its targets on a size change, and the texture is painted
        // to fill `rect` whatever its pixel size.
        let now = std::time::Instant::now();
        let moved = self.prev_camera.is_some_and(|c| c != self.camera);
        self.prev_camera = Some(self.camera);
        if moved && self.nav_scale < 1.0 {
            self.motion_until = Some(now + NAV_SETTLE);
        }
        let navigating = self.motion_until.is_some_and(|until| now < until);
        let scale = if navigating { self.nav_scale } else { 1.0 };
        if navigating {
            // Fire one more frame after movement settles, to restore detail.
            ui.ctx().request_repaint_after(NAV_SETTLE);
        }
        let ppp = ui.ctx().pixels_per_point();
        self.style.point_size = 3.0 * ppp * scale;
        let width = (rect.width() * ppp * scale).round().max(1.0) as u32;
        let height = (rect.height() * ppp * scale).round().max(1.0) as u32;
        let out = renderer.render(
            &rs.device,
            &rs.queue,
            &self.camera,
            &self.style,
            width,
            height,
        );

        let mut egui_renderer = rs.renderer.write();
        let id = match self.texture {
            None => egui_renderer.register_native_texture(
                &rs.device,
                out.view,
                wgpu::FilterMode::Linear,
            ),
            Some(id) => {
                if out.recreated {
                    egui_renderer.update_egui_texture_from_wgpu_texture(
                        &rs.device,
                        out.view,
                        wgpu::FilterMode::Linear,
                        id,
                    );
                }
                id
            }
        };
        drop(egui_renderer);
        self.texture = Some(id);
        ui.painter().image(
            id,
            rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
}

impl Canvas {
    /// Drives the select tool in use from the left button.
    fn select_input(&mut self, ui: &Ui, response: &egui::Response) {
        let Some(tool) = self.select else {
            self.hover = None;
            return;
        };
        if self.scene.active().is_none() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.cancel_drag();
            return;
        }
        let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl));
        let mode = tool.mode_with(self.select_mode, shift, ctrl);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let press = ui.input(|i| i.pointer.press_origin());
        let primary = egui::PointerButton::Primary;

        // Tweak lights what it would take.
        self.hover = None;
        if tool == SelectTool::Tweak
            && self.drag.is_none()
            && response.hovered()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
        {
            self.hover = self.pick_at(p);
        }

        if response.drag_started_by(primary) {
            let from = press.unwrap_or_default();
            self.drag = match tool {
                SelectTool::Tweak => {
                    let tweak_mode = SelectTool::Tweak.mode_with(Mode::Set, shift, ctrl);
                    Some(self.start_tweak_drag(from, tweak_mode))
                }
                SelectTool::Box => Some(Drag::Box(from, mode)),
                SelectTool::Lasso => Some(Drag::Lasso(vec![from], mode)),
                SelectTool::Circle => Some(self.start_circle(mode)),
            };
        }
        if response.dragged_by(primary)
            && let Some(p) = pointer
        {
            match &mut self.drag {
                Some(Drag::Lasso(points, _)) => {
                    if points
                        .last()
                        .is_none_or(|q| (p - *q).length() >= LASSO_STEP)
                    {
                        points.push(p);
                    }
                }
                Some(Drag::Circle { .. }) => self.paint_circle(p),
                Some(Drag::Move { .. }) => self.move_to(p),
                _ => {}
            }
        }
        if response.drag_stopped_by(primary) {
            match self.drag.take() {
                Some(Drag::Box(from, mode)) => {
                    let to = pointer.unwrap_or(from);
                    let shape = Shape::Box(Rect::from_two_pos(self.pixel(from), self.pixel(to)));
                    self.finish(&shape, mode, crate::select::box_crossing(from, to));
                }
                Some(Drag::Lasso(points, mode)) if points.len() >= 3 => {
                    let crossing = crate::select::lasso_crossing(&points);
                    let shape = Shape::Lasso(points.iter().map(|p| self.pixel(*p)).collect());
                    self.finish(&shape, mode, crossing);
                }
                Some(Drag::Circle {
                    start, mode, found, ..
                }) => self.finish_circle(&start, &found, mode),
                Some(Drag::Move {
                    anchor,
                    normal,
                    points,
                    before,
                }) => {
                    // Back where they started; the shell applies the move as
                    // one undo step.
                    let delta = pointer
                        .and_then(|p| self.on_plane(p, anchor, normal))
                        .map(|h| h - anchor);
                    if let Some(o) = self.scene.active_mut() {
                        for (&p, &q) in points.iter().zip(&before) {
                            o.mesh.set_position(p as usize, q);
                        }
                        if let Some(d) = delta.filter(|d| d.length() > 0.0) {
                            self.move_done =
                                Some(selection::move_edit(&o.mesh, &points, d.to_array()));
                        }
                    }
                    self.scene_changed = true;
                }
                _ => {}
            }
        }
        if response.clicked_by(primary)
            && let Some(p) = pointer
        {
            match tool {
                SelectTool::Tweak => {
                    let found = match (self.kind, self.pick_at(p)) {
                        (_, Some(Picked::Face(f))) => Found::Faces(vec![f]),
                        (_, Some(Picked::Point(v))) => Found::Points(vec![v]),
                        (_, Some(Picked::Edge(e))) => Found::Edges(vec![e]),
                        (kind, None) => Found::none(kind),
                    };
                    // The suite's keys (SD-SW-003): Ctrl adds, Shift takes
                    // away, Ctrl + Shift selects the path from the last
                    // item picked.
                    let found = if shift && ctrl {
                        self.path_to(&found).unwrap_or(found)
                    } else {
                        found
                    };
                    let mode = match (shift, ctrl) {
                        (_, true) => Mode::Extend,
                        (true, false) => Mode::Subtract,
                        (false, false) => Mode::Set,
                    };
                    self.last_pick = match &found {
                        Found::Points(v) => v.last().map(|&p| Found::Points(vec![p])),
                        Found::Edges(v) => v.last().map(|&e| Found::Edges(vec![e])),
                        Found::Faces(v) => v.last().map(|&f| Found::Faces(vec![f])),
                    };
                    // The select history (SD-SW-010): a plain click starts
                    // it afresh; Ctrl (and the path's end) makes the item
                    // active, even when already selected; Shift takes it out.
                    let picked = match &found {
                        Found::Points(v) => v.last().map(|&p| Element::Point(p)),
                        Found::Edges(v) => v.last().map(|&e| Element::Edge(e)),
                        Found::Faces(v) => v.last().map(|&f| Element::Face(f)),
                    };
                    let place = self.scene.active;
                    let (history, owner) = &mut self.history;
                    if *owner != place {
                        history.clear();
                        *owner = place;
                    }
                    match (shift, ctrl) {
                        (false, false) => history.set(picked),
                        (true, false) => {
                            if let Some(e) = picked {
                                history.remove(e);
                            }
                        }
                        _ => {
                            if let Some(e) = picked {
                                history.add(e);
                            }
                        }
                    }
                    self.done(&found, mode);
                }
                SelectTool::Circle => {
                    // A click paints one dab.
                    self.drag = Some(self.start_circle(mode));
                    self.paint_circle(p);
                    if let Some(Drag::Circle {
                        start, mode, found, ..
                    }) = self.drag.take()
                    {
                        self.finish_circle(&start, &found, mode);
                    }
                }
                SelectTool::Box | SelectTool::Lasso => {
                    // A click with no drag finds nothing: Set clears, as a
                    // box round nothing does in Blender.
                    self.done(&Found::none(self.kind), mode);
                }
            }
        }
    }

    /// What Tweak takes at `p` (points): the face under it, or the point or
    /// edge nearest it within reach.
    fn pick_at(&mut self, p: Pos2) -> Option<Picked> {
        let px = self.pixel(p);
        if self.kind == Kind::Faces {
            let t = self.triangle_at(p)?;
            let tri_face = self.triangle_faces();
            let face = tri_face[t as usize];
            self.hover_triangles = face_triangles(t, tri_face);
            return Some(Picked::Face(face));
        }
        let reach = TWEAK_REACH * self.ppp;
        let by_centre = self.by_centre();
        let screen = self.screen();
        if by_centre {
            return match self.kind {
                Kind::Vertices => nearest(
                    screen
                        .points
                        .iter()
                        .enumerate()
                        .filter_map(|(i, q)| q.map(|q| (i as u32, (q - px).length()))),
                    reach,
                )
                .map(Picked::Point),
                _ => nearest(
                    screen.edges.iter().filter_map(|&[a, b]| {
                        let (qa, qb) = (screen.points[a as usize]?, screen.points[b as usize]?);
                        Some(([a, b], segment_distance(px, qa, qb)))
                    }),
                    reach,
                )
                .map(Picked::Edge),
            };
        }
        if !self.prepare() {
            return None;
        }
        let faces = {
            let (image, _, tri_face, _) = self.picking()?;
            faces_of(&image.near(px, reach), tri_face)
        };
        match self.kind {
            Kind::Vertices => {
                let candidates = self.face_points(&faces);
                nearest(
                    candidates.into_iter().filter_map(|v| {
                        let q = screen.points[v as usize]?;
                        self.point_shows(v, q).then(|| (v, (q - px).length()))
                    }),
                    reach,
                )
                .map(Picked::Point)
            }
            _ => {
                let candidates = self.face_edge_list(&faces);
                nearest(
                    candidates.into_iter().filter_map(|[a, b]| {
                        let (qa, qb) = (screen.points[a as usize]?, screen.points[b as usize]?);
                        self.edge_shows([a, b], qa, qb)
                            .then(|| ([a, b], segment_distance(px, qa, qb)))
                    }),
                    reach,
                )
                .map(Picked::Edge)
            }
        }
    }

    /// What lies in `shape` (image pixels), of the select mode's kind:
    /// edges by both ends inside, or with `crossing` (or none inside and
    /// `fall_back`) by touching it. `screen` is where everything is on
    /// screen, for X-Ray.
    fn found_in(
        &mut self,
        shape: &Shape,
        screen: Option<&Screen>,
        crossing: bool,
        directed: bool,
    ) -> Found {
        let kind = self.kind;
        // Box and Lasso (`directed`) take by window or crossing, so no edge
        // falls back from inside to touching (SD-SW-011).
        let fall_back = false;
        if let Some(screen) = screen {
            let inside = |q: Option<Pos2>| q.is_some_and(|q| shape.contains(q));
            return match kind {
                Kind::Faces if directed => {
                    Found::Faces(self.faces_by_direction(screen, shape, crossing, None))
                }
                Kind::Faces => Found::Faces(faces_by_centre(&screen.centres, shape)),
                Kind::Vertices => Found::Points(
                    (0..screen.points.len() as u32)
                        .filter(|&v| inside(screen.points[v as usize]))
                        .collect(),
                ),
                Kind::Edges => {
                    let ends = |e: &[u32; 2]| {
                        Some((screen.points[e[0] as usize]?, screen.points[e[1] as usize]?))
                    };
                    Found::Edges(pick_edges(
                        screen
                            .edges
                            .iter()
                            .filter_map(|e| ends(e).map(|(a, b)| (*e, a, b))),
                        shape,
                        crossing,
                        fall_back,
                    ))
                }
            };
        }
        if kind == Kind::Faces {
            let shown = self.faces_in_image(shape);
            if !directed || crossing || !self.prepare() {
                return Found::Faces(shown);
            }
            // A window: of the faces showing, those wholly inside.
            let screen = self.screen();
            return Found::Faces(self.faces_by_direction(&screen, shape, false, Some(&shown)));
        }
        let faces = self.faces_in_image(shape);
        if !self.prepare() {
            return Found::none(kind);
        }
        let screen = self.screen();
        match kind {
            Kind::Vertices => {
                let candidates = self.face_points(&faces);
                Found::Points(
                    candidates
                        .into_iter()
                        .filter(|&v| {
                            screen.points[v as usize]
                                .is_some_and(|q| shape.contains(q) && self.point_shows(v, q))
                        })
                        .collect(),
                )
            }
            _ => {
                let candidates = self.face_edge_list(&faces);
                let shown: Vec<([u32; 2], Pos2, Pos2)> = candidates
                    .into_iter()
                    .filter_map(|[a, b]| {
                        let (qa, qb) = (screen.points[a as usize]?, screen.points[b as usize]?);
                        self.edge_shows([a, b], qa, qb).then_some(([a, b], qa, qb))
                    })
                    .collect();
                Found::Edges(pick_edges(shown.into_iter(), shape, crossing, fall_back))
            }
        }
    }

    /// Starts painting a circle by `mode`: Set clears the selection of the
    /// select mode's kind first.
    fn start_circle(&mut self, mode: Mode) -> Drag {
        let kind = self.kind;
        let screen = self.by_centre().then(|| self.screen());
        let Some(mesh) = self.scene.active_mut().map(|o| &mut o.mesh) else {
            return Drag::Circle {
                start: Snapshot::default(),
                mode,
                found: Found::none(kind),
                screen,
            };
        };
        let start = Snapshot::of(mesh);
        if mode == Mode::Set {
            match kind {
                Kind::Faces => (0..mesh.face_count()).for_each(|f| mesh.set_selected(f, false)),
                Kind::Vertices => {
                    (0..mesh.vertex_count()).for_each(|p| mesh.set_point_selected(p, false))
                }
                Kind::Edges => {
                    let on: Vec<[u32; 2]> = mesh.selected_edges().iter().copied().collect();
                    for [a, b] in on {
                        mesh.set_edge_selected(a, b, false);
                    }
                }
            }
            self.selection_changed = true;
        }
        Drag::Circle {
            start,
            mode,
            found: Found::none(kind),
            screen,
        }
    }

    /// Paints the circle at `p` (points): what is under it shows the drag's
    /// mode at once.
    fn paint_circle(&mut self, p: Pos2) {
        let shape = Shape::Circle(self.pixel(p), self.circle_diameter * 0.5 * self.ppp);
        let Some(Drag::Circle {
            start,
            mode,
            mut found,
            screen,
        }) = self.drag.take()
        else {
            return;
        };
        let dab = self.found_in(&shape, screen.as_ref(), true, false);
        let on = mode != Mode::Subtract;
        if let Some(mesh) = self.scene.active_mut().map(|o| &mut o.mesh) {
            match &dab {
                Found::Faces(fs) => {
                    for &f in fs {
                        if mesh.is_live(f as usize) {
                            mesh.set_selected(f as usize, on);
                        }
                    }
                }
                Found::Points(ps) => ps
                    .iter()
                    .for_each(|&v| mesh.set_point_selected(v as usize, on)),
                Found::Edges(es) => es
                    .iter()
                    .for_each(|&[a, b]| mesh.set_edge_selected(a, b, on)),
            }
            self.selection_changed = true;
        }
        found.extend(dab);
        self.drag = Some(Drag::Circle {
            start,
            mode,
            found,
            screen,
        });
    }

    /// Ends a circle's painting: the selection goes back to `start` and
    /// what it found joins by `mode`, handed over as one undo step.
    fn finish_circle(&mut self, start: &Snapshot, found: &Found, mode: Mode) {
        let Some(mesh) = self.scene.active_mut().map(|o| &mut o.mesh) else {
            return;
        };
        start.restore(mesh);
        self.selection_changed = true;
        self.done(found, mode);
    }

    /// Ends a box or lasso: what is in `shape` joins by `mode`.
    fn finish(&mut self, shape: &Shape, mode: Mode, crossing: bool) {
        let screen = self.by_centre().then(|| self.screen());
        let found = self.found_in(shape, screen.as_ref(), crossing, true);
        self.done(&found, mode);
    }

    /// The faces `shape` takes by window or `crossing`: of `among` if given
    /// (the faces showing), else every live face.
    fn faces_by_direction(
        &self,
        screen: &Screen,
        shape: &Shape,
        crossing: bool,
        among: Option<&[u32]>,
    ) -> Vec<u32> {
        let Some(mesh) = self.active_mesh() else {
            return Vec::new();
        };
        let take = |f: u32| {
            let corners: Vec<Option<Pos2>> = mesh
                .face(f as usize)
                .iter()
                .map(|&v| screen.points.get(v as usize).copied().flatten())
                .collect();
            let middle = screen.centres.get(f as usize).copied().flatten();
            crate::select::face_taken(&corners, middle, shape, crossing)
        };
        match among {
            Some(list) => list.iter().copied().filter(|&f| take(f)).collect(),
            None => (0..mesh.face_count() as u32)
                .filter(|&f| mesh.is_live(f as usize) && take(f))
                .collect(),
        }
    }

    /// Hands over the flips that join `found` to the selection by `mode`.
    fn done(&mut self, found: &Found, mode: Mode) {
        if let Some(mesh) = self.scene.active().map(|o| &o.mesh) {
            let flips = selection::change(mesh, found, mode);
            if !flips.is_empty() {
                self.selection_done = Some(flips);
            }
        }
    }

    /// Whether shapes take faces by their centres, front and back (X-Ray,
    /// Wireframe, or a display without the face-ID pass), rather than by
    /// what shows.
    fn by_centre(&self) -> bool {
        self.style.xray
            || self.style.mode == DrawMode::Wireframe
            || !self
                .renderer
                .as_ref()
                .is_some_and(CanvasRenderer::full_display)
    }

    /// Screen position (points) → face-ID image pixel.
    fn pixel(&self, p: Pos2) -> Pos2 {
        ((p - self.rect.min) * self.ppp).to_pos2()
    }

    /// The faces showing inside `shape` (image pixels).
    fn faces_in_image(&mut self, shape: &Shape) -> Vec<u32> {
        let triangles = match self.id_image() {
            Some(image) => image.triangles_in(shape),
            None => return Vec::new(),
        };
        faces_of(&triangles, self.triangle_faces())
    }

    /// The display triangle showing at `p` (points), if any.
    fn triangle_at(&mut self, p: Pos2) -> Option<u32> {
        let px = self.pixel(p);
        self.id_image()?.at(px)
    }

    /// Mesh point `q` on screen, in image pixels; `None` behind the camera.
    fn to_pixel(&self, q: DVec3) -> Option<Pos2> {
        let (aspect, size) = (self.aspect(), self.rect.size() * self.ppp);
        let ndc = self.camera.project(q, aspect)?;
        Some(pos2(
            ((ndc.x + 1.0) * 0.5) as f32 * size.x,
            ((1.0 - ndc.y) * 0.5) as f32 * size.y,
        ))
    }

    /// Where the shown mesh falls on screen.
    fn screen(&self) -> Screen {
        let Some(mesh) = self.edit_mesh() else {
            return Screen {
                points: Vec::new(),
                centres: Vec::new(),
                edges: Vec::new(),
            };
        };
        let p = mesh.positions();
        let at = |v: u32| {
            let q = p[v as usize];
            DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
        };
        let mut used = vec![false; mesh.vertex_count()];
        let centres = (0..mesh.face_count())
            .map(|f| {
                if !mesh.is_live(f) {
                    return None;
                }
                let c = mesh.face(f);
                c.iter().for_each(|&v| used[v as usize] = true);
                let sum = c.iter().fold(DVec3::ZERO, |s, &v| s + at(v));
                self.to_pixel(sum / c.len() as f64)
            })
            .collect();
        let points = (0..mesh.vertex_count() as u32)
            .map(|v| {
                if used[v as usize] {
                    self.to_pixel(at(v))
                } else {
                    None
                }
            })
            .collect();
        let mut edges: Vec<[u32; 2]> = if self.kind == Kind::Edges {
            selection::live_edges(mesh).into_iter().collect()
        } else {
            Vec::new()
        };
        edges.sort_unstable();
        Screen {
            points,
            centres,
            edges,
        }
    }

    /// Makes the face-ID image and each display triangle's face and points
    /// ready for [`Self::picking`]. Returns whether they are.
    fn prepare(&mut self) -> bool {
        if self.id_image().is_none() {
            return false;
        }
        self.triangle_faces();
        if self.triangle_corners.is_none() {
            self.triangle_corners = Some(
                self.scene
                    .active()
                    .map_or_else(Vec::new, |o| o.mesh.triangles()),
            );
        }
        true
    }

    /// The face-ID image, each display triangle's points and face, and the
    /// mesh, once [`Self::prepare`]d.
    fn picking(&self) -> Option<(&IdImage, &[u32], &[u32], &RawMesh)> {
        Some((
            &self.ids.as_ref()?.1,
            self.triangle_corners.as_deref()?,
            self.triangle_face.as_deref()?,
            self.edit_mesh()?,
        ))
    }

    /// The points of the faces `faces`, sorted, each once.
    fn face_points(&self, faces: &[u32]) -> Vec<u32> {
        let Some(mesh) = self.scene.active().map(|o| &o.mesh) else {
            return Vec::new();
        };
        let mut out: Vec<u32> = faces
            .iter()
            .flat_map(|&f| mesh.face(f as usize).iter().copied())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The edges of the faces `faces`, sorted, each once.
    fn face_edge_list(&self, faces: &[u32]) -> Vec<[u32; 2]> {
        let Some(mesh) = self.scene.active().map(|o| &o.mesh) else {
            return Vec::new();
        };
        let mut out: Vec<[u32; 2]> = faces
            .iter()
            .flat_map(|&f| selection::face_edges(mesh.face(f as usize)).collect::<Vec<_>>())
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether point `v`, at `q` on screen, shows in the face-ID image: a
    /// triangle of its shows right by it. Needs [`Self::prepare`].
    fn point_shows(&self, v: u32, q: Pos2) -> bool {
        let Some((image, corners, _, _)) = self.picking() else {
            return false;
        };
        image.shows(q, SHOWS_REACH * self.ppp, |t| {
            corners[3 * t as usize..3 * t as usize + 3].contains(&v)
        })
    }

    /// Whether edge `e`, from `a` to `b` on screen, shows in the face-ID
    /// image somewhere along it: a face of the edge shows there. Needs
    /// [`Self::prepare`].
    fn edge_shows(&self, e: [u32; 2], a: Pos2, b: Pos2) -> bool {
        let Some((image, _, tri_face, mesh)) = self.picking() else {
            return false;
        };
        let has = |t: u32| {
            let c = mesh.face(tri_face[t as usize] as usize);
            c.contains(&e[0]) && c.contains(&e[1])
        };
        [0.25, 0.5, 0.75]
            .iter()
            .any(|&k| image.shows(a + (b - a) * k, SHOWS_REACH * self.ppp, has))
    }

    /// Each display triangle's face, worked out once per upload.
    fn triangle_faces(&mut self) -> &[u32] {
        let mesh = self.scene.active().map(|o| &o.mesh);
        self.triangle_face
            .get_or_insert_with(|| mesh.map_or_else(Vec::new, selection::triangle_faces))
    }

    /// The face-ID image of the view as it is now, drawn again if the view,
    /// the canvas size or the mesh has changed since the last one. `None`
    /// without the shader-drawn display.
    fn id_image(&mut self) -> Option<&IdImage> {
        self.sync();
        let width = (self.rect.width() * self.ppp).round().max(1.0) as u32;
        let height = (self.rect.height() * self.ppp).round().max(1.0) as u32;
        let aspect = f64::from(width) / f64::from(height);
        let key: IdKey = (
            self.camera.view_proj(aspect, DVec3::ZERO).to_cols_array(),
            width,
            height,
            self.uploads,
        );
        if self.ids.as_ref().is_none_or(|(k, _)| *k != key) {
            let rs = self.render_state.as_ref()?;
            let renderer = self.renderer.as_mut()?;
            let started = std::time::Instant::now();
            let ids = renderer.face_ids(&rs.device, &rs.queue, &self.camera, width, height)?;
            log::debug!(
                "select: face ids {width} × {height} in {} ms",
                started.elapsed().as_millis()
            );
            self.ids = Some((key, IdImage { width, height, ids }));
        }
        self.ids.as_ref().map(|(_, image)| image)
    }

    /// The Trim tools on the canvas: a box or lasso dragged, a line
    /// dragged, or a polyline clicked; the shape finished goes to the shell
    /// ([`Self::take_trim`]).
    fn trim_input(&mut self, ui: &Ui, response: &egui::Response) {
        use crate::trim::{TrimShape, TrimTool, box_loop, pixels};
        let Some(tool) = self.trim else {
            return;
        };
        if self.nav != NavTool::None || self.scene.active.is_none() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.cancel_drag();
            return;
        }
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let primary = egui::PointerButton::Primary;
        let mut done: Option<Vec<Pos2>> = None;
        if tool == TrimTool::Polyline {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
                self.polyline.pop();
            }
            let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            if response.clicked_by(primary)
                && let Some(p) = pointer
            {
                let on_first = self.polyline.first().is_some_and(|f| {
                    (p - *f).length() <= POLYLINE_CLOSE && self.polyline.len() >= 3
                });
                if on_first {
                    done = Some(std::mem::take(&mut self.polyline));
                } else {
                    self.polyline.push(p);
                }
            }
            if enter && self.polyline.len() >= 3 {
                done = Some(std::mem::take(&mut self.polyline));
            }
        } else {
            if response.drag_started_by(primary) {
                let from = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
                self.trim_drag = Some(vec![from]);
            }
            if response.dragged_by(primary)
                && tool == TrimTool::Lasso
                && let (Some(p), Some(points)) = (pointer, &mut self.trim_drag)
                && points
                    .last()
                    .is_none_or(|q| (p - *q).length() >= LASSO_STEP)
            {
                points.push(p);
            }
            if response.drag_stopped_by(primary)
                && let Some(mut points) = self.trim_drag.take()
            {
                let to = pointer.unwrap_or(points[0]);
                done = Some(match tool {
                    TrimTool::Box => box_loop(points[0], to),
                    TrimTool::Line => vec![points[0], to],
                    _ => {
                        points.push(to);
                        points
                    }
                });
            }
        }
        if let Some(points) = done {
            self.trim_done = Some(TrimShape {
                tool,
                points: pixels(&points, self.ppp),
                flip: ctrl,
                camera: self.camera,
                rect: self.rect,
                ppp: self.ppp,
            });
        }
    }

    /// Insert Mesh's click: where on the active object, for the shell
    /// ([`Self::take_insert`]).
    fn insert_input(&mut self, ui: &Ui, response: &egui::Response) {
        if !self.insert || self.nav != NavTool::None || self.scene.active.is_none() {
            return;
        }
        if !response.clicked_by(egui::PointerButton::Primary) {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let (ndc, aspect) = (self.ndc(pos), self.aspect());
        self.insert_done = Some(self.surface_hit_normal(ndc, aspect).map(|(point, normal)| {
            crate::insert::Placement {
                point,
                normal,
                right: self.camera.right(),
            }
        }));
    }

    /// Curve Insert's drag: the surface under the pointer gathered as it
    /// moves, for the shell ([`Self::take_curve`]).
    fn curve_input(&mut self, ui: &Ui, response: &egui::Response) {
        if !self.curve || self.nav != NavTool::None || self.scene.active.is_none() {
            return;
        }
        if self.curve_drag.is_some()
            && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.cancel_drag();
            return;
        }
        let primary = egui::PointerButton::Primary;
        let starting = response.drag_started_by(primary);
        if starting {
            self.curve_drag = Some((Vec::new(), Vec::new()));
        }
        let pointer = ui.input(|i| i.pointer.interact_pos());
        if (response.dragged_by(primary) || starting)
            && let Some(p) = pointer
            && let Some((screen, _)) = &self.curve_drag
        {
            let at = if screen.is_empty() {
                ui.input(|i| i.pointer.press_origin()).unwrap_or(p)
            } else {
                p
            };
            if screen
                .last()
                .is_none_or(|q| (at - *q).length() >= CURVE_STEP)
            {
                let hit = self.surface_hit_normal(self.ndc(at), self.aspect());
                if let Some((screen, points)) = &mut self.curve_drag {
                    screen.push(at);
                    if let Some(h) = hit {
                        points.push(h);
                    }
                }
            }
        }
        if response.drag_stopped_by(primary)
            && let Some((_, mut points)) = self.curve_drag.take()
        {
            if let Some(p) = pointer
                && let Some(h) = self.surface_hit_normal(self.ndc(p), self.aspect())
            {
                points.push(h);
            }
            self.curve_done = Some(points);
        }
    }

    /// Draws the Curve Insert stroke being dragged.
    fn draw_curve(&self, ui: &Ui) {
        let Some((screen, _)) = &self.curve_drag else {
            return;
        };
        let mut line = screen.clone();
        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
            line.push(p);
        }
        if line.len() > 1 {
            ui.painter_at(self.rect)
                .add(egui::Shape::line(line, Stroke::new(1.5, SHAPE)));
        }
    }

    /// The nearest point of the active object along the cursor ray through
    /// `ndc` and the surface's normal there, turned toward the eye; once
    /// its BVH is built and no sculpting session holds it.
    fn surface_hit_normal(&self, ndc: DVec2, aspect: f64) -> Option<(DVec3, DVec3)> {
        if self.sculpting.session_id().is_some() {
            return None;
        }
        let (mesh, pick) = (self.edit_mesh()?, self.pick.as_ref()?);
        let (mut origin, dir) = self.camera.ray(ndc, aspect);
        if self.camera.projection == Projection::Parallel {
            origin -= dir * pick.reach;
        }
        let hit = pick
            .bvh
            .ray_cast(mesh.positions(), &pick.triangles, origin, dir)?;
        let t = hit.triangle as usize * 3;
        let p = |k: usize| {
            let q = mesh.positions()[pick.triangles[t + k] as usize];
            DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
        };
        let n = (p(1) - p(0)).cross(p(2) - p(0)).try_normalize()?;
        Some((hit.point, if n.dot(dir) > 0.0 { -n } else { n }))
    }

    /// The active object's surface under `ndc` as a point and the display
    /// triangle it lies on, for a measurement's anchor; `None` during a
    /// sculpting session (the raw mesh is not current then), as Insert and
    /// Curve Insert are.
    fn measure_hit(&self, ndc: DVec2, aspect: f64) -> Option<(DVec3, u32)> {
        if self.sculpting.session_id().is_some() {
            return None;
        }
        let (mesh, pick) = (self.edit_mesh()?, self.pick.as_ref()?);
        let (mut origin, dir) = self.camera.ray(ndc, aspect);
        if self.camera.projection == Projection::Parallel {
            origin -= dir * pick.reach;
        }
        let hit = pick
            .bvh
            .ray_cast(mesh.positions(), &pick.triangles, origin, dir)?;
        Some((hit.point, hit.triangle))
    }

    /// A measurement tool's click: places a point on the active object.
    /// Distance takes two points, Caliper one. Esc clears a Distance waiting
    /// for its second point.
    fn measure_input(&mut self, ui: &Ui, response: &egui::Response) {
        use crate::measure::{Anchor, MeasureKind, Measurement};
        let Some(kind) = self.measure else { return };
        if self.nav != NavTool::None || self.scene.active.is_none() {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.measure_pending = None;
            return;
        }
        if !response.clicked_by(egui::PointerButton::Primary) {
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let Some((point, tri)) = self.measure_hit(self.ndc(pos), self.aspect()) else {
            return;
        };
        // Build the anchor while only reading the mesh fields.
        let anchor = match (self.pick.as_ref(), edit_mesh_of(&self.scene, &self.cage)) {
            (Some(p), Some(mesh)) => Anchor::new(point, tri, mesh.positions(), &p.triangles),
            _ => return,
        };
        let complete = match kind {
            MeasureKind::Caliper => Some(Measurement::caliper(anchor)),
            MeasureKind::Distance => match self.measure_pending.take() {
                None => {
                    self.measure_pending = Some(anchor);
                    None
                }
                Some(first) => Some(Measurement::distance(first, anchor)),
            },
        };
        if let Some(mut m) = complete {
            if let (Some(p), Some(mesh)) =
                (self.pick.as_ref(), edit_mesh_of(&self.scene, &self.cage))
            {
                m.resolve(mesh.positions(), &p.triangles, &p.bvh);
            }
            self.measurements.push(m);
        }
    }

    /// Keeps the measurements with the surface: cleared when the active
    /// object changes, otherwise re-resolved whenever the scene has changed
    /// since (so the readings follow each stroke), once the picking is ready.
    fn sync_measurements(&mut self) {
        if self.scene.active != self.measure_active {
            self.measure_active = self.scene.active;
            self.measurements.clear();
            self.measure_pending = None;
            self.measure_at = self.revision;
            return;
        }
        if self.measure_at == self.revision || self.measurements.is_empty() {
            self.measure_at = self.revision;
            return;
        }
        // Disjoint field borrows: the mesh (scene, cage) and picking are read
        // while the measurements are rewritten.
        let mesh = edit_mesh_of(&self.scene, &self.cage);
        if let (Some(p), Some(mesh)) = (self.pick.as_ref(), mesh) {
            for m in &mut self.measurements {
                m.resolve(mesh.positions(), &p.triangles, &p.bvh);
            }
            self.measure_at = self.revision;
        }
    }

    /// Draws the measurements: the jaws, their ends, the reading on a pill,
    /// and the pending first point of a Distance with a line to the cursor.
    fn draw_measurements(&self, ui: &Ui) {
        if self.measurements.is_empty() && self.measure_pending.is_none() {
            return;
        }
        let painter = ui.painter_at(self.rect);
        let font = egui::FontId::proportional(13.0);
        let dot = |p: Pos2| {
            painter.circle_filled(p, 3.0, MEASURE);
            painter.circle_stroke(p, 3.0, Stroke::new(1.0, Color32::from_gray(25)));
        };
        for m in &self.measurements {
            let pts: Vec<Pos2> = m.jaws().iter().filter_map(|&p| self.project(p)).collect();
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.5, MEASURE)));
            }
            for &p in &pts {
                dot(p);
            }
            let Some(at) = self.project(m.label_at()) else {
                continue;
            };
            let text = match m.value() {
                Some(v) => format!("{v:.2} mm"),
                None => "No Far Wall".to_owned(),
            };
            let galley = painter.layout_no_wrap(text, font.clone(), Color32::BLACK);
            let size = galley.size() + egui::vec2(10.0, 4.0);
            let box_rect = Rect::from_center_size(at - egui::vec2(0.0, 12.0), size);
            painter.rect_filled(box_rect, 4.0, Color32::from_white_alpha(235));
            painter.rect_stroke(
                box_rect,
                4.0,
                Stroke::new(1.0, Color32::from_gray(110)),
                egui::StrokeKind::Inside,
            );
            painter.galley(
                box_rect.center() - galley.size() * 0.5,
                galley,
                Color32::BLACK,
            );
        }
        if let Some(a) = &self.measure_pending
            && let Some(p) = self.project(a.world())
        {
            if let Some(c) = ui
                .input(|i| i.pointer.hover_pos())
                .filter(|c| self.rect.contains(*c))
            {
                painter.add(egui::Shape::line(vec![p, c], Stroke::new(1.0, MEASURE)));
            }
            dot(p);
        }
    }

    /// Draws the Trim shape being made.
    fn draw_trim(&self, ui: &Ui) {
        use crate::trim::TrimTool;
        let Some(tool) = self.trim else { return };
        let painter = ui.painter_at(self.rect);
        let stroke = Stroke::new(1.0, SHAPE);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        let mut line: Vec<Pos2> = match tool {
            TrimTool::Polyline => self.polyline.clone(),
            _ => self.trim_drag.clone().unwrap_or_default(),
        };
        if line.is_empty() {
            return;
        }
        if let Some(p) = pointer {
            match tool {
                TrimTool::Box => line = crate::trim::box_loop(line[0], p),
                TrimTool::Line => line = vec![line[0], p],
                _ => line.push(p),
            }
        }
        if tool != TrimTool::Line
            && let Some(&first) = line.first()
        {
            line.push(first);
        }
        if tool == TrimTool::Polyline
            && let Some(&first) = self.polyline.first()
        {
            painter.circle_stroke(first, POLYLINE_CLOSE, stroke);
        }
        painter.add(egui::Shape::line(line, stroke));
    }

    /// Draws the select shapes over the canvas: the box or lasso being
    /// dragged, and Select Circle's brush at the cursor.
    fn draw_select(&self, ui: &Ui, response: &egui::Response) {
        let Some(tool) = self.select else { return };
        let painter = ui.painter_at(self.rect);
        let stroke = Stroke::new(1.0, SHAPE);
        let pointer = ui.input(|i| i.pointer.interact_pos());
        match &self.drag {
            Some(Drag::Box(from, _)) => {
                if let Some(to) = pointer {
                    painter.rect_stroke(
                        Rect::from_two_pos(*from, to),
                        0.0,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }
            }
            Some(Drag::Lasso(points, _)) => {
                let mut line = points.clone();
                if let Some(p) = pointer {
                    line.push(p);
                }
                if let Some(&first) = line.first() {
                    line.push(first);
                }
                painter.add(egui::Shape::line(line, stroke));
            }
            Some(Drag::Move { anchor, .. }) => {
                // The move's guide: from the grab to the pointer (on large
                // meshes it is all that shows until the button is let go).
                if let (Some(from), Some(to)) = (self.lens().screen_of(*anchor), pointer) {
                    painter.line_segment([from, to], stroke);
                    painter.circle_stroke(from, 3.0, stroke);
                }
            }
            _ => {}
        }
        if tool == SelectTool::Circle
            && (response.hovered() || self.drag.is_some())
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
        {
            painter.circle_stroke(p, self.circle_diameter * 0.5, stroke);
        }
    }
}

/// The edges among `edges` (each with its ends on screen) that `shape`
/// takes: with `crossing`, those touching it; otherwise those with both
/// ends inside, or with `fall_back` and none such, those touching it, as
/// Blender's Box and Lasso take edges.
fn pick_edges(
    edges: impl Iterator<Item = ([u32; 2], Pos2, Pos2)>,
    shape: &Shape,
    crossing: bool,
    fall_back: bool,
) -> Vec<[u32; 2]> {
    let edges: Vec<_> = edges.collect();
    let touching = || {
        edges
            .iter()
            .filter(|(_, a, b)| shape.crosses(*a, *b))
            .map(|(e, ..)| *e)
            .collect()
    };
    if crossing {
        return touching();
    }
    let inside: Vec<[u32; 2]> = edges
        .iter()
        .filter(|(_, a, b)| shape.contains(*a) && shape.contains(*b))
        .map(|(e, ..)| *e)
        .collect();
    if inside.is_empty() && fall_back {
        touching()
    } else {
        inside
    }
}

/// What picking needs of the active object.
struct Pick {
    /// Display triangles, three point indices each.
    triangles: Vec<u32>,
    /// The BVH over them.
    bvh: TriangleBvh,
    /// The mesh box's diagonal, mm: how far a parallel view's ray starts
    /// back.
    reach: f64,
}

/// The colour of a cutter's wire: a mid grey, so a fine cutter does not read as a solid blot.
const WIRE: [f32; 4] = [0.3, 0.3, 0.3, 1.0];

/// `mesh`'s edges, each once, as lines relative to `origin` (0.0.40).
fn wire_lines(mesh: &RawMesh, origin: DVec3) -> Vec<werks_render::lines::LineVertex> {
    let mut edges: Vec<[u32; 2]> = Vec::new();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c = mesh.face(f);
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            edges.push([a.min(b), a.max(b)]);
        }
    }
    edges.sort_unstable();
    edges.dedup();
    let at = |v: u32| {
        let p = mesh.positions()[v as usize];
        DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
    };
    edges
        .iter()
        .flat_map(|&[a, b]| {
            [a, b].map(|v| werks_render::lines::LineVertex {
                position: werks_render::lines::rel(at(v), origin),
                color: WIRE,
                along: 0.0,
                dashed: 0.0,
            })
        })
        .collect()
}

/// The active object's mesh as the select tools see it: its edit cage
/// when it has one, else its own mesh.
fn edit_mesh_of<'a>(
    scene: &'a Scene,
    cage: &'a Option<(usize, std::sync::Arc<RawMesh>)>,
) -> Option<&'a RawMesh> {
    let active = scene.active?;
    match cage {
        Some((place, mesh)) if *place == active => Some(mesh.as_ref()),
        _ => scene.active().map(|o| &o.mesh),
    }
}

/// Builds `mesh`'s BVH on a worker thread; the result arrives on the
/// returned channel. Dropping the channel lets the result fall away.
fn build_pick(mesh: &RawMesh) -> Receiver<Pick> {
    let (send, receive) = channel();
    let points = mesh.positions().to_vec();
    let triangles = mesh.triangles();
    let reach = mesh.bounds().map_or(0.0, |(lo, hi)| {
        let d = |i: usize| f64::from(hi[i]) - f64::from(lo[i]);
        (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
    }) * 2.0;
    std::thread::spawn(move || {
        let started = std::time::Instant::now();
        let bvh = TriangleBvh::build(&points, &triangles);
        log::info!(
            "pick: BVH over {} triangles in {} ms, {} MB",
            bvh.triangle_count(),
            started.elapsed().as_millis(),
            bvh.bytes() / 1_000_000
        );
        let _ = send.send(Pick {
            triangles,
            bvh,
            reach,
        });
    });
    receive
}

/// The pie entry the cursor points at, outside the dead zone.
/// Whether `key` went up this frame.
fn released(ui: &Ui, key: Key) -> bool {
    ui.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, egui::Event::Key { key: k, pressed: false, .. } if *k == key))
    })
}

fn pie_choice(centre: Pos2, cursor: Pos2) -> Option<usize> {
    let d = cursor - centre;
    if d.length() < PIE_DEAD {
        return None;
    }
    // Screen y grows downward; the pie's angles are counter-clockwise, y up.
    let deg = (-d.y).atan2(d.x).to_degrees().rem_euclid(360.0);
    Some(((deg + 22.5) / 45.0) as usize % 8)
}

/// Points a wheel line moves, for Shift and Ctrl with the wheel.
const WHEEL_LINE: f32 = 50.0;

/// What a wheel or two-finger drag does with a modifier held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WheelMove {
    Orbit,
    Pan,
}

/// Ctrl with the wheel or a two-finger drag pans, Shift orbits (SD-SW-016;
/// Ctrl wins with both); with neither, it zooms (`None`).
fn wheel_move(shift: bool, ctrl: bool) -> Option<WheelMove> {
    if ctrl {
        Some(WheelMove::Pan)
    } else if shift {
        Some(WheelMove::Orbit)
    } else {
        None
    }
}

/// What a middle drag does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MiddleDrag {
    Orbit,
    Pan,
}

/// A middle drag pans with Shift held or the right button down as well
/// (middle + right, Overwatch, Tuesday 17 November 2026); else it orbits.
fn middle_drag(shift: bool, right: bool) -> MiddleDrag {
    if shift || right {
        MiddleDrag::Pan
    } else {
        MiddleDrag::Orbit
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn snaps_move_the_cursor_and_hand_over_moves_but_not_on_a_volume() {
        use crate::pivot::Snap;
        use werks_mesh::scene::{Scene, SceneObject};
        let mut mesh = werks_mesh::test_meshes::quad_box(10.0);
        for f in 0..mesh.face_count() {
            mesh.set_selected(f, true);
        }
        let points = werks_mesh::selection::moving_points(&mesh);
        let median = werks_mesh::selection::median(&mesh, &points).unwrap();
        let mut c = super::Canvas::new(None);
        c.set_scene(Scene {
            objects: vec![SceneObject::new(mesh.clone())],
            active: Some(0),
            ..Scene::default()
        });
        c.snap(Snap::CursorToSelected);
        assert_eq!(c.cursor(), median);
        c.set_cursor([50.0, 0.0, 0.0]);
        c.snap(Snap::SelectionToCursorKeep);
        let edit = c.take_move().expect("a move to hand over");
        assert_eq!(edit.moved.len(), points.len());
        // No active element yet: Cursor to Active is refused.
        c.snap(Snap::CursorToActive);
        assert_eq!(c.take_note(), Some("There Is No Active Element"));
        c.snap(Snap::CursorToWorldOrigin);
        assert_eq!(c.cursor(), [0.0; 3]);
        // A volume object: the cursor still goes, the points do not.
        let mut object = SceneObject::new(mesh);
        object.volume = Some(Box::new(werks_mesh::field::Field {
            voxel: 1.0,
            origin: [0.0; 3],
            base: [0; 3],
            dims: [0; 3],
            slots: Vec::new(),
            bricks: Vec::new(),
        }));
        c.set_scene(Scene {
            objects: vec![object],
            active: Some(0),
            ..Scene::default()
        });
        c.snap(Snap::SelectionToCursor);
        assert!(c.take_move().is_none());
        assert_eq!(
            c.take_note(),
            Some("Make It A Surface First: Volume To Surface")
        );
        c.snap(Snap::CursorToSelected);
        assert_eq!(c.cursor(), median);
    }

    #[test]
    fn shift_scroll_orbits_and_ctrl_scroll_pans() {
        use super::{WheelMove, wheel_move};
        assert_eq!(wheel_move(false, false), None, "the plain wheel zooms");
        assert_eq!(wheel_move(true, false), Some(WheelMove::Orbit));
        assert_eq!(wheel_move(false, true), Some(WheelMove::Pan));
        assert_eq!(wheel_move(true, true), Some(WheelMove::Pan));
    }

    #[test]
    fn middle_orbits_and_middle_with_right_or_shift_pans() {
        use super::{MiddleDrag, middle_drag};
        assert_eq!(middle_drag(false, false), MiddleDrag::Orbit);
        assert_eq!(middle_drag(false, true), MiddleDrag::Pan);
        assert_eq!(middle_drag(true, false), MiddleDrag::Pan);
        assert_eq!(middle_drag(true, true), MiddleDrag::Pan);
    }

    use super::*;

    #[test]
    fn pie_choice_follows_the_cursor_direction() {
        let c = pos2(100.0, 100.0);
        assert_eq!(pie_choice(c, pos2(105.0, 100.0)), None, "dead zone");
        assert_eq!(pie_choice(c, pos2(200.0, 100.0)), Some(0), "east: Right");
        assert_eq!(pie_choice(c, pos2(100.0, 0.0)), Some(2), "north: Top");
        assert_eq!(pie_choice(c, pos2(0.0, 100.0)), Some(4), "west: Left");
        assert_eq!(pie_choice(c, pos2(100.0, 200.0)), Some(6), "south: Bottom");
        assert_eq!(pie_choice(c, pos2(200.0, 200.0)), Some(7), "south-east");
    }

    #[test]
    fn pie_matches_blenders_layout() {
        let labels: Vec<_> = PIE.iter().map(|p| p.0).collect();
        assert_eq!(
            labels,
            [
                "Right",
                "Back",
                "Top",
                "Front",
                "Left",
                "Iso",
                "Bottom",
                "Zoom Extents"
            ]
        );
    }
}
