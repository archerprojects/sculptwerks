//! SculptWerks — UI layout shell | v0.0.69 | Wednesday 23 December 2026
//!
//! The application layout (production notes §2 item 7, §4.9):
//!
//! * **Top bar** — File, Edit, View and Help menus, opening downward (only
//!   settings sit in menus; operations sit in the panels); the display
//!   switch (Wireframe, Solid, Solid + Edges; Flat, Smooth or Matcap
//!   shading; X-Ray) centred; the save status at the right end: Save, then
//!   a dot (red never saved, yellow unsaved changes, green saved) whose
//!   hover names the file.
//! * **Bottom bar** — the status line: hints and messages, terse and
//!   capitalised.
//! * **Operations Bar** — a slim strip on the right or left window edge
//!   (View menu): the tabs from its top (Modifiers, Sculpt, Detail,
//!   Volume; `commands.rs`), and at its foot, beside Operation Inputs,
//!   the camera icons running up from the View Pie in the corner:
//!   Perspective / Parallel, Orbit, Pan, Zoom. A tab opens its panel over
//!   the canvas edge when the pointer rests on it or it is clicked; one
//!   panel shows at a time; clicking the open tab closes it.
//! * **Panels** — titled groups of tool buttons, an icon or a short label
//!   each, with the Select group pinned at the foot of every panel. View →
//!   Customise Toolbars lets buttons be dragged between groups or to the
//!   Hidden tray, groups be moved up and down, and groups float over the
//!   canvas as toolbars; the arrangements are kept in `settings.toml`
//!   (`panel_layout.rs`). Tools not built yet are greyed, with the hover
//!   text "not available yet".
//! * **Operation Inputs** — a fixed box in the canvas's bottom corner on the
//!   Operations Bar's side, where the open tool's values are typed; it says
//!   so while no tool needs any.
//! * **Objects list** — in the opposite bottom corner (View → Show Objects
//!   List): each object's eye (shown or hidden), padlock (locked or not)
//!   and name. A click on a name makes that object active, Ctrl-click
//!   picks several, a double-click renames; Combine puts the picked
//!   objects into one (`werks_mesh::scene`). Combine is one undo step;
//!   every change marks the file unsaved.
//! * **File** — New, Open… (Import… once the scene holds an object), Open
//!   Recent, Save, Save As…, Quit (`files.rs`): the native `.glb`, the
//!   owner check and Open With, and every format SculptWerks reads.
//! * **Statistics overlay** (as SketchSmith's and MeshForge's): plain lines
//!   in the canvas's top corner away from the Operations Bar: the active
//!   object's name, Faces, Points and Shells, its size and (closed) volume
//!   (`werks_mesh::statistics`, worked out on a worker when the scene
//!   changes), and the scene's Objects and Faces. The top bar's Statistics
//!   icon and View → Show Statistics turn it on and off. The volume is a
//!   readout; the production check is MeshForge's (production notes §2
//!   item 10).
//! * **Keys** — a tap of right Ctrl opens the last panel or hides the open
//!   one; a tap of right Alt opens the view pie at the cursor; Ctrl + Z and
//!   Ctrl + Shift + Z undo and redo.
//! * **Brushes** (M03) — Draw, Clay, Smooth and Grab in the Sculpt panel
//!   choose a brush (`sculpt.rs`); a second click puts it down. The chosen
//!   brush's settings fill Operation Inputs, kept in `settings.toml`.
//! * **Dynamic Topology** (0.0.8) — the switch in the Sculpt panel's
//!   Topology group; its detail and rake join Operation Inputs under the
//!   brush. Turned on for an object that is not all triangles, it asks
//!   first, and Yes makes the object triangles as one undo step; No turns
//!   it off again.
//! * **Symmetry and masking** (0.0.9) — Mirror X, Y and Z and Radial
//!   Symmetry are switches in the Sculpt panel's Symmetry group (the radial
//!   count and axis in Operation Inputs); Mask Expand is a canvas tool;
//!   Mask From Cavity, Curvature and Angle open in Operation Inputs with
//!   Apply; Clear Mask and Invert Mask act at once (once the object is
//!   ready to sculpt).
//! * **Brush Library** (0.0.12) — the Sculpt panel's Library group opens
//!   it in Operation Inputs: the built-in presets and those saved, each
//!   loaded with a click; the chosen brush saved under a name; saved ones
//!   renamed or deleted (after a question). Tips are read from it when a
//!   brush names one.
//! * **Selection** (0.0.13, transferred from MeshForge) — the Select
//!   group: Tweak, Select Box, Lasso and Circle, the select modes (Vertices,
//!   Edges, Faces; changing mode carries the selection over, as Blender),
//!   Select All, Select None and Invert, on the active object; the tool's
//!   mode and Select Circle's diameter in Operation Inputs. Each change is
//!   one undo step.
//! * **Construct** (0.0.18) — the Volume tab's Construct group: Primitives,
//!   Spline Sweep, Lathe and Split work on the canvas (`construct.rs`, the
//!   gizmo in `gizmo.rs`), their values in Operation Inputs with Apply
//!   (Enter on the canvas); Extract Shell opens in Operation Inputs. A
//!   shape joins the active volume object's field as one undo step; with
//!   no volume object active, Primitives, Spline Sweep and Lathe make a
//!   new one. Split and Extract Shell add objects, and undo as one step of
//!   the whole scene.
//! * **Hollow** (0.0.24) — the Volume tab's Hollow group: the active
//!   volume object made a shell with a closed cavity at the Wall
//!   (`werks_volume::hollow`), worked out on a worker, one undo step.
//!   Lattice Infill (0.0.25): the inside filled with a gyroid, Schwarz P or
//!   diamond sheet behind a solid shell, or openwork
//!   (`werks_volume::lattice`), the same way. The Uniformity Check
//!   (0.0.29): the active part against its material profile
//!   (`werks_mesh::uniformity`), on a worker; each finding's faces can be
//!   selected.
//! * **Pivot model** (0.0.30, SD-SW-010; `UI_STANDARD.md` §2) — the
//!   Pivot Point on the top bar after the display switch (and its `.`
//!   pie); under the vertex group window the Object group: **Transform**
//!   (Move, Rotate, Scale, Mirror typed in Operation Inputs, previewed as
//!   one undo step, Apply keeps it, Cancel takes it back;
//!   `werks_mesh::transform`), **Set Origin** (Blender's five) and **3D
//!   Cursor** (its place typed, and the snaps). Transform, Geometry to
//!   Origin and the snaps that move points are refused on a volume
//!   object. A change of origin is one undo step.
//! * **Object Boolean** (0.0.37, M09; production notes §4.5) — the Object group's
//!   last tool: Union, Difference or Intersect of the active object with
//!   the other shown objects checked as cutters, exact (`werks_boolean`),
//!   on a worker; the result takes the active object's place (its name,
//!   origin and profile kept; a surface), the cutters hidden unless Hide
//!   Cutters is off, one undo step of the whole scene. When the exact
//!   result is refused or not whole, a question offers it through the
//!   volume at a voxel typed (`werks_volume::boolean`).
//! * **Graft** (0.0.50, M11; production notes §2 item 18, §6 item 29) — the
//!   Sculpt tab's Modify group: the active volume object with the other
//!   shown objects checked as parts blended in by a polynomial smooth
//!   minimum of the fields over one Blend Radius, over the whole field with
//!   no locality test (`werks_volume::graft`), on a worker; the result takes
//!   the object's field, one undo step. Volume tier only — a surface active
//!   object is refused (Graft's surface half waits on MeshForge's modify
//!   engine).
//! * **Modifiers** (0.0.39, M10; production notes §4.4) — the Modifiers
//!   tab's stack window and add buttons, the picked modifier's values in
//!   Operation Inputs (`modifiers.rs`); every change to a stack is one undo
//!   step (a drag or a typed value, one step when it ends); Apply and Apply
//!   All bake into the object's mesh as one undo step (a volume object is
//!   asked first whether to leave its volume behind); Copy To… copies the
//!   picked modifier to the objects checked, one undo step of the scene.
//!   Each stack is worked out on a worker and drawn as it arrives; Export
//!   writes each object through its stack. The Boolean modifier (0.0.40)
//!   cuts with other objects checked by name, drawn as wire; when it is
//!   not exact, Apply asks Object Boolean's question to make it through
//!   the volume.
//! * **Vertex groups** (0.0.17) — their own **Vertex Groups** tab, last
//!   on the Operations Bar, the panel as Blender 4.0.2's vertex group
//!   window (`vgroups.rs`, the suite's UI standard §1): the list with
//!   padlocks, + − ▾ ▲ ▼, the filter and grip, Assign, Remove, Select,
//!   Deselect and the Weight slider; nothing in Operation Inputs. The
//!   Select group's Vertex Groups button opens the tab, and the procedure
//!   shows on the bottom line while it is open. View → Vertex Group Weights
//!   draws the active group's weights, with Zero Weights (None, Active,
//!   All). Each change is one undo step and marks the file unsaved, and a
//!   change to the groups ends the sculpting session.
//! * **The volume tier** (0.0.15) — the Volume tab's Convert group:
//!   Surface To Volume opens in Operation Inputs with the voxel size (the
//!   object's box diagonal over 200 to start) and Apply, and works on a
//!   worker; the object then carries its field and shows the field's
//!   surface (its vertex groups are left behind, as the surface is new).
//!   Volume To Surface lets the field go and keeps the surface. A Sculpt
//!   brush on a volume object asks first whether to make it a surface. Each
//!   is one undo step. The statistics overlay names a volume object's voxel
//!   size. The Add and Shape group's brushes (0.0.16) work on a volume
//!   object's field (`volume.rs`); chosen on a surface the bottom line says
//!   to make it a volume first. Each volume stroke is one undo step of the
//!   bricks it changed, kept when the sculpting session ends.
//! * **Undo** — one list for Combines, triangulations and strokes, the last on top. A
//!   stroke undoes while its sculpting session lasts; when the session
//!   ends its strokes drop out of the list, their work kept.
//!
//! Settings and the recent-files list are loaded at start and saved on
//! quit.

use std::sync::Arc;

use egui::{Align, Button, CentralPanel, Layout, Panel, ScrollArea, Ui, Vec2};
use werks_mesh::raw::RawMesh;
use werks_mesh::scene::{Scene, SceneObject};
use werks_mesh::statistics::{Statistics, statistics};
use werks_render::camera::Projection;

use crate::APP_NAME;
use crate::canvas::{Canvas, NavTool};
use crate::commands::{self, Command, TABS, ToolSlot};
use crate::files::{Event, Files};
use crate::icons;
use crate::keymap::{Action, Binding, Chord, Keymap, PenButton, Preset};
use crate::keys::TapKey;
use crate::panel_layout::{GroupLayout, PanelLayout};
use crate::paths::AppPaths;
use crate::recent::Recent;
use crate::settings::{DisplayMode, PanelSide, Settings, Shading};

/// Side of a panel's tool button, in points.
const TOOL_BUTTON_SIZE: f32 = 34.0;
/// Side of an icon button on the Operations Bar strip, in points.
const STRIP_BUTTON_SIZE: f32 = 26.0;
/// Where a newly floated toolbar appears (points), staggered per group.
const FLOAT_X: f32 = 120.0;
/// See [`FLOAT_X`].
const FLOAT_Y: f32 = 80.0;
/// Offset between newly floated toolbars, per group index.
const FLOAT_STAGGER: f32 = 24.0;
/// Width of a floating toolbar, in points.
const FLOAT_WIDTH: f32 = 200.0;
/// Width of the Operations Bar.
const TAB_BAR_WIDTH: f32 = 30.0;
/// How far a tab reaches onto the canvas, in points.
const TAB_PROTRUDE: f32 = 4.0;
/// Space between tabs, in points.
const TAB_GAP: f32 = 6.0;
/// Space before and after a tab's text, in points.
const TAB_TEXT_PAD: f32 = 10.0;
/// Corner radius of a tab's canvas side.
const TAB_RADIUS: u8 = 4;
/// A closed tab's fill.
const TAB_FILL: egui::Color32 = egui::Color32::from_gray(153);
/// A closed tab's fill under the pointer.
const TAB_HOVER: egui::Color32 = egui::Color32::from_gray(176);
/// A closed tab's text.
const TAB_TEXT: egui::Color32 = egui::Color32::from_gray(26);
/// How long the pointer rests on a tab before its panel opens.
const TAB_HOVER_SECS: f64 = 0.25;
/// A click this soon after the pointer opened a tab keeps it open.
const TAB_CLICK_GRACE_SECS: f64 = 0.6;
/// Panel slide time.
const PANEL_SLIDE_SECS: f32 = 0.15;
/// Panel width, in points.
const PANEL_WIDTH: f32 = 250.0;
/// How long a status-line message shows, in seconds.
const MESSAGE_SECS: f64 = 6.0;
/// The save-status dot for a file never saved.
const NEVER_SAVED: egui::Color32 = egui::Color32::from_rgb(220, 50, 47);
/// The save-status dot for unsaved changes.
const UNSAVED: egui::Color32 = egui::Color32::from_rgb(230, 180, 30);
/// The save-status dot for a file as opened or last saved.
const SAVED: egui::Color32 = egui::Color32::from_rgb(60, 170, 70);

/// What to open once the window is up.
pub enum Start {
    /// A file named on the command line: opened as File → Open would.
    File(std::path::PathBuf),
    /// A generated test mesh (`--test-mesh`), as an object of an unsaved
    /// scene.
    Mesh(Box<RawMesh>),
}

/// A Combine, kept so Undo can take it back: the objects as they were and
/// where they stood, and the active object before.
struct Combined {
    /// The objects' places in the list, lowest first.
    places: Vec<usize>,
    /// The objects as they were, in the same order.
    objects: Vec<SceneObject>,
    /// The active object before.
    active: Option<usize>,
}

/// One step Undo can take back.
enum UndoStep {
    /// A Combine.
    Combine(Combined),
    /// An object replaced (made triangles): its place and what it was.
    Replace(usize, Box<SceneObject>),
    /// A stroke of sculpting session `id`.
    Stroke(u64),
    /// A change of selection or vertex groups to the object at a place,
    /// held as a history of that one step.
    Edit(usize, Box<werks_mesh::history::History>),
    /// A volume stroke on the object at a place: its bricks before and
    /// after.
    Volume(usize, Box<werks_volume::grid::BrickEdit>),
    /// The whole scene as it was (Split and Extract Shell add objects).
    Scene(Box<werks_mesh::scene::Scene>),
    /// The material profiles as they were (0.0.27).
    Profiles(Box<werks_mesh::scene::ProfileState>),
    /// An object's origin as it was (0.0.30).
    Origin(usize, [f64; 3]),
    /// An object's modifier stack as it was (0.0.39).
    Stack(usize, Vec<werks_mesh::modifier::Modifier>),
}

// MeshForge d1685eb, shell/voxel.rs: wait for a slow worker, release
// a disconnected one and drain obsolete jobs before starting another.
type ModelState = (u64, u64);

fn worker_result<T>(
    rx: &std::sync::mpsc::Receiver<T>,
    ctx: &egui::Context,
    source: ModelState,
    current: ModelState,
) -> Option<Result<T, &'static str>> {
    use std::sync::mpsc::TryRecvError;
    match rx.try_recv() {
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            None
        }
        Err(TryRecvError::Disconnected) => Some(Err("Worker Stopped · Apply Again")),
        Ok(_) if source != current => Some(Err("Scene Changed · Apply Again")),
        Ok(value) => Some(Ok(value)),
    }
}

/// Hollow's or Lattice Infill's result on its way from the worker: the
/// field, its surface, the grid and surface for a volume brush, and what
/// the bottom line says; or what it says instead.
type Hollowing = std::sync::mpsc::Receiver<
    Result<
        (
            werks_mesh::field::Field,
            RawMesh,
            werks_volume::grid::Grid,
            werks_volume::extract::Surface,
            String,
        ),
        String,
    >,
>;

/// A boxed field → grid job for the volume worker (Hollow, Lattice, Graft).
type VolumeJob = Box<
    dyn FnOnce(&werks_mesh::field::Field) -> Result<(werks_volume::grid::Grid, String), String>
        + Send,
>;

/// A heavy volume job held back for the over-budget question (M12): the job
/// and all it needs to run once the question is answered.
struct PendingVolume {
    ctx: egui::Context,
    what: &'static str,
    place: usize,
    name: String,
    field: Box<werks_mesh::field::Field>,
    job: VolumeJob,
    /// Samples along the field's longest edge, and the budget it passed.
    edge: u64,
    budget: u64,
}

/// A subdivision held back for the over-budget question (M12, M08): the
/// active object's place and what the warning reports.
struct PendingSubdivide {
    place: usize,
    /// Triangles the new level would make, and the detail budget it passed.
    tris: u64,
    budget: u64,
}

/// A blank set of limits returns no report.
type Checking = std::sync::mpsc::Receiver<Option<werks_mesh::uniformity::Report>>;

/// A Boolean's result from the worker (0.0.37, M09).
enum BooleanDone {
    /// The exact Boolean: the result and its shells, or why not.
    Exact(Result<(werks_boolean::boolean::Booleaned, usize), &'static str>),
    /// Through the volume: the field and its surface; `None` with nothing
    /// to fill.
    Volume(Option<(werks_mesh::field::Field, RawMesh)>),
    /// A Trim (0.0.45): its solid and what came of it, or why not.
    Trim(Result<(RawMesh, TrimOutcome), String>),
}

/// What a Trim's worker made of its solid.
enum TrimOutcome {
    /// Join: the object with the piece as its own shell.
    Joined(Box<RawMesh>),
    /// Cut or Extrude: the exact Boolean, and its shells.
    Exact(Box<Result<(werks_boolean::boolean::Booleaned, usize), &'static str>>),
}

/// The part Insert Mesh last placed, while Scale, Turn and Offset may
/// still change it (0.0.46).
struct LastInsert {
    /// The new object's place.
    place: usize,
    /// Where it went.
    at: crate::insert::Placement,
    /// The part, as read.
    part: Arc<RawMesh>,
    /// The symmetry's maps when it was placed.
    copies: Vec<werks_geom::DMat3>,
    /// The canvas's revision after the last change made here: any other
    /// change ends adjusting.
    revision: u64,
}

/// The curve Curve Insert last drew, while its values may still change it
/// (0.0.47).
struct LastCurve {
    /// The new object's place.
    place: usize,
    /// The stroke: the surface's points and normals.
    stroke: Vec<(werks_geom::DVec3, werks_geom::DVec3)>,
    /// The symmetry's maps when it was drawn.
    copies: Vec<werks_geom::DMat3>,
    /// The canvas's revision after the last change made here.
    revision: u64,
}

/// A Trim's solid and how it combines, kept for the volume question.
struct TrimJob {
    /// The solid.
    piece: RawMesh,
    /// How it combines with the object through the volume.
    combine: werks_volume::boolean::Combine,
    /// The mode's name, for the bottom line.
    name: &'static str,
}

/// A Boolean at work: the active object's place, the cutters' places,
/// the scene's revision when it began, and the result to come.
struct Booleaning {
    place: usize,
    cutters: Vec<usize>,
    revision: ModelState,
    receive: std::sync::mpsc::Receiver<BooleanDone>,
    /// A Boolean modifier being applied: its place in the stack and its
    /// operation (0.0.40).
    modifier: Option<(usize, werks_mesh::modifier::BooleanOperation)>,
    /// A Trim, in place of cutters (0.0.45).
    trim: Option<TrimJob>,
}

/// The exact Boolean was not whole: the question whether to make it
/// through the volume, with the voxel typed.
struct BooleanAsk {
    revision: ModelState,
    place: usize,
    cutters: Vec<usize>,
    reason: String,
    voxel: f64,
    /// A Boolean modifier being applied (0.0.40).
    modifier: Option<(usize, werks_mesh::modifier::BooleanOperation)>,
    /// A Trim, in place of cutters (0.0.45).
    trim: Option<TrimJob>,
}

type Volumizing = std::sync::mpsc::Receiver<
    Option<(
        werks_mesh::field::Field,
        RawMesh,
        werks_volume::grid::Grid,
        werks_volume::extract::Surface,
    )>,
>;

/// One step Redo can do again.
enum RedoStep {
    /// A Combine, by its places.
    Combine(Vec<usize>),
    /// An object replaced: its place and what it became.
    Replace(usize, Box<SceneObject>),
    /// A stroke of sculpting session `id`.
    Stroke(u64),
    /// A change of selection or vertex groups.
    Edit(usize, Box<werks_mesh::history::History>),
    /// A volume stroke.
    Volume(usize, Box<werks_volume::grid::BrickEdit>),
    /// The whole scene as it became.
    Scene(Box<werks_mesh::scene::Scene>),
    /// The material profiles as they became.
    Profiles(Box<werks_mesh::scene::ProfileState>),
    /// An object's origin as it became.
    Origin(usize, [f64; 3]),
    /// An object's modifier stack as it became.
    Stack(usize, Vec<werks_mesh::modifier::Modifier>),
}

/// UI state for the layout shell.
pub struct Shell {
    paths: AppPaths,
    settings: Settings,
    /// The active keymap, loaded from `settings.keymap` (0.0.67, M13).
    keymap: Keymap,
    /// The action whose key the Keys editor is waiting for, if any.
    keymap_capture: Option<Action>,
    /// The pen's button mask last seen, to catch barrel-button presses
    /// (0.0.69, M13).
    pen_buttons: u32,
    recent: Recent,
    canvas: Canvas,
    quit_requested: bool,
    /// The window was asked to close; the File menu decides on the next
    /// frame (it may ask to save first).
    close_requested: bool,
    show_about: bool,
    performance: crate::performance::Performance,
    show_preferences: bool,
    /// Boolean is open in Operation Inputs (0.0.37, M09).
    boolean_open: bool,
    /// The objects checked as cutters, by place.
    boolean_cutters: std::collections::BTreeSet<usize>,
    /// A Boolean at work.
    booleaning: Option<Booleaning>,
    /// The volume question after an exact Boolean that was not whole.
    boolean_ask: Option<BooleanAsk>,
    /// Export Canvas Image's window is open (SD-SW-008).
    image_open: bool,
    /// Export Canvas Image's file being written: what to say when done.
    image_writing: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    /// Autosave and crash recovery (`autosave.rs`, 0.0.31, SD-SW-006).
    autosave: crate::autosave::Autosave,
    /// The document revision last copied, including non-geometric edits.
    autosaved: Option<u64>,
    /// When the next copy falls due.
    autosave_due: Option<std::time::Instant>,
    /// Copies crashed sessions left, waiting for the recovery question.
    recover: Vec<crate::autosave::Recovery>,
    /// The copy being read for recovery, retained until replaced.
    recovering: Option<crate::autosave::Recovery>,
    /// Edit → Material Profiles… (0.0.27).
    profiles_window: crate::profiles::ProfilesWindow,
    /// Edit → Pen…: the window, and the pen reader behind it.
    show_pen: bool,
    pen: crate::pen::PenPanel,
    /// A pen setting changed and is not yet saved (saved once the pointer
    /// is up, not on every step of a drag).
    pen_unsaved: bool,
    /// View → Smooth Angle while it is being dragged: taken into the
    /// settings, and the meshes sent again, when the drag ends.
    smooth_angle_edit: f32,
    /// The panel arrangements: the Select group's, then each tab's
    /// (`commands::layout_name`).
    layouts: Vec<PanelLayout>,
    /// View → Customise Toolbars is on.
    customising: bool,
    /// The Operations Bar's rectangle this frame.
    strip: egui::Rect,
    /// Each tab's rectangle and label this frame, in tab order.
    tab_layout: Vec<(egui::Rect, Arc<egui::Galley>)>,
    /// The tab whose panel is showing or sliding away.
    shown_tab: u8,
    /// The tab under the pointer and since when (seconds), for opening on a
    /// resting pointer.
    tab_hover: Option<(u8, f64)>,
    /// When a tab was last opened (seconds).
    tab_opened_at: f64,
    /// The File menu: the current file, and the work it runs.
    files: Files,
    /// A message for the status line, and when it was set (seconds).
    message: Option<(String, f64)>,
    /// The frame's time, seconds, for messages set outside `ui`.
    now: f64,
    /// The active object's figures, and the scene revision they are of.
    stats: Option<(u64, Statistics)>,
    /// Figures being worked out on a worker, for a scene revision.
    stats_running: Option<(u64, std::sync::mpsc::Receiver<Statistics>)>,
    /// The scene's objects and faces, and the revision they are of.
    totals: (u64, usize, usize),
    /// Objects picked in the Objects list for Combine, by place.
    picked: Vec<usize>,
    /// The object being renamed, and the name typed so far.
    renaming: Option<(usize, String)>,
    /// Steps Undo can take back, the last on top.
    undo: Vec<UndoStep>,
    /// Steps taken back that Redo can do again.
    redo: Vec<RedoStep>,
    /// A brush setting changed in Operation Inputs and not yet saved (saved
    /// once the pointer is up).
    brush_unsaved: bool,
    /// The mask from the surface open in Operation Inputs.
    mask_from: Option<crate::sculpt::MaskSource>,
    /// A mask operation waiting for the object to be ready to sculpt.
    pending_mask: Option<crate::sculpt::MaskOp>,
    /// Shrinkwrap Mode's target, by object name, for the session (0.0.44).
    wrap_target: String,
    /// Scene Project's targets by name, for the session; `None` for every
    /// shown object (0.0.44).
    project_targets: Option<Vec<String>>,
    /// Surface To Volume is open in Operation Inputs, with the voxel size
    /// typed (mm; `None` until set for the active object).
    to_volume: Option<Option<f64>>,
    /// Extract Shell is open in Operation Inputs (0.0.18).
    extract_open: bool,
    /// Graft is open in Operation Inputs (volume half; 0.0.50).
    graft_open: bool,
    /// The objects checked as Graft's parts, by place (0.0.50).
    graft_revision: u64,
    graft_parts: std::collections::BTreeSet<usize>,
    /// Hollow is open in Operation Inputs (0.0.24).
    hollow_open: bool,
    /// Lattice Infill is open in Operation Inputs (0.0.25).
    lattice_open: bool,
    /// The Uniformity Check is open in Operation Inputs (0.0.29).
    uniformity_open: bool,
    /// Transform's values are open in Operation Inputs (0.0.30).
    transform_open: bool,
    /// Transform's values, this session.
    transform: werks_mesh::transform::Transform,
    /// A Transform preview is applied: the undo list's length after it,
    /// and the Pivot Point and 3D cursor it was made with.
    transform_preview: Option<(usize, crate::pivot::PivotPoint, [f64; 3])>,
    /// Set Origin's choices are open in Operation Inputs (0.0.30).
    origin_open: bool,
    /// The 3D cursor's fields are open in Operation Inputs (0.0.30).
    cursor_open: bool,
    /// The Uniformity Check at work: the part's place and the result.
    checking: Option<(usize, ModelState, Checking)>,
    /// Only the checked revision can display or select findings.
    checked: Option<(usize, ModelState, werks_mesh::uniformity::Report)>,
    /// Hollow or Lattice Infill at work: the object's place, and the
    /// result.
    hollowing: Option<(usize, ModelState, Hollowing)>,
    /// A heavy volume job held back for the over-budget question (M12).
    pending_volume: Option<PendingVolume>,
    /// A subdivision held back for the over-budget question: the object's
    /// place, the triangle estimate and the detail budget (M12, M08).
    pending_subdivide: Option<PendingSubdivide>,
    /// The place last warned over the surface budget, so the bottom-line
    /// warning fires once per object rather than every frame (M12).
    budget_warned: Option<usize>,
    /// Surface To Volume at work: the object's place, and the result.
    volumizing: Option<(usize, ModelState, Volumizing)>,
    /// The Modifiers tab's stack window (0.0.39).
    stack_panel: crate::modifiers::StackPanel,
    /// The object the stack window's pick belongs to.
    stack_object: Option<usize>,
    /// Works the stacks out (0.0.39).
    evaluator: crate::modifiers::Evaluator,
    /// A stack being changed by a drag or typing: its object and the
    /// stack before, one undo step when the change ends.
    stack_before: Option<(usize, Vec<werks_mesh::modifier::Modifier>)>,
    /// Apply's question on a volume object: the object, and the modifier
    /// (`None`: Apply All).
    apply_ask: Option<(usize, Option<usize>)>,
    /// Displace's image being chosen: the object and modifier, and the
    /// file to come.
    image_choosing: Option<(
        usize,
        usize,
        std::sync::mpsc::Receiver<Option<std::path::PathBuf>>,
    )>,
    /// The Vertex Groups tab's panel (`vgroups.rs`).
    vgroups: crate::vgroups::VGroupPanel,
    /// The object the panel's active group belongs to.
    vgroups_object: Option<usize>,
    /// The brush library.
    library: werks_brush::library::Library,
    /// The library shows in Operation Inputs.
    library_open: bool,
    /// The tips the library offers, and when last listed (seconds).
    tip_names: (f64, Vec<String>),
    /// Tips read, by name; and those that would not read.
    tips: std::collections::BTreeMap<String, std::sync::Arc<werks_brush::alpha::Tip>>,
    tips_failed: std::collections::BTreeSet<String>,
    /// The name typed to save the brush under; a preset being renamed and
    /// its new name; a preset to delete once confirmed.
    save_name: String,
    renaming_preset: Option<(String, String)>,
    deleting_preset: Option<String>,
    /// Insert Mesh's library (0.0.46); the part last read (its name, when
    /// its file changed, the mesh); the part last placed; whether a value
    /// is being dragged; a part being renamed and its new name; the name
    /// typed to save the active object under; a part to delete once
    /// confirmed.
    inserts: crate::insert::Library,
    insert_loaded: Option<(String, Option<std::time::SystemTime>, Arc<RawMesh>)>,
    last_insert: Option<LastInsert>,
    /// The curve Curve Insert last drew (0.0.47).
    last_curve: Option<LastCurve>,
    insert_adjusting: bool,
    renaming_part: Option<(String, String)>,
    part_name: String,
    deleting_part: Option<String>,
    /// The name typed to save a VDM under (0.0.48).
    vdm_name: String,
}

/// What is dragged while customising: a tool, by name.
#[derive(Debug, Clone)]
struct DragTool(String);

/// A change to a panel layout, collected while drawing and applied after.
enum PanelChange {
    /// Move a tool into a group, before a button (or at the end).
    Move(String, usize, Option<usize>),
    /// Hide a tool.
    Hide(String),
    /// Move a group up (`-1`) or down (`+1`).
    Shift(usize, isize),
    /// Float a group at a position, or dock it back in the panel.
    Float(usize, Option<[f32; 2]>),
}

/// A change made in the Objects list, collected while drawing.
enum ObjectChange {
    Visible(usize, bool),
    Locked(usize, bool),
    Activate(usize),
    Pick(usize),
    Rename(usize, String),
    Combine,
}

impl Shell {
    /// Creates the shell, loading the settings, the recent-files list and the
    /// panel layouts, and drawing the canvas with the painter's GPU context.
    #[cfg(test)]
    pub fn new(paths: AppPaths, render_state: Option<egui_wgpu::RenderState>) -> Self {
        let settings = Settings::load(&paths.config);
        Self::with_settings(paths, render_state, settings)
    }

    /// Use the same settings snapshot that selected the painter.
    pub fn with_settings(
        paths: AppPaths,
        render_state: Option<egui_wgpu::RenderState>,
        settings: Settings,
    ) -> Self {
        let recent = Recent::load(&paths.state);
        log::info!("settings loaded; {} recent files", recent.files.len());
        let layouts = (0..commands::layout_count())
            .map(|i| {
                let defaults = commands::defaults(i);
                match settings.panel_layouts.get(commands::layout_name(i)) {
                    Some(saved) => {
                        let mut layout = saved.clone();
                        layout.reconcile(&defaults);
                        layout
                    }
                    None => PanelLayout::from_defaults(&defaults),
                }
            })
            .collect();
        let library = werks_brush::library::Library::new(paths.data.join("brushes"));
        let inserts = crate::insert::Library::new(paths.data.join("inserts"));
        // Autosave (SD-SW-006): this session's lock, and copies crashed
        // sessions left.
        let autosave = crate::autosave::Autosave::start(&paths.state);
        let recover = autosave.crashed();
        let keymap = Keymap::load(settings.keymap, &paths.config);
        Self {
            keymap,
            keymap_capture: None,
            pen_buttons: 0,
            autosave,
            recover,
            recovering: None,
            autosaved: None,
            autosave_due: None,
            paths,
            performance: crate::performance::Performance::start(
                render_state.as_ref(),
                &settings.performance,
            ),
            settings,
            recent,
            canvas: Canvas::new(render_state),
            quit_requested: false,
            close_requested: false,
            show_about: false,
            show_pen: false,
            pen: crate::pen::PenPanel::default(),
            pen_unsaved: false,
            smooth_angle_edit: 0.0,
            show_preferences: false,
            boolean_open: false,
            boolean_cutters: std::collections::BTreeSet::new(),
            booleaning: None,
            boolean_ask: None,
            image_open: false,
            image_writing: None,
            profiles_window: Default::default(),
            layouts,
            customising: false,
            strip: egui::Rect::NOTHING,
            tab_layout: Vec::new(),
            shown_tab: 0,
            tab_hover: None,
            tab_opened_at: 0.0,
            files: Files::new(),
            message: None,
            now: 0.0,
            picked: Vec::new(),
            renaming: None,
            undo: Vec::new(),
            redo: Vec::new(),
            brush_unsaved: false,
            mask_from: None,
            pending_mask: None,
            wrap_target: String::new(),
            project_targets: None,
            to_volume: None,
            extract_open: false,
            graft_open: false,
            graft_revision: 0,
            graft_parts: std::collections::BTreeSet::new(),
            hollow_open: false,
            lattice_open: false,
            uniformity_open: false,
            transform_open: false,
            transform: Default::default(),
            transform_preview: None,
            origin_open: false,
            cursor_open: false,
            checking: None,
            checked: None,
            hollowing: None,
            pending_volume: None,
            pending_subdivide: None,
            budget_warned: None,
            volumizing: None,
            stack_panel: Default::default(),
            stack_object: None,
            evaluator: Default::default(),
            stack_before: None,
            apply_ask: None,
            image_choosing: None,
            vgroups: Default::default(),
            vgroups_object: None,
            library,
            library_open: false,
            tip_names: (f64::NEG_INFINITY, Vec::new()),
            tips: Default::default(),
            tips_failed: Default::default(),
            save_name: String::new(),
            renaming_preset: None,
            deleting_preset: None,
            inserts,
            insert_loaded: None,
            last_insert: None,
            last_curve: None,
            insert_adjusting: false,
            renaming_part: None,
            part_name: String::new(),
            deleting_part: None,
            vdm_name: String::new(),
            stats: None,
            stats_running: None,
            totals: (u64::MAX, 0, 0),
        }
    }

    /// Sets the window the file dialogs open over.
    pub fn set_dialog_parent(&mut self, parent: String) {
        self.files.set_dialog_parent(parent);
    }

    /// Takes the pen reader started on the window (`None` off X11).
    #[cfg(target_os = "linux")]
    pub fn set_pen_reader(&mut self, reader: Option<werks_input::x11::Reader>) {
        self.pen.set_reader(reader);
    }

    /// The window title: the file's name (Untitled with none), `•` while
    /// changes are unsaved, then the application's name.
    pub fn window_title(&self) -> String {
        let name = self.files.current.as_ref().map_or_else(
            || "Untitled".to_owned(),
            |c| {
                c.path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            },
        );
        let dot = if self.files.saved { "" } else { " •" };
        format!("{name}{dot} — {APP_NAME}")
    }

    /// Closing the window: quits on the next frame, asking first if
    /// anything is unsaved.
    pub fn request_close(&mut self) {
        self.close_requested = true;
    }

    /// Returns whether Quit was chosen since the last call, and clears the
    /// request. Quitting saves the settings and the recent-files list.
    pub fn take_quit_request(&mut self) -> bool {
        let quit = std::mem::take(&mut self.quit_requested);
        if quit {
            self.settings.save(&self.paths.config);
            self.recent.save(&self.paths.state);
            self.autosave.finish();
        }
        quit
    }

    /// Opens what was asked for at start.
    pub fn start(&mut self, ctx: &egui::Context, start: Start) {
        match start {
            Start::File(path) => self.files.open_at_start(ctx, path),
            Start::Mesh(mesh) => self.import(*mesh),
        }
    }

    fn model_state(&self) -> ModelState {
        (self.canvas.revision(), self.files.revision())
    }

    /// Shows `scene` in place of the one shown (a file opened, or New).
    fn show_scene(&mut self, mut scene: Scene) {
        // Schema 8: a detail stack loads dormant (its finer-level meshes are
        // placeholders); re-subdivide the cage to rebuild them (M08 stage 4,
        // option B — the loader owns the subdivision step).
        for object in &mut scene.objects {
            if let Some(detail) = object.detail.as_mut() {
                detail.hydrate(werks_detail::subdivide);
            }
        }
        self.autosave.clear();
        self.autosaved = None;
        self.autosave_due = None;
        self.picked.clear();
        self.renaming = None;
        self.undo.clear();
        self.redo.clear();
        self.transform_preview = None;
        self.wrap_target.clear();
        self.project_targets = None;
        self.graft_parts.clear();
        self.checked = None;
        self.evaluator = Default::default();
        self.canvas.set_scene(scene);
    }

    /// Adds `mesh` to the scene as a new, active object; an unsaved change.
    fn import(&mut self, mesh: RawMesh) {
        self.import_scene(werks_mesh::scene::Scene {
            objects: vec![SceneObject::new(mesh)],
            ..Default::default()
        });
    }

    /// Adds `imported`'s objects to the scene
    /// ([`werks_mesh::scene::Scene::import`]): names kept apart, each as it
    /// was, its field and profile kept (0.0.28). An unsaved change.
    fn import_scene(&mut self, imported: werks_mesh::scene::Scene) {
        let first = self.canvas.scene().is_empty();
        self.canvas.edit_scene(|s| {
            s.import(imported);
            true
        });
        if first {
            // The view frames the first objects.
            self.canvas.frame_shown();
        }
        self.files.changed();
    }

    /// Lays out one frame.
    pub fn ui(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        self.now = now;
        let ctx = ui.ctx().clone();
        if std::mem::take(&mut self.close_requested) {
            self.files.quit(&ctx, self.canvas.scene());
        }
        for event in self.files.poll(&ctx, self.canvas.scene()) {
            match event {
                Event::Scene(scene) => self.show_scene(*scene),
                Event::Import(mesh) => self.import(*mesh),
                Event::ImportScene(scene) => self.import_scene(*scene),
                Event::Quit => self.quit_requested = true,
                Event::ImageWindow => self.image_open = true,
                Event::ExportImage(path, jpg) => self.export_image(path, jpg, &ctx),
                Event::Recovered(result) => self.recovered(result, now),
                Event::Message(text) => {
                    log::info!("{text}");
                    self.message = Some((text, now));
                }
                Event::Recent(path) => {
                    self.recent.touch(&path);
                    self.recent.save(&self.paths.state);
                }
                Event::Exported(format) => {
                    self.settings.export_format = format.extension().to_owned();
                    self.settings.save(&self.paths.config);
                }
            }
        }
        if self
            .files
            .windows(&ctx, self.canvas.scene(), &mut self.settings.file_units)
        {
            self.settings.save(&self.paths.config);
        }
        if let Some((_, since)) = self.message {
            let left = MESSAGE_SECS - (now - since);
            if left <= 0.0 {
                self.message = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
        Panel::top("top_bar")
            .resizable(false)
            .show(ui, |ui| self.top_bar(ui));
        Panel::bottom("bottom_bar")
            .resizable(false)
            .show(ui, |ui| self.bottom_bar(ui));
        let bar = match self.settings.panel_side {
            PanelSide::Right => Panel::right("tab_bar"),
            PanelSide::Left => Panel::left("tab_bar"),
        };
        bar.resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(egui::Color32::WHITE))
            .exact_size(TAB_BAR_WIDTH)
            .show(ui, |ui| self.tab_bar(ui));
        // The pen's samples go to the canvas while the Pen window is shut.
        let ppp = ctx.pixels_per_point();
        let samples = self.pen.poll(self.show_pen, &self.settings.pen, ppp);
        // A pen barrel button runs its bound action (0.0.69, M13): on the
        // press edge, while the Pen window is shut, nothing is being typed,
        // and the tip is up (bit 0 clear, so never mid-stroke).
        let fire_pen = !self.show_pen && !ctx.egui_wants_keyboard_input();
        for s in &samples {
            let pressed = s.buttons & !self.pen_buttons;
            self.pen_buttons = s.buttons;
            if !fire_pen || s.buttons & 1 != 0 {
                continue;
            }
            for pb in PenButton::ALL {
                if pressed & pb.mask() != 0
                    && let Some(action) = self.keymap.pen_action(pb)
                {
                    self.run_key_action(action);
                }
            }
        }
        self.canvas.take_pen(samples);
        self.read_tips();
        if now - self.tip_names.0 > 2.0 {
            self.tip_names = (now, self.library.tips());
        }
        self.canvas.set_sculpt_setup(self.sculpt_setup());
        self.canvas.set_trim_mode(self.settings.trim.mode);
        self.canvas.set_construct_values(self.settings.construct);
        // The panel's active group belongs to one object.
        let active_object = self.canvas.scene().active;
        if active_object != self.vgroups_object {
            self.vgroups.reset();
            self.vgroups_object = active_object;
        }
        if let Some(mesh) = self.canvas.active_mesh() {
            self.vgroups.fit(mesh);
        }
        if active_object != self.stack_object {
            self.stack_panel.reset();
            self.stack_object = active_object;
        }
        let shown = self
            .settings
            .show_weights
            .then_some(self.vgroups.active)
            .flatten();
        self.canvas
            .set_weight_group(shown, self.settings.zero_weights.into());
        if let Some(tool) = self.canvas.select_tool() {
            use crate::select::SelectTool;
            let v = self.settings.select;
            let mode = match tool {
                SelectTool::Box => v.box_mode,
                SelectTool::Lasso => v.lasso_mode,
                SelectTool::Circle => v.circle_mode,
                SelectTool::Tweak => crate::settings::SelectMode::Set,
            };
            self.canvas
                .set_select_values(mode.mode(), v.circle_diameter);
        }
        self.canvas
            .set_ready(self.mask_from.is_some() || self.pending_mask.is_some());
        if self.canvas.sculpt_ready()
            && let Some(op) = self.pending_mask.take()
        {
            self.canvas.mask_op(op);
        }
        self.poll_keymap_capture(&ctx);
        self.shell_key_chords(&ctx);
        let keymap = &self.keymap;
        let canvas = &mut self.canvas;
        let before = canvas.revision();
        let shown = CentralPanel::no_frame().show(ui, |ui| canvas.ui(ui, keymap));
        // A stroke can change geometry before its undo step is complete.
        if canvas.revision() != before {
            self.files.changed();
        }
        let view = shown.response.rect;
        self.after_strokes();
        if let Some((built, invert)) = self.canvas.take_construct() {
            self.construct_apply(built, invert);
        }
        if let Some(edit) = self.canvas.take_move() {
            self.apply_edit(edit);
        }
        if let Some(note) = self.canvas.take_note() {
            self.message = Some((note.into(), self.now));
        }
        if let Some(flips) = self.canvas.take_selection() {
            self.select_edit(flips);
        }
        self.triangles_question(&ctx);
        self.volume_question(&ctx);
        self.poll_volumizing(&ctx);
        if let Some(shape) = self.canvas.take_trim() {
            self.start_trim(shape, ctx.clone());
        }
        match self.canvas.take_insert() {
            Some(Some(at)) => self.insert_at(at),
            Some(None) => {
                self.message = Some(("Click On The Active Object".into(), self.now));
            }
            None => {}
        }
        if !self.canvas.insert_on() {
            self.last_insert = None;
        }
        match self.canvas.take_curve() {
            Some(stroke) if stroke.len() >= 2 => self.curve_at(stroke),
            Some(_) => {
                self.message = Some(("Drag Along The Active Object".into(), self.now));
            }
            None => {}
        }
        if !self.canvas.curve_on() {
            self.last_curve = None;
        }
        self.delete_part_question(&ctx);
        self.poll_boolean(&ctx);
        self.boolean_question(&ctx);
        self.poll_hollowing(&ctx);
        self.volume_budget_question(&ctx);
        self.subdivide_budget_question(&ctx);
        self.poll_checking(&ctx);
        self.delete_question(&ctx);
        self.canvas.set_show_axes(self.settings.show_axes);
        self.canvas.set_smooth_angle(self.settings.smooth_angle);
        self.canvas
            .set_nav_scale(self.settings.performance.nav_scale_factor());
        self.canvas.set_display(
            self.settings.display,
            self.settings.shading,
            self.settings.xray,
        );
        // M12 per-tier polycount warning: a surface object past the surface
        // budget gets one terse bottom-line note, not one every frame.
        let surface_budget = self
            .performance
            .estimates(&self.settings.performance)
            .map(|e| e.surface);
        let over = self.canvas.scene().active.and_then(|i| {
            let o = self.canvas.scene().objects.get(i)?;
            (o.volume.is_none()
                && surface_budget.is_some_and(|b| b > 0 && o.mesh.face_count() as u64 > b))
            .then(|| (i, o.mesh.face_count()))
        });
        match over {
            Some((place, faces)) if self.budget_warned != Some(place) => {
                self.message = Some((format!("Over The Surface Budget: {faces} Faces"), self.now));
                self.budget_warned = Some(place);
            }
            None => self.budget_warned = None,
            _ => {}
        }
        if let Some(note) = self
            .evaluator
            .tick(&mut self.canvas, self.files.revision(), &ctx)
        {
            self.message = Some((note, self.now));
        }
        self.modifier_handles();
        self.end_stack_change(&ctx);
        self.apply_question(&ctx);
        self.copy_to_window(&ctx);
        self.poll_image_choice();
        self.poll_stats(&ctx);
        if self.settings.show_statistics && !self.canvas.scene().is_empty() {
            self.statistics_overlay(ui, view);
        }
        let inputs = self.operation_inputs_box(ui, view);
        if self.settings.show_objects {
            self.objects_list(ui, view);
        }
        self.side_panel(ui, view, inputs.top());
        self.tabs_overlay(&ctx);
        self.floating_toolbars(ui);
        self.about_window(ui);
        self.performance.tick(&ctx);
        self.preferences_window(ui);
        self.image_window(&ctx);
        self.recovery_window(&ctx);
        self.autosave_tick(&ctx);
        if let Some(state) = self.profiles_window.show(ui.ctx()) {
            let before = self.canvas.swap_profiles(state);
            if before != self.canvas.scene().profile_state() {
                self.undo.push(UndoStep::Profiles(Box::new(before)));
                self.redo.clear();
                self.files.changed();
                self.message = Some(("Profiles Applied".into(), self.now));
            }
        }
        if self.show_pen
            && self
                .pen
                .window(ui, &mut self.show_pen, &mut self.settings.pen)
        {
            self.pen_unsaved = true;
        }
        if self.pen_unsaved && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.pen_unsaved = false;
            self.settings.save(&self.paths.config);
        }
        if self.brush_unsaved && !ui.ctx().input(|i| i.pointer.any_down()) {
            self.brush_unsaved = false;
            self.settings.save(&self.paths.config);
        }
    }

    /// Reads the tips the brushes name and has not read yet.
    fn read_tips(&mut self) {
        use werks_brush::settings::BrushKind;
        for k in BrushKind::ALL {
            let name = self.settings.brush(k).alpha;
            if name.is_empty() || self.tips.contains_key(&name) || self.tips_failed.contains(&name)
            {
                continue;
            }
            match self.library.tip(&name) {
                Ok(t) => {
                    self.tips.insert(name, std::sync::Arc::new(t));
                }
                Err(e) => {
                    self.message = Some((format!("Tip {name} Did Not Read: {e}"), self.now));
                    self.tips_failed.insert(name);
                }
            }
        }
    }

    /// The library: presets to load, save, rename and delete.
    fn library_inputs(&mut self, ui: &mut Ui) {
        use werks_brush::library::{Library, Preset};
        ui.separator();
        ui.strong("Brush Library");
        let mut load = None;
        ScrollArea::vertical()
            .id_salt("library_presets")
            .max_height(180.0)
            .show(ui, |ui| {
                ui.weak("Built In");
                ui.horizontal_wrapped(|ui| {
                    for p in Library::built_in() {
                        if ui.small_button(&p.name).clicked() {
                            load = Some(p);
                        }
                    }
                });
                let saved = self.library.saved();
                if !saved.is_empty() {
                    ui.weak("Saved");
                }
                for p in saved {
                    ui.horizontal(|ui| {
                        if let Some((from, to)) = &mut self.renaming_preset
                            && *from == p.name
                        {
                            let r = ui.text_edit_singleline(to);
                            if r.lost_focus() {
                                let (from, to) = (from.clone(), to.clone());
                                self.renaming_preset = None;
                                if let Err(e) = self.library.rename(&from, &to) {
                                    self.message = Some((format!("Rename Failed: {e}"), self.now));
                                }
                            }
                            return;
                        }
                        if ui.button(&p.name).on_hover_text(&p.brush).clicked() {
                            load = Some(p.clone());
                        }
                        if ui.small_button("Rename").clicked() {
                            self.renaming_preset = Some((p.name.clone(), p.name.clone()));
                        }
                        if ui.small_button("Delete").clicked() {
                            self.deleting_preset = Some(p.name.clone());
                        }
                    });
                }
            });
        if let Some(p) = load
            && let Some(kind) = p.kind()
        {
            self.settings.set_brush(kind, p.settings);
            self.settings.save(&self.paths.config);
            self.canvas.set_brush(Some(kind));
            self.mask_from = None;
            self.message = Some((format!("{} Loaded", p.name), self.now));
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.save_name)
                    .hint_text("Name")
                    .desired_width(120.0),
            );
            let brush = self.canvas.brush();
            if ui
                .add_enabled(
                    brush.is_some() && !self.save_name.trim().is_empty(),
                    Button::new("Save Brush"),
                )
                .on_disabled_hover_text("Choose A Brush And Type A Name")
                .clicked()
                && let Some(kind) = brush
            {
                let p = Preset {
                    name: self.save_name.trim().to_owned(),
                    brush: kind.name().to_owned(),
                    settings: self.settings.brush(kind),
                };
                self.message = Some(match self.library.save(&p) {
                    Ok(()) => (format!("{} Saved", p.name), self.now),
                    Err(e) => (format!("Save Failed: {e}"), self.now),
                });
            }
        });
        ui.weak(format!("{}", self.library.dir().display()));
    }

    /// Asks before deleting a saved preset.
    fn delete_question(&mut self, ctx: &egui::Context) {
        let Some(name) = self.deleting_preset.clone() else {
            return;
        };
        let mut answer = None;
        crate::files::dialog(ctx, "Delete Preset", |ui| {
            ui.label(format!(
                "Delete The Saved Preset {name}? This Cannot Be Undone."
            ));
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            self.deleting_preset = None;
            if yes && let Err(e) = self.library.delete(&name) {
                self.message = Some((format!("Delete Failed: {e}"), self.now));
            }
        }
    }

    /// Insert Mesh's inputs: the library, Scale, Turn and Offset; a value
    /// changed changes the part just placed (a drag one undo step).
    fn insert_inputs(&mut self, ui: &mut Ui) {
        use crate::insert::{Action, shown};
        let can_save = self.canvas.scene().active.is_some();
        let (action, changed) = crate::insert::inputs(
            ui,
            &self.inserts,
            &mut self.settings.insert,
            &mut self.renaming_part,
            &mut self.part_name,
            can_save,
        );
        if changed.changed {
            self.brush_unsaved = true;
            self.insert_adjust(!self.insert_adjusting);
        }
        self.insert_adjusting = changed.dragging && (changed.changed || self.insert_adjusting);
        match action {
            Some(Action::Choose(part)) => {
                self.settings.insert.part = part;
                self.brush_unsaved = true;
            }
            Some(Action::Rename(from, to)) => match self.inserts.rename(&from, &to) {
                Ok(file) => {
                    if self.settings.insert.part == from {
                        self.settings.insert.part = file;
                        self.brush_unsaved = true;
                    }
                }
                Err(e) => self.message = Some((format!("Rename Failed: {e}"), self.now)),
            },
            Some(Action::Delete(file)) => self.deleting_part = Some(file),
            Some(Action::Save(name)) => {
                let scene = self.canvas.scene();
                let Some(place) = scene.active else {
                    return;
                };
                let origin = werks_geom::DVec3::from(scene.objects[place].origin);
                let saved = match self.canvas.drawn_mesh(place) {
                    Some(mesh) => self.inserts.save(&name, mesh, origin),
                    None => Err("No Active Object".into()),
                };
                self.message = Some(match saved {
                    Ok(file) => {
                        let said = format!("{} Saved To The Library", shown(&file));
                        self.settings.insert.part = file;
                        self.brush_unsaved = true;
                        (said, self.now)
                    }
                    Err(e) => (format!("Save Failed: {e}"), self.now),
                });
            }
            None => {}
        }
    }

    /// The chosen part, read once and kept while its file is unchanged.
    fn insert_part(&mut self) -> Result<Arc<RawMesh>, String> {
        let part = self.settings.insert.part.clone();
        let changed = self.inserts.changed(&part);
        if let Some((p, c, m)) = &self.insert_loaded
            && *p == part
            && *c == changed
        {
            return Ok(m.clone());
        }
        let m = Arc::new(self.inserts.load(&part)?);
        self.insert_loaded = Some((part, changed, m.clone()));
        Ok(m)
    }

    /// Insert Mesh: the chosen part placed `at`, through the symmetry, as a
    /// new object; the active object stays active. One undo step.
    fn insert_at(&mut self, at: crate::insert::Placement) {
        let part = match self.insert_part() {
            Ok(m) => m,
            Err(e) => {
                let name = crate::insert::shown(&self.settings.insert.part).to_owned();
                self.message = Some((format!("{name} Did Not Read: {e}"), self.now));
                return;
            }
        };
        let started = std::time::Instant::now();
        let copies = self.settings.symmetry.transforms();
        let (mesh, origin) = crate::insert::placed(&part, &at, &self.settings.insert, &copies);
        let place = self.add_made(mesh, origin);
        log::info!(
            "insert: {} at {} places in {} ms",
            part.name,
            copies.len(),
            started.elapsed().as_millis()
        );
        let name = self.canvas.scene().objects[place].mesh.name.clone();
        self.last_insert = Some(LastInsert {
            place,
            at,
            part,
            copies,
            revision: self.canvas.revision(),
        });
        self.message = Some((format!("{name} Inserted"), self.now));
    }

    /// The part just placed, made again with Scale, Turn and Offset as
    /// they are now; `new_step` makes it an undo step (a drag's later
    /// changes join its first).
    fn insert_adjust(&mut self, new_step: bool) {
        let Some(last) = self.last_insert.as_ref() else {
            return;
        };
        let place = last.place;
        let old = match self.canvas.scene().objects.get(place) {
            Some(o) if last.revision == self.canvas.revision() => o.clone(),
            _ => {
                self.last_insert = None;
                return;
            }
        };
        let (mesh, origin) =
            crate::insert::placed(&last.part, &last.at, &self.settings.insert, &last.copies);
        let revision = self.replace_made(place, old, mesh, origin, new_step, false);
        if let Some(last) = self.last_insert.as_mut() {
            last.revision = revision;
        }
    }

    /// `mesh` added as a new object, its origin `origin`, the active
    /// object kept active: one undo step. Returns its place.
    fn add_made(&mut self, mesh: RawMesh, origin: werks_geom::DVec3) -> usize {
        let before = self.canvas.scene().clone();
        self.canvas.end_sculpt();
        self.forget_strokes();
        let mut place = 0;
        self.canvas.edit_others(|s| {
            let keep = s.active;
            place = s.add(mesh);
            s.objects[place].origin = origin.to_array();
            s.active = keep;
            true
        });
        self.files.changed();
        self.undo.push(UndoStep::Scene(Box::new(before)));
        self.redo.clear();
        place
    }

    /// Object `place` (as `old`) made again as `mesh` at `origin`; renamed
    /// after `mesh` when `rename` (a free name); an undo step when
    /// `new_step`. Returns the canvas's revision after.
    fn replace_made(
        &mut self,
        place: usize,
        old: SceneObject,
        mut mesh: RawMesh,
        origin: werks_geom::DVec3,
        new_step: bool,
        rename: bool,
    ) -> u64 {
        let wanted = std::mem::take(&mut mesh.name);
        mesh.name = old.mesh.name.clone();
        let mut new = old.clone();
        new.mesh = mesh;
        new.origin = origin.to_array();
        self.canvas.edit_others(|s| {
            if rename && !new.mesh.name.starts_with(&wanted) {
                new.mesh.name = s.free_name(&wanted);
            }
            s.objects[place] = new;
            true
        });
        self.files.changed();
        if new_step {
            self.undo.push(UndoStep::Replace(place, Box::new(old)));
            self.redo.clear();
        }
        self.canvas.revision()
    }

    /// Curve Insert's inputs: kind, sizes, offset, closing; a change
    /// remakes the curve just drawn (a drag one undo step).
    /// Operation Inputs for a measurement tool: the readings placed, and a
    /// button to clear them (0.0.49).
    fn measure_inputs(&mut self, ui: &mut Ui, kind: crate::measure::MeasureKind) {
        ui.separator();
        ui.strong(kind.name());
        let readings = self.canvas.measurements();
        if readings.is_empty() {
            ui.weak(match kind {
                crate::measure::MeasureKind::Distance => "Click Two Points On The Surface",
                crate::measure::MeasureKind::Caliper => "Click A Point On The Surface",
            });
        } else {
            for (k, v) in &readings {
                ui.label(match v {
                    Some(v) => format!("{}: {v:.2} mm", k.name()),
                    None => format!("{}: No Far Wall", k.name()),
                });
            }
            if ui.button("Clear All").clicked() {
                self.canvas.clear_measurements();
            }
        }
    }

    fn curve_inputs(&mut self, ui: &mut Ui) {
        let mut parts: Vec<(String, String)> = crate::insert::BUILT_IN
            .iter()
            .map(|p| ((*p).to_owned(), (*p).to_owned()))
            .collect();
        parts.extend(
            self.inserts
                .saved()
                .into_iter()
                .map(|f| (f.clone(), crate::insert::shown(&f).to_owned())),
        );
        let changed = crate::curve_insert::inputs(
            ui,
            &mut self.settings.curve,
            &parts,
            &mut self.settings.insert.part,
        );
        if changed.changed {
            self.brush_unsaved = true;
            self.curve_adjust(!self.insert_adjusting);
        }
        self.insert_adjusting = changed.dragging && (changed.changed || self.insert_adjusting);
    }

    /// Curve Insert: the stroke made into a tube, beads or links through
    /// the symmetry, as a new object; one undo step.
    fn curve_at(&mut self, stroke: Vec<(werks_geom::DVec3, werks_geom::DVec3)>) {
        let part = match self.curve_part() {
            Ok(p) => p,
            Err(e) => {
                self.message = Some((e, self.now));
                return;
            }
        };
        let started = std::time::Instant::now();
        let copies = self.settings.symmetry.transforms();
        let Some((mesh, origin)) =
            crate::curve_insert::made(&stroke, &self.settings.curve, &part, &copies)
        else {
            self.message = Some(("Drag Along The Active Object".into(), self.now));
            return;
        };
        let faces = mesh.face_count();
        let place = self.add_made(mesh, origin);
        log::info!(
            "curve insert: {} faces from {} points in {} ms",
            faces,
            stroke.len(),
            started.elapsed().as_millis()
        );
        let name = self.canvas.scene().objects[place].mesh.name.clone();
        self.last_curve = Some(LastCurve {
            place,
            stroke,
            copies,
            revision: self.canvas.revision(),
        });
        self.message = Some((format!("{name} Drawn"), self.now));
    }

    /// The bead Beads repeats (the Insert Mesh library's chosen part); a
    /// sphere stands in for the other kinds.
    fn curve_part(&mut self) -> Result<Arc<RawMesh>, String> {
        if self.settings.curve.kind != crate::curve_insert::CurveKind::Beads {
            return crate::insert::built_in("Sphere")
                .map(Arc::new)
                .ok_or_else(|| "No Sphere".into());
        }
        self.insert_part().map_err(|e| {
            let name = crate::insert::shown(&self.settings.insert.part).to_owned();
            format!("{name} Did Not Read: {e}")
        })
    }

    /// The curve just drawn, made again with the values as they are now.
    fn curve_adjust(&mut self, new_step: bool) {
        let Some(last) = self.last_curve.as_ref() else {
            return;
        };
        let place = last.place;
        let old = match self.canvas.scene().objects.get(place) {
            Some(o) if last.revision == self.canvas.revision() => o.clone(),
            _ => {
                self.last_curve = None;
                return;
            }
        };
        let (stroke, copies) = (last.stroke.clone(), last.copies.clone());
        let part = match self.curve_part() {
            Ok(p) => p,
            Err(e) => {
                self.message = Some((e, self.now));
                return;
            }
        };
        let Some((mesh, origin)) =
            crate::curve_insert::made(&stroke, &self.settings.curve, &part, &copies)
        else {
            return;
        };
        let revision = self.replace_made(place, old, mesh, origin, new_step, true);
        if let Some(last) = self.last_curve.as_mut() {
            last.revision = revision;
        }
    }

    /// Make VDM's inputs: a new plane, or the active plane saved as the
    /// Vector Displacement brush's tip.
    fn make_vdm_inputs(&mut self, ui: &mut Ui) {
        use werks_brush::settings::BrushKind;
        let can_save = self
            .canvas
            .scene()
            .active()
            .is_some_and(|o| crate::vdm::is_plane(&o.mesh));
        let (action, changed) = crate::vdm::inputs(
            ui,
            &mut self.settings.vdm_size,
            &mut self.vdm_name,
            can_save,
        );
        if changed {
            self.brush_unsaved = true;
        }
        match action {
            Some(crate::vdm::Action::New) => {
                let plane = crate::vdm::plane(self.settings.vdm_size);
                self.scene_step(|s| {
                    s.add(plane);
                    true
                });
                self.message = Some(("VDM Plane Added: Sculpt It, Then Save VDM".into(), self.now));
            }
            Some(crate::vdm::Action::Save(name)) => {
                let Some(file) = crate::vdm::file_name(&name) else {
                    return;
                };
                let started = std::time::Instant::now();
                let saved = self
                    .canvas
                    .scene()
                    .active()
                    .ok_or_else(|| "No Active Object".to_owned())
                    .and_then(|o| crate::vdm::capture(&o.mesh, crate::vdm::PIXELS))
                    .and_then(|img| {
                        let dir = self.library.alphas_dir();
                        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                        werks_brush::alpha::write_exr(&dir.join(&file), &img)
                    });
                log::info!("make vdm: {} ms", started.elapsed().as_millis());
                self.message = Some(match saved {
                    Ok(()) => {
                        // Read afresh, and chosen as the brush's tip.
                        self.tips.remove(&file);
                        self.tips_failed.remove(&file);
                        self.tip_names.0 = f64::NEG_INFINITY;
                        let kind = BrushKind::VectorDisplacement;
                        let mut b = self.settings.brush(kind);
                        b.alpha.clone_from(&file);
                        self.settings.set_brush(kind, b);
                        self.brush_unsaved = true;
                        (format!("{name} Saved As A VDM Tip"), self.now)
                    }
                    Err(e) => (format!("Save Failed: {e}"), self.now),
                });
            }
            None => {}
        }
    }

    /// Asks before deleting a saved part.
    fn delete_part_question(&mut self, ctx: &egui::Context) {
        let Some(file) = self.deleting_part.clone() else {
            return;
        };
        let mut answer = None;
        crate::files::dialog(ctx, "Delete Part", |ui| {
            ui.label(format!(
                "Delete The Saved Part {}? This Cannot Be Undone.",
                crate::insert::shown(&file)
            ));
            ui.horizontal(|ui| {
                if ui.button("Delete").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            self.deleting_part = None;
            if yes && let Err(e) = self.inserts.delete(&file) {
                self.message = Some((format!("Delete Failed: {e}"), self.now));
            }
        }
    }

    /// The brushes' and pen's settings as the canvas takes them.
    fn sculpt_setup(&self) -> crate::sculpt::Setup {
        use werks_brush::settings::BrushKind;
        let mouse = werks_input::Sample::mouse(0, 0.0, 0.0, true);
        crate::sculpt::Setup {
            brushes: BrushKind::ALL
                .into_iter()
                .map(|k| (k, self.settings.brush(k)))
                .collect(),
            stabilizer: self.settings.pen.stabilizer,
            mouse_pressure: crate::pen::response_of(
                &mouse,
                &Default::default(),
                &self.settings.pen.curve,
            ),
            detail: self.settings.dyntopo,
            symmetry: self.settings.symmetry,
            tips: self.tips.clone(),
            wrap: self.settings.wrap,
            wrap_target: self.wrap_target.clone(),
            project_targets: self.project_targets.clone(),
        }
    }

    /// Strokes the canvas kept go on the undo list, and mark the file
    /// unsaved; a radius or strength set on the canvas is kept.
    fn after_strokes(&mut self) {
        let steps = self.canvas.take_new_steps();
        if !steps.is_empty() {
            self.evaluator.poke();
            self.undo.extend(steps.into_iter().map(UndoStep::Stroke));
            self.redo.clear();
            self.files.changed();
        }
        let volume = self.canvas.take_new_volume_steps();
        if !volume.is_empty() {
            self.evaluator.poke();
            self.undo.extend(
                volume
                    .into_iter()
                    .map(|(place, edit)| UndoStep::Volume(place, Box::new(edit))),
            );
            self.redo.clear();
            self.files.changed();
        }
        if let Some((kind, settings)) = self.canvas.take_changed_brush() {
            self.settings.set_brush(kind, settings);
            self.brush_unsaved = true;
        }
    }

    /// The shell-level key chords in the active keymap — View Pie, Panel,
    /// Undo, Redo — each consuming its key so nothing else sees it; unless
    /// text is being typed or a stroke is under way. Ctrl + Y is a second
    /// redo accelerator, kept outside the keymap (0.0.67, M13). The brush and
    /// pie chords are matched at their own input sites.
    fn shell_key_chords(&mut self, ctx: &egui::Context) {
        if self.keymap_capture.is_some()
            || ctx.egui_wants_keyboard_input()
            || self.canvas.stroking()
        {
            return;
        }
        for (action, chord) in self.keymap.ordered() {
            if matches!(
                action,
                Action::ViewPie | Action::Panel | Action::Undo | Action::Redo
            ) && ctx.input_mut(|i| i.consume_key(chord.modifiers, chord.key))
            {
                self.run_key_action(action);
            }
        }
        let ctrl_y = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Y);
        if ctx.input_mut(|i| i.consume_shortcut(&ctrl_y)) {
            self.redo_step();
        }
    }

    // ----- top bar -----------------------------------------------------------

    /// The menus, the display switch and the save status.
    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (files, canvas, recent) = (&mut self.files, &self.canvas, &self.recent.files);
            let settings = &mut self.settings;
            let last = werks_io::Format::of(std::path::Path::new(&format!(
                "x.{}",
                settings.export_format
            )));
            let changed = ui
                .menu_button("File", |ui| {
                    files.menu(
                        ui,
                        canvas.scene(),
                        recent,
                        &mut settings.export_active_only,
                        last,
                    )
                })
                .inner
                .unwrap_or(false);
            if changed {
                settings.save(&self.paths.config);
            }
            ui.menu_button("Edit", |ui| {
                if ui.button("Preferences…").clicked() {
                    self.show_preferences = true;
                }
                if ui
                    .button("Material Profiles…")
                    .on_hover_text("The Walls, Shrinkage And Grading A Part Is Designed To")
                    .clicked()
                {
                    self.profiles_window.open(self.canvas.scene());
                }
                if ui
                    .button("Pen…")
                    .on_hover_text("Devices, Pressure Curve, Stabilizer, Test Pad")
                    .clicked()
                {
                    self.show_pen = true;
                }
            });
            ui.menu_button("View", |ui| self.view_menu(ui));
            ui.menu_button("Help", |ui| {
                if ui.button(format!("About {APP_NAME}")).clicked() {
                    self.show_about = true;
                }
            });
            // From the right: Save and the save dot; the display switch
            // centred on the bar in the space between.
            let bar = ui.max_rect();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.save_status(ui);
                ui.separator();
                let on = self.settings.show_statistics;
                if icon_toggle(ui, "Statistics", on, "Statistics: Show Or Hide The Overlay")
                    .clicked()
                {
                    self.settings.show_statistics = !on;
                    self.settings.save(&self.paths.config);
                }
                // The display switch, its width as last frame, centred on
                // the whole bar.
                let id = egui::Id::new("display_switch_width");
                let width: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
                let left = (bar.center().x - width * 0.5).max(bar.left());
                let rect = egui::Rect::from_min_max(
                    egui::pos2(left, bar.top()),
                    egui::pos2(left + width.max(1.0), bar.bottom()),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                let start = child.cursor().left();
                if self.display_switch(&mut child) {
                    self.settings.save(&self.paths.config);
                }
                child.separator();
                if self.pivot_dropdown(&mut child) {
                    self.settings.save(&self.paths.config);
                }
                let used = child.min_rect().right() - start;
                if (used - width).abs() > 0.5 {
                    ui.ctx().data_mut(|d| d.insert_temp(id, used));
                    ui.ctx().request_repaint();
                }
            });
        });
    }

    fn view_menu(&mut self, ui: &mut Ui) {
        ui.label("Operations Bar Location");
        let before = self.settings.panel_side;
        ui.radio_value(&mut self.settings.panel_side, PanelSide::Right, "Right");
        ui.radio_value(&mut self.settings.panel_side, PanelSide::Left, "Left");
        if self.settings.panel_side != before {
            self.settings.save(&self.paths.config);
        }
        ui.separator();
        ui.checkbox(&mut self.customising, "Customise Toolbars")
            .on_hover_text("Drag buttons and groups; each tab keeps its own arrangement");
        if ui
            .button("Reset Toolbars")
            .on_hover_text("Restore the Select group and the open tab's default panel")
            .clicked()
        {
            self.reset_panel();
        }
        ui.separator();
        let before = (self.settings.show_axes, self.settings.show_objects);
        ui.checkbox(&mut self.settings.show_axes, "Show Axes");
        ui.checkbox(&mut self.settings.show_objects, "Show Objects List");
        let stats = self.settings.show_statistics;
        ui.checkbox(&mut self.settings.show_statistics, "Show Statistics");
        let mut angle_set = false;
        ui.horizontal(|ui| {
            ui.label("Smooth Angle");
            let r = ui
                .add(
                    egui::DragValue::new(&mut self.smooth_angle_edit)
                        .range(0.0..=180.0)
                        .speed(0.5)
                        .fixed_decimals(0)
                        .suffix("°"),
                )
                .on_hover_text(
                    "Smooth shading blends faces within this angle; sharper edges shade sharp. 180° blends every face",
                );
            if !r.dragged() && !r.has_focus() {
                if r.drag_stopped() || r.lost_focus() || r.changed() {
                    angle_set = self.smooth_angle_edit != self.settings.smooth_angle;
                    self.settings.smooth_angle = self.smooth_angle_edit;
                } else {
                    self.smooth_angle_edit = self.settings.smooth_angle;
                }
            }
        });
        // As Blender's edit-mode overlay of that name, with Zero Weights
        // (the suite's UI standard §1.3).
        let weights = (self.settings.show_weights, self.settings.zero_weights);
        ui.checkbox(&mut self.settings.show_weights, "Vertex Group Weights")
            .on_hover_text("Display Weights in Edit Mode");
        if self.settings.show_weights {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                ui.label("Zero Weights");
                use crate::settings::ZeroWeights;
                for (z, text) in [
                    (ZeroWeights::None, "None"),
                    (ZeroWeights::Active, "Active"),
                    (ZeroWeights::All, "All"),
                ] {
                    ui.selectable_value(&mut self.settings.zero_weights, z, text);
                }
            })
            .response
            .on_hover_text("Display Unweighted Vertices");
        }
        if before != (self.settings.show_axes, self.settings.show_objects)
            || stats != self.settings.show_statistics
            || angle_set
            || weights != (self.settings.show_weights, self.settings.zero_weights)
        {
            self.settings.save(&self.paths.config);
        }
    }

    /// The save status at the top bar's end, drawn right to left: Save,
    /// then the dot, whose hover names the file.
    fn save_status(&mut self, ui: &mut Ui) {
        if ui
            .add_enabled(self.files.idle(), Button::new("Save"))
            .on_hover_text("Saves Over The File · Asks Where With None")
            .clicked()
        {
            let ctx = ui.ctx().clone();
            self.files.save(&ctx, self.canvas.scene());
        }
        let (colour, tip) = match &self.files.current {
            Some(c) => (
                if self.files.saved { SAVED } else { UNSAVED },
                format!(
                    "{}\n{}",
                    if self.files.saved {
                        "Saved"
                    } else {
                        "Unsaved Changes"
                    },
                    c.path.display()
                ),
            ),
            None => (NEVER_SAVED, "Untitled · Never Saved".to_owned()),
        };
        let size = ui.spacing().interact_size.y * 0.8;
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), size * 0.5, colour);
        response.on_hover_text(tip);
    }

    // ----- bottom bar --------------------------------------------------------

    fn bottom_bar(&mut self, ui: &mut Ui) {
        let hint = if self.customising {
            "Drag Buttons Within Or Between Groups, Or To Hidden · Done When Finished"
        } else if self.vertex_groups_open()
            && let Some(mesh) = self.canvas.active_mesh()
        {
            self.vgroups.hint(mesh)
        } else if self.modifiers_open()
            && let Some(o) = self.canvas.scene().active()
        {
            self.stack_panel.hint(o.modifiers.len())
        } else {
            self.canvas.hint()
        };
        match &self.message {
            Some((text, _)) => ui.strong(text),
            None => ui.label(hint),
        };
    }

    // ----- display switch and Operations Bar --------------------------------

    /// The Pivot Point on the top bar (0.0.30, SD-SW-010): the current
    /// choice's icon with a drawn dropdown triangle, opening the five
    /// choices. Returns whether it changed.
    fn pivot_dropdown(&mut self, ui: &mut Ui) -> bool {
        let current = self.settings.pivot_point;
        let size = Vec2::new(
            ui.spacing().interact_size.y + 18.0,
            ui.spacing().interact_size.y + 4.0,
        );
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let color = ui.visuals().widgets.inactive.fg_stroke.color;
        let w = ui.style().interact(&response);
        ui.painter().rect_filled(rect, 3.0, w.weak_bg_fill);
        let icon = egui::Rect::from_min_size(rect.min, Vec2::splat(rect.height()));
        icons::paint(ui.painter(), icon.shrink(2.0), current.label(), color);
        let t = egui::pos2(rect.right() - 8.0, rect.center().y);
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(t.x - 4.0, t.y - 2.0),
                egui::pos2(t.x + 4.0, t.y - 2.0),
                egui::pos2(t.x, t.y + 3.0),
            ],
            color,
            egui::Stroke::NONE,
        ));
        let response = response.on_hover_text(format!(
            "Pivot Point: {} · . Opens Its Pie",
            current.label()
        ));
        let mut chosen = None;
        egui::Popup::menu(&response).show(|ui| {
            for p in crate::pivot::PivotPoint::ALL {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                    icons::paint(ui.painter(), r, p.label(), color);
                    if ui.selectable_label(p == current, p.label()).clicked() {
                        chosen = Some(p);
                    }
                });
            }
        });
        if let Some(p) = chosen.or_else(|| self.canvas.take_pivot_choice()) {
            self.settings.pivot_point = p;
        }
        self.canvas.set_pivot(self.settings.pivot_point);
        self.settings.pivot_point != current
    }

    /// Transform's values (0.0.30, SD-SW-010): Move, Rotate, Scale,
    /// Mirror; each change redoes the preview, one undo step; Apply keeps
    /// it, Cancel takes it back, Reset clears the values.
    fn transform_inputs(&mut self, ui: &mut Ui) {
        ui.separator();
        let before = self.transform;
        let t = &mut self.transform;
        ui.label("Transform");
        egui::Grid::new("transform_inputs")
            .num_columns(4)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                ui.label("");
                for axis in ["X", "Y", "Z"] {
                    ui.label(axis);
                }
                ui.end_row();
                ui.label("Move (mm)");
                for k in 0..3 {
                    ui.add(egui::DragValue::new(&mut t.translate[k]).speed(0.0));
                }
                ui.end_row();
                ui.label("Rotate (°)");
                for k in 0..3 {
                    ui.add(
                        egui::DragValue::new(&mut t.rotate[k])
                            .range(-360.0..=360.0)
                            .speed(0.0),
                    );
                }
                ui.end_row();
                ui.label("Scale");
                for k in 0..3 {
                    ui.add(
                        egui::DragValue::new(&mut t.scale[k])
                            .range(0.0001..=10_000.0)
                            .speed(0.0),
                    );
                }
                ui.end_row();
                ui.label("Mirror");
                for k in 0..3 {
                    ui.checkbox(&mut t.mirror[k], "");
                }
                ui.end_row();
            });
        let pivot = (self.settings.pivot_point, self.canvas.cursor());
        ui.weak(format!(
            "About The {} · {}",
            self.settings.pivot_point.label(),
            if self
                .canvas
                .active_mesh()
                .is_some_and(|m| !werks_mesh::selection::moving_points(m).is_empty())
            {
                "The Selection"
            } else {
                "The Whole Object"
            }
        ));
        let changed = self.transform != before
            || self
                .transform_preview
                .is_some_and(|(_, p, c)| (p, c) != pivot);
        if changed {
            self.preview_transform();
        }
        let previewing = self.transform_preview.is_some();
        ui.horizontal(|ui| {
            if ui.add_enabled(previewing, Button::new("Apply")).clicked() {
                self.transform_preview = None;
                self.transform = Default::default();
                self.message = Some(("Transform Applied".into(), self.now));
            }
            if ui.add_enabled(previewing, Button::new("Cancel")).clicked() {
                self.take_back_transform();
            }
            if ui
                .add_enabled(!self.transform.is_identity(), Button::new("Reset"))
                .clicked()
            {
                self.transform = Default::default();
                self.preview_transform();
            }
        });
    }

    /// Redoes Transform's preview from its values: the last preview taken
    /// back (if nothing was done since), the new one applied. Refused on a
    /// volume object.
    fn preview_transform(&mut self) {
        self.take_back_transform();
        if self.transform.is_identity() {
            return;
        }
        let Some(object) = self.canvas.scene().active() else {
            return;
        };
        if object.volume.is_some() {
            self.message = Some((
                "Make It A Surface First: Volume To Surface".into(),
                self.now,
            ));
            return;
        }
        let pivot = self.canvas.transform_pivot();
        let done = werks_mesh::transform::transform(&object.mesh, &self.transform, pivot);
        if done.edit.is_empty() {
            return;
        }
        self.apply_edit(done.edit);
        self.transform_preview = Some((
            self.undo.len(),
            self.settings.pivot_point,
            self.canvas.cursor(),
        ));
        if done.split > 0 {
            self.message = Some((
                format!(
                    "Transform: {} Faces Half Mirrored Are Inside Out · Mirror The Whole Piece",
                    thousands(done.split)
                ),
                self.now,
            ));
        }
    }

    /// Takes back Transform's preview, if it is still the last step; it
    /// leaves no redo behind.
    fn take_back_transform(&mut self) {
        let Some((count, _, _)) = self.transform_preview.take() else {
            return;
        };
        if self.undo.len() != count || !matches!(self.undo.last(), Some(UndoStep::Edit(..))) {
            // Something was done since: the preview stays, as kept.
            return;
        }
        self.undo_step();
        self.redo.pop();
    }

    /// Set Origin's choices (0.0.30, Blender's five): a click runs one.
    /// Geometry to Origin moves the points, one undo step (refused on a
    /// volume object); the others move only the origin, one undo step.
    fn set_origin_inputs(&mut self, ui: &mut Ui) {
        use crate::pivot::SetOrigin;
        ui.separator();
        ui.label("Set Origin");
        let Some(place) = self.canvas.scene().active else {
            ui.weak("No Active Object");
            return;
        };
        let origin = self.canvas.scene().objects[place].origin;
        ui.weak(format!(
            "Origin X {:.3} · Y {:.3} · Z {:.3} mm",
            origin[0], origin[1], origin[2]
        ));
        let mut chosen = None;
        for c in SetOrigin::ALL {
            let wide = Button::new(c.label()).min_size(Vec2::new(ui.available_width(), 0.0));
            if ui.add(wide).clicked() {
                chosen = Some(c);
            }
        }
        let Some(c) = chosen else { return };
        let object = &self.canvas.scene().objects[place];
        let mesh = &object.mesh;
        let at = crate::pivot::set_origin(mesh, c, origin, self.canvas.cursor());
        match (c, at) {
            (SetOrigin::OriginToVolumeMass, None) => {
                self.message = Some(("The Volume Needs A Closed Mesh".into(), self.now));
            }
            (_, None) => self.message = Some(("The Object Has No Faces".into(), self.now)),
            (SetOrigin::GeometryToOrigin, Some(_)) if object.volume.is_some() => {
                self.message = Some((
                    "Make It A Surface First: Volume To Surface".into(),
                    self.now,
                ));
            }
            (SetOrigin::GeometryToOrigin, Some(delta)) => {
                let points = crate::pivot::used_points(mesh);
                let edit = werks_mesh::selection::move_edit(mesh, &points, delta);
                self.apply_edit(edit);
            }
            (_, Some(at)) => {
                if at != origin
                    && let Some(before) = self.canvas.swap_origin(place, at)
                {
                    self.undo.push(UndoStep::Origin(place, before));
                    self.redo.clear();
                    self.files.changed();
                }
            }
        }
    }

    /// The 3D cursor's fields (mm) and its snap items (0.0.30); what
    /// cannot run now is greyed.
    fn cursor_inputs(&mut self, ui: &mut Ui) {
        use crate::pivot::Snap;
        ui.separator();
        ui.label("3D Cursor");
        let mut at = self.canvas.cursor();
        egui::Grid::new("cursor_inputs")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (k, name) in ["X (mm)", "Y (mm)", "Z (mm)"].iter().enumerate() {
                    ui.label(*name);
                    ui.add(egui::DragValue::new(&mut at[k]).speed(0.0));
                    ui.end_row();
                }
            });
        if at != self.canvas.cursor() {
            self.canvas.set_cursor(at);
        }
        for s in Snap::ALL {
            let wide = Button::new(s.label()).min_size(Vec2::new(ui.available_width(), 0.0));
            if ui.add_enabled(self.canvas.can_snap(s), wide).clicked() {
                self.canvas.snap(s);
            }
        }
        ui.weak("Shift + Right-Click Places It · Shift + S Opens Its Pie");
    }

    /// The display switch: mode, shading and X-Ray. Returns whether
    /// anything changed. Shading and X-Ray are greyed in Wireframe, which
    /// shows every edge anyway. Where the GPU (or a mesh too large for its
    /// buffers) allows only the plain display, everything but Solid and
    /// Flat is greyed.
    fn display_switch(&mut self, ui: &mut Ui) -> bool {
        const PLAIN: &str = "Not Available On This GPU";
        let full = self.canvas.full_display();
        let s = &mut self.settings;
        let before = (s.display, s.shading, s.xray);
        for (mode, icon, tip) in [
            (DisplayMode::Wireframe, "Display Wireframe", "Wireframe"),
            (DisplayMode::Solid, "Display Solid", "Solid"),
            (
                DisplayMode::SolidEdges,
                "Display Solid + Edges",
                "Solid + Edges",
            ),
        ] {
            let on = full || mode == DisplayMode::Solid;
            ui.add_enabled_ui(on, |ui| {
                if icon_toggle(ui, icon, s.display == mode, tip)
                    .on_disabled_hover_text(PLAIN)
                    .clicked()
                {
                    s.display = mode;
                }
            });
        }
        ui.separator();
        let shaded = s.display != DisplayMode::Wireframe;
        for (shading, icon, tip) in [
            (Shading::Flat, "Shade Flat", "Flat"),
            (Shading::Smooth, "Shade Smooth", "Smooth"),
            (Shading::Matcap, "Shade Matcap", "Matcap"),
        ] {
            let on = shaded && (full || shading == Shading::Flat);
            ui.add_enabled_ui(on, |ui| {
                let r = icon_toggle(ui, icon, s.shading == shading, tip);
                let r = if shaded {
                    r.on_disabled_hover_text(PLAIN)
                } else {
                    r
                };
                if r.clicked() {
                    s.shading = shading;
                }
            });
        }
        ui.separator();
        ui.add_enabled_ui(shaded && full, |ui| {
            let r = icon_toggle(
                ui,
                "X-Ray",
                s.xray,
                "X-Ray: See And Select Through The Mesh",
            );
            let r = if shaded {
                r.on_disabled_hover_text(PLAIN)
            } else {
                r
            };
            if r.clicked() {
                s.xray = !s.xray;
            }
        });
        before != (s.display, s.shading, s.xray)
    }

    // ----- Operations Bar ----------------------------------------------------

    /// The strip: the tabs' places from its top (the tabs are drawn by
    /// [`Self::tabs_overlay`]), and the camera icons at its foot, beside
    /// Operation Inputs, running up from the View Pie in the corner:
    /// Perspective / Parallel, Orbit, Pan, Zoom.
    fn tab_bar(&mut self, ui: &mut Ui) {
        let strip = ui.max_rect();
        self.strip = strip;
        let bottom = strip.top();
        ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
            ui.add_space(TAB_GAP);
            let pie_tip = self.key_tip("View Pie", Action::ViewPie);
            if strip_button(ui, "View Pie", &pie_tip).clicked() {
                self.canvas.open_pie();
            }
            let (icon, tip) = match self.canvas.projection() {
                Projection::Perspective => ("Perspective", "Perspective · Click For Parallel"),
                Projection::Parallel => ("Parallel", "Parallel · Click For Perspective"),
            };
            if strip_button(ui, icon, tip).clicked() {
                self.canvas.toggle_projection();
            }
            for (name, tool) in [
                ("Orbit", NavTool::Orbit),
                ("Pan", NavTool::Pan),
                ("Zoom", NavTool::Zoom),
            ] {
                let on = self.canvas.nav_tool() == tool;
                if strip_toggle(ui, name, on).clicked() {
                    self.canvas.toggle_nav(tool);
                }
            }
        });
        let right = self.settings.panel_side == PanelSide::Right;
        // From the window edge to TAB_PROTRUDE past the strip's canvas edge.
        let (x0, x1) = if right {
            (strip.left() - TAB_PROTRUDE, strip.right())
        } else {
            (strip.left(), strip.right() + TAB_PROTRUDE)
        };
        let mut y = bottom + TAB_GAP * 2.0;
        self.tab_layout = TABS
            .iter()
            .map(|tab| {
                let galley = ui.painter().layout_no_wrap(
                    tab.name.to_string(),
                    egui::FontId::proportional(13.0),
                    egui::Color32::PLACEHOLDER,
                );
                let rect = egui::Rect::from_min_max(
                    egui::pos2(x0, y),
                    egui::pos2(x1, y + galley.size().x + 2.0 * TAB_TEXT_PAD),
                );
                y = rect.bottom() + TAB_GAP;
                (rect, galley)
            })
            .collect();
    }

    /// The tabs, drawn over the canvas edge: each runs from the window edge
    /// and reaches [`TAB_PROTRUDE`] onto the canvas; its corners are square
    /// on the window edge and rounded on the canvas side. Closed tabs are a
    /// mid grey on the strip's white, lighter under the pointer; the open tab
    /// takes its panel's colour, with no border on the canvas side, so it
    /// runs into the panel. Text reads top to bottom with the bar on the
    /// right and bottom to top on the left.
    ///
    /// Resting the pointer on a tab opens its panel (after
    /// [`TAB_HOVER_SECS`], so crossing the strip opens nothing); clicking a
    /// tab opens it at once, and clicking the open tab closes it.
    fn tabs_overlay(&mut self, ctx: &egui::Context) {
        if self.tab_layout.is_empty() {
            return;
        }
        let open = self.settings.panel_open.then_some(self.tab());
        let right = self.settings.panel_side == PanelSide::Right;
        let now = ctx.input(|i| i.time);
        let layout = self.tab_layout.clone();
        let mut hovered_tab = None;
        let mut clicked = None;
        // Painted on a foreground layer, with clicks read straight from the
        // pointer: an Area here would claim the pointer over its whole extent
        // and swallow clicks meant for the panel beside the tabs.
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("tab_overlay"),
        ));
        let (hover_pos, clicked_at) = ctx.input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer
                    .primary_clicked()
                    .then(|| i.pointer.interact_pos())
                    .flatten(),
            )
        });
        // Only when nothing above the tabs (a menu, a popup) has the pointer.
        let free = |p: egui::Pos2| {
            ctx.layer_id_at(p)
                .is_none_or(|l| l.order <= egui::Order::Foreground)
        };
        let visuals = ctx.global_style().visuals.clone();
        let panel_fill = visuals.panel_fill;
        let border = visuals.widgets.noninteractive.bg_stroke;
        let r = f32::from(TAB_RADIUS);
        let radius = egui::CornerRadius {
            nw: if right { TAB_RADIUS } else { 0 },
            sw: if right { TAB_RADIUS } else { 0 },
            ne: if right { 0 } else { TAB_RADIUS },
            se: if right { 0 } else { TAB_RADIUS },
        };
        for (i, (rect, galley)) in layout.into_iter().enumerate() {
            let tab = i as u8;
            let active = open == Some(tab);
            let hovered = hover_pos.is_some_and(|p| rect.contains(p) && free(p));
            if hovered {
                hovered_tab = Some(tab);
            }
            if clicked_at.is_some_and(|p| rect.contains(p) && free(p)) {
                clicked = Some((tab, active));
            }
            if active {
                painter.rect_filled(rect, radius, panel_fill);
                // Border along the top and bottom and round the canvas-side
                // corners; open along the tip, where the panel joins, and at
                // the window edge.
                let (edge, tip) = if right {
                    (rect.right(), rect.left() + 0.5)
                } else {
                    (rect.left(), rect.right() - 0.5)
                };
                let inward = if right { 1.0 } else { -1.0 };
                let cx = tip + inward * r;
                let mut top = vec![egui::pos2(edge, rect.top() + 0.5)];
                top.extend(tip_arc(
                    egui::pos2(cx, rect.top() + r),
                    r - 0.5,
                    right,
                    true,
                ));
                painter.add(egui::Shape::line(top, border));
                let mut bottom = vec![egui::pos2(edge, rect.bottom() - 0.5)];
                bottom.extend(tip_arc(
                    egui::pos2(cx, rect.bottom() - r),
                    r - 0.5,
                    right,
                    false,
                ));
                painter.add(egui::Shape::line(bottom, border));
            } else {
                let fill = if hovered { TAB_HOVER } else { TAB_FILL };
                painter.rect_filled(rect, radius, fill);
            }
            let colour = if active {
                egui::Color32::from_gray(20)
            } else {
                TAB_TEXT
            };
            // Read top to bottom on the right (a quarter turn clockwise),
            // bottom to top on the left (anticlockwise).
            let h = galley.size().y;
            let (pos, angle) = if right {
                (
                    egui::pos2(rect.center().x + h * 0.5, rect.top() + TAB_TEXT_PAD),
                    std::f32::consts::FRAC_PI_2,
                )
            } else {
                (
                    egui::pos2(rect.center().x - h * 0.5, rect.bottom() - TAB_TEXT_PAD),
                    -std::f32::consts::FRAC_PI_2,
                )
            };
            painter.add(egui::epaint::TextShape::new(pos, galley, colour).with_angle(angle));
        }
        if let Some((tab, active)) = clicked {
            // A click just after the pointer opened this tab keeps it open.
            let just_opened = active && now - self.tab_opened_at < TAB_CLICK_GRACE_SECS;
            if active && !just_opened {
                self.settings.panel_open = false;
            } else {
                self.open_tab_panel(tab, now);
            }
            self.settings.save(&self.paths.config);
        }
        // Opening on a resting pointer.
        match (hovered_tab, self.tab_hover) {
            (Some(tab), Some((t, since))) if t == tab => {
                let waited = now - since;
                if open != Some(tab) {
                    if waited >= TAB_HOVER_SECS {
                        self.open_tab_panel(tab, now);
                        self.settings.save(&self.paths.config);
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                            TAB_HOVER_SECS - waited,
                        ));
                    }
                }
            }
            (Some(tab), _) => {
                self.tab_hover = Some((tab, now));
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(TAB_HOVER_SECS));
            }
            (None, _) => self.tab_hover = None,
        }
    }

    /// Opens tab `tab`'s panel (swapping out any other), noting when.
    fn open_tab_panel(&mut self, tab: u8, now: f64) {
        self.settings.panel_open = true;
        self.settings.panel_tab = tab;
        self.tab_opened_at = now;
    }

    /// The open tab, kept within the tabs there are.
    fn tab(&self) -> u8 {
        self.settings.panel_tab.min(TABS.len() as u8 - 1)
    }

    /// The open tab's panel. It slides out from under its tab's tip over the
    /// canvas ([`PANEL_SLIDE_SECS`]), and back in when it closes; it runs
    /// from the top of the canvas down to `bottom` (above Operation Inputs),
    /// and at least to the foot of its tab. Its border is left open where the
    /// tab joins it.
    fn side_panel(&mut self, ui: &mut Ui, view: egui::Rect, bottom: f32) {
        let open = self.settings.panel_open;
        if open {
            self.shown_tab = self.tab();
        }
        let out =
            ui.ctx()
                .animate_bool_with_time(egui::Id::new("panel_slide"), open, PANEL_SLIDE_SECS);
        let tab = usize::from(self.shown_tab);
        if out <= 0.0 || tab >= TABS.len() {
            return;
        }
        let right = self.settings.panel_side == PanelSide::Right;
        let joint = self.tab_layout.get(tab).map(|(r, _)| *r);
        // The panel's edge meets the tab's tip.
        let tip = match (joint, right) {
            (Some(j), true) => j.left(),
            (Some(j), false) => j.right(),
            (None, true) => view.right(),
            (None, false) => view.left(),
        };
        let travel = (1.0 - out) * PANEL_WIDTH;
        let (x, clip) = if right {
            (
                tip - PANEL_WIDTH + travel,
                egui::Rect::from_x_y_ranges(view.left()..=tip, view.y_range()),
            )
        } else {
            (
                tip - travel,
                egui::Rect::from_x_y_ranges(tip..=view.right(), view.y_range()),
            )
        };
        let reach = joint.map_or(0.0, |j| j.bottom() + TAB_GAP);
        let height = (bottom - view.top() - 20.0)
            .max(80.0)
            .max(reach - view.top());
        let fill = ui.visuals().panel_fill;
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        egui::Area::new(egui::Id::new("side_panel"))
            .fixed_pos(egui::pos2(x, view.top()))
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                ui.set_clip_rect(clip);
                let shown = egui::Frame::new()
                    .fill(fill)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width(PANEL_WIDTH - 12.0);
                        ui.set_height(height);
                        self.panel_contents(ui, tab);
                    });
                // The border, inside the panel's edge, open along the tab.
                let r = shown.response.rect.shrink(0.5);
                let painter = ui.painter().clone();
                let (near, far) = if right {
                    (r.right(), r.left())
                } else {
                    (r.left(), r.right())
                };
                painter.line_segment([r.left_top(), r.right_top()], border);
                painter.line_segment([r.left_bottom(), r.right_bottom()], border);
                painter.line_segment(
                    [egui::pos2(far, r.top()), egui::pos2(far, r.bottom())],
                    border,
                );
                let gap = joint.map(|j| {
                    (
                        j.top() + f32::from(TAB_RADIUS),
                        j.bottom() - f32::from(TAB_RADIUS),
                    )
                });
                match gap {
                    Some((a, b)) => {
                        painter
                            .line_segment([egui::pos2(near, r.top()), egui::pos2(near, a)], border);
                        painter.line_segment(
                            [egui::pos2(near, b), egui::pos2(near, r.bottom())],
                            border,
                        );
                    }
                    None => {
                        painter.line_segment(
                            [egui::pos2(near, r.top()), egui::pos2(near, r.bottom())],
                            border,
                        );
                    }
                }
            });
    }

    /// Operation Inputs: a fixed box in the canvas's bottom corner on the
    /// panel side, apart from the panels so it shows with every panel
    /// closed. Returns the box's rectangle.
    fn operation_inputs_box(&mut self, ui: &mut Ui, view: egui::Rect) -> egui::Rect {
        let right = self.settings.panel_side == PanelSide::Right;
        let (pivot, corner) = if right {
            (egui::Align2::RIGHT_BOTTOM, view.right_bottom())
        } else {
            (egui::Align2::LEFT_BOTTOM, view.left_bottom())
        };
        let r = egui::Area::new(egui::Id::new("operation_inputs_box"))
            .fixed_pos(corner)
            .pivot(pivot)
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        // Its far edge lines up with the panel's, which
                        // starts at the tab's tip, TAB_PROTRUDE onto the
                        // canvas (14: the margins and the stroke).
                        ui.set_width(PANEL_WIDTH + TAB_PROTRUDE - 14.0);
                        ui.strong("Operation Inputs");
                        if let Some(tool) = self.canvas.select_tool() {
                            self.select_inputs(ui, tool);
                        }
                        if let Some(tool) = self.canvas.trim_tool()
                            && crate::trim::inputs(ui, tool, &mut self.settings.trim)
                        {
                            self.brush_unsaved = true;
                        }
                        if self.canvas.insert_on() {
                            self.insert_inputs(ui);
                        }
                        if self.canvas.curve_on() {
                            self.curve_inputs(ui);
                        }
                        if let Some(kind) = self.canvas.measure_tool() {
                            self.measure_inputs(ui, kind);
                        }
                        match (self.canvas.brush(), self.mask_from) {
                            (Some(kind), _) => {
                                let mut b = self.settings.brush(kind);
                                let group_names: Vec<String> = self
                                    .canvas
                                    .active_mesh()
                                    .map(|m| {
                                        m.vertex_groups().iter().map(|g| g.name.clone()).collect()
                                    })
                                    .unwrap_or_default();
                                if crate::sculpt::inputs(
                                    ui,
                                    kind,
                                    &mut b,
                                    &self.tip_names.1,
                                    &group_names,
                                ) {
                                    self.settings.set_brush(kind, b);
                                    self.brush_unsaved = true;
                                }
                                // The other objects' names, for Scene
                                // Project's and Shrinkwrap Mode's targets.
                                let others: Vec<String> = {
                                    let scene = self.canvas.scene();
                                    scene
                                        .objects
                                        .iter()
                                        .enumerate()
                                        .filter(|&(i, _)| Some(i) != scene.active)
                                        .map(|(_, o)| o.mesh.name.clone())
                                        .collect()
                                };
                                if kind == werks_brush::settings::BrushKind::VectorDisplacement {
                                    self.make_vdm_inputs(ui);
                                }
                                if kind == werks_brush::settings::BrushKind::SceneProject {
                                    crate::sculpt::project_target_inputs(
                                        ui,
                                        &mut self.project_targets,
                                        &others,
                                    );
                                }
                                if self.settings.dyntopo.on
                                    && kind.changes_topology()
                                    && crate::sculpt::detail_inputs(ui, &mut self.settings.dyntopo)
                                {
                                    self.brush_unsaved = true;
                                }
                                if self.settings.wrap.on
                                    && !kind.is_volume()
                                    && !kind.paints_mask()
                                    && crate::sculpt::wrap_inputs(
                                        ui,
                                        &mut self.settings.wrap,
                                        &mut self.wrap_target,
                                        &others,
                                    )
                                {
                                    self.brush_unsaved = true;
                                }
                                if crate::sculpt::symmetry_inputs(ui, &mut self.settings.symmetry) {
                                    self.brush_unsaved = true;
                                }
                            }
                            (None, Some(which)) => {
                                let (changed, apply) = crate::sculpt::mask_from_inputs(
                                    ui,
                                    which,
                                    &mut self.settings.mask_from,
                                );
                                if changed {
                                    self.brush_unsaved = true;
                                }
                                if apply {
                                    self.pending_mask = Some(which.op(self.settings.mask_from));
                                }
                                if !self.canvas.sculpt_ready() {
                                    ui.weak("Getting Ready…");
                                }
                            }
                            (None, None) if self.canvas.expand_on() => {
                                ui.strong("Mask Expand");
                                if crate::sculpt::symmetry_inputs(ui, &mut self.settings.symmetry) {
                                    self.brush_unsaved = true;
                                }
                            }
                            (None, None)
                                if self.library_open
                                    || self.to_volume.is_some()
                                    || self.extract_open
                                    || self.hollow_open
                                    || self.lattice_open
                                    || self.uniformity_open
                                    || self.transform_open
                                    || self.origin_open
                                    || self.cursor_open
                                    || self.boolean_open
                                    || self.graft_open
                                    || self.modifier_inputs_shown()
                                    || self.canvas.construct_tool().is_some()
                                    || self.canvas.select_tool().is_some()
                                    || self.canvas.trim_tool().is_some()
                                    || self.canvas.insert_on()
                                    || self.canvas.curve_on()
                                    || self.canvas.measure_tool().is_some() => {}
                            (None, None) => {
                                ui.weak("No Tool Needs Values");
                            }
                        }
                        if self.library_open {
                            self.library_inputs(ui);
                        }
                        if let Some(tool) = self.canvas.construct_tool() {
                            self.construct_inputs(ui, tool);
                        }
                        if self.extract_open {
                            self.extract_inputs(ui);
                        }
                        if self.hollow_open {
                            self.hollow_inputs(ui);
                        }
                        if self.lattice_open {
                            self.lattice_inputs(ui);
                        }
                        if self.uniformity_open {
                            self.uniformity_inputs(ui);
                        }
                        if self.transform_open {
                            self.transform_inputs(ui);
                        }
                        if self.origin_open {
                            self.set_origin_inputs(ui);
                        }
                        if self.cursor_open {
                            self.cursor_inputs(ui);
                        }
                        if self.boolean_open {
                            self.boolean_inputs(ui);
                        }
                        if self.graft_open {
                            self.graft_inputs(ui);
                        }
                        if self.modifier_inputs_shown() {
                            self.modifier_inputs(ui);
                        }
                        if self.to_volume.is_some() {
                            self.volume_inputs(ui);
                        }
                    });
            });
        r.response.rect
    }

    // ----- panels and toolbars -----------------------------------------------

    /// Tab `tab`'s panel: the tab's own groups, scrolling, then the Select
    /// group pinned at its foot, just above Operation Inputs, so it never
    /// scrolls away. The Select
    /// group's height is taken from the frame before.
    fn panel_contents(&mut self, ui: &mut Ui, tab: usize) {
        let id = egui::Id::new("select_group_height");
        let select_height: f32 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or(0.0);
        let room = (ui.available_height() - select_height - 8.0).max(60.0);
        ScrollArea::vertical()
            .max_height(room)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.customising {
                    ui.horizontal(|ui| {
                        ui.strong("Customising toolbars");
                        if ui.button("Done").clicked() {
                            self.customising = false;
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Drag buttons to reorder or move them; drag to Hidden to remove.",
                            )
                            .small(),
                        )
                        .wrap(),
                    );
                    ui.add_space(4.0);
                }
                if TABS
                    .get(tab)
                    .is_some_and(|t| t.name == commands::VERTEX_GROUPS)
                {
                    self.vertex_groups_panel(ui);
                    ui.add_space(6.0);
                    self.layout_groups(ui, tab + 1);
                } else if tab == crate::modifiers::modifiers_tab() as usize {
                    self.stack_window(ui);
                    ui.add_space(6.0);
                    self.layout_groups(ui, tab + 1);
                } else if TABS.get(tab).is_some_and(|t| t.name == "Detail") {
                    self.sculpt_layers_panel(ui);
                    ui.add_space(6.0);
                    self.layout_groups(ui, tab + 1);
                } else {
                    self.layout_groups(ui, tab + 1);
                }
            });
        ui.separator();
        let top = ui.cursor().top();
        self.layout_groups(ui, 0);
        let used = ui.cursor().top() - top;
        if (used - select_height).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(id, used));
            ui.ctx().request_repaint();
        }
    }

    /// The groups of panel layout `layout`, with their customising controls.
    fn layout_groups(&mut self, ui: &mut Ui, layout: usize) {
        let mut change = None;
        let groups = self.layouts[layout].groups.clone();
        let count = groups.len();
        for (gi, group) in groups.iter().enumerate() {
            if group.floating.is_some() || (group.tools.is_empty() && !self.customising) {
                continue;
            }
            self.group_header(ui, gi, count, group, &mut change);
            self.group_buttons(ui, gi, group, &mut change);
            ui.add_space(4.0);
        }
        if self.customising {
            self.hidden_tray(ui, layout, &mut change);
        }
        if let Some(c) = change {
            self.change_panel(layout, c);
        }
    }

    /// A group's title, with Up / Down / Float while customising.
    fn group_header(
        &mut self,
        ui: &mut Ui,
        gi: usize,
        count: usize,
        group: &GroupLayout,
        change: &mut Option<PanelChange>,
    ) {
        if !self.customising {
            group_title(ui, &group.title);
            return;
        }
        ui.horizontal(|ui| {
            group_title(ui, &group.title);
            if ui.add_enabled(gi > 0, Button::new("Up").small()).clicked() {
                *change = Some(PanelChange::Shift(gi, -1));
            }
            if ui
                .add_enabled(gi + 1 < count, Button::new("Down").small())
                .clicked()
            {
                *change = Some(PanelChange::Shift(gi, 1));
            }
            if ui
                .add_enabled(!group.tools.is_empty(), Button::new("Float").small())
                .on_hover_text("Float this group over the canvas as a toolbar")
                .clicked()
            {
                let step = gi as f32 * FLOAT_STAGGER;
                *change = Some(PanelChange::Float(
                    gi,
                    Some([FLOAT_X + step, FLOAT_Y + step]),
                ));
            }
        });
    }

    /// A group's buttons. While customising, each button can be dragged, and
    /// dropping a button on another inserts it before that one; dropping on
    /// the group's empty space appends it.
    fn group_buttons(
        &mut self,
        ui: &mut Ui,
        gi: usize,
        group: &GroupLayout,
        change: &mut Option<PanelChange>,
    ) {
        let area = ui
            .horizontal_wrapped(|ui| {
                if group.tools.is_empty() {
                    ui.weak("(drop buttons here)");
                }
                for (ti, name) in group.tools.iter().enumerate() {
                    let Some(slot) = commands::find_slot(name) else {
                        continue;
                    };
                    if self.customising {
                        let resp = draggable_button(ui, slot);
                        if let Some(p) = resp.dnd_release_payload::<DragTool>()
                            && p.0 != *name
                        {
                            *change = Some(PanelChange::Move(p.0.clone(), gi, Some(ti)));
                        }
                    } else {
                        self.tool_button(ui, slot);
                    }
                }
            })
            .response;
        if self.customising
            && change.is_none()
            && let Some(p) = area.dnd_release_payload::<DragTool>()
        {
            *change = Some(PanelChange::Move(p.0.clone(), gi, None));
        }
    }

    /// The tray of layout `layout`'s hidden buttons shown while customising:
    /// drop a button here to hide it, drag one out to add it to a group.
    fn hidden_tray(&mut self, ui: &mut Ui, layout: usize, change: &mut Option<PanelChange>) {
        ui.small(if layout == 0 {
            "Hidden (Select)"
        } else {
            "Hidden"
        });
        let hidden = self.layouts[layout].hidden.clone();
        let frame = egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_min_size(Vec2::new(ui.available_width(), TOOL_BUTTON_SIZE));
            ui.horizontal_wrapped(|ui| {
                if hidden.is_empty() {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new("Drag buttons here to hide them.").weak(),
                        )
                        .wrap(),
                    );
                }
                for name in &hidden {
                    if let Some(slot) = commands::find_slot(name) {
                        draggable_button(ui, slot);
                    }
                }
            });
        });
        if change.is_none()
            && let Some(p) = frame.response.dnd_release_payload::<DragTool>()
        {
            *change = Some(PanelChange::Hide(p.0.clone()));
        }
    }

    /// Groups floating over the canvas, as small toolbars, from every layout.
    /// Their positions are saved when moved; while customising they also take
    /// dropped buttons and can be docked back.
    fn floating_toolbars(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        for tab in 0..self.layouts.len() {
            let groups = self.layouts[tab].groups.clone();
            let mut change = None;
            let mut moved = None;
            for (gi, group) in groups.iter().enumerate() {
                let Some(pos) = group.floating else { continue };
                let shown = egui::Window::new(&group.title)
                    .id(egui::Id::new(("floating_group", tab, &group.title)))
                    .default_pos(egui::pos2(pos[0], pos[1]))
                    .resizable(false)
                    .collapsible(false)
                    .default_width(FLOAT_WIDTH)
                    .show(&ctx, |ui| {
                        ui.set_max_width(FLOAT_WIDTH);
                        if self.customising && ui.small_button("Dock").clicked() {
                            change = Some(PanelChange::Float(gi, None));
                        }
                        self.group_buttons(ui, gi, group, &mut change);
                    });
                if let Some(shown) = shown {
                    let at = shown.response.rect.min;
                    let released = ctx.input(|i| i.pointer.any_released());
                    if released && ((at.x - pos[0]).abs() > 0.5 || (at.y - pos[1]).abs() > 0.5) {
                        moved = Some((gi, [at.x, at.y]));
                    }
                }
            }
            if let Some(c) = change {
                self.change_panel(tab, c);
            } else if let Some((gi, p)) = moved {
                self.change_panel(tab, PanelChange::Float(gi, Some(p)));
            }
        }
    }

    /// A panel button showing the tool's icon (or its short label if it has
    /// none). Tools not built yet are greyed.
    fn tool_button(&mut self, ui: &mut Ui, slot: &ToolSlot) {
        let size = Vec2::splat(TOOL_BUTTON_SIZE);
        let command = commands::command(slot.name);
        let nav = self.canvas.nav_tool();
        let active = match command {
            Some(Command::Orbit) => nav == NavTool::Orbit,
            Some(Command::Pan) => nav == NavTool::Pan,
            Some(Command::Zoom) => nav == NavTool::Zoom,
            Some(Command::Brush(kind)) => self.canvas.brush() == Some(kind),
            Some(Command::DynamicTopology) => self.settings.dyntopo.on,
            Some(Command::ShrinkwrapMode) => self.settings.wrap.on,
            Some(Command::Mirror(k)) => self.settings.symmetry.mirror[k],
            Some(Command::Radial) => self.settings.symmetry.radial,
            Some(Command::MaskExpand) => self.canvas.expand_on(),
            Some(Command::MaskFrom(src)) => self.mask_from == Some(src),
            Some(Command::ClearMask | Command::InvertMask) => false,
            Some(Command::Library) => self.library_open,
            Some(Command::Select(t)) => self.canvas.select_tool() == Some(t),
            Some(Command::Trim(t)) => self.canvas.trim_tool() == Some(t),
            Some(Command::Measure(k)) => self.canvas.measure_tool() == Some(k),
            Some(Command::InsertMesh) => self.canvas.insert_on(),
            Some(Command::CurveInsert) => self.canvas.curve_on(),
            Some(Command::SelectKind(k)) => self.canvas.select_kind() == k,
            Some(Command::SelectAll | Command::SelectNone | Command::Invert) => false,
            Some(Command::Groups) => self.vertex_groups_open(),
            Some(Command::ToVolume) => self.to_volume.is_some(),
            Some(Command::ToSurface) => false,
            Some(Command::Construct(t)) => self.canvas.construct_tool() == Some(t),
            Some(Command::ExtractShell) => self.extract_open,
            Some(Command::Hollow) => self.hollow_open,
            Some(Command::Lattice) => self.lattice_open,
            Some(Command::Uniformity) => self.uniformity_open,
            Some(Command::Transform) => self.transform_open,
            Some(Command::SetOrigin) => self.origin_open,
            Some(Command::Cursor) => self.cursor_open,
            Some(Command::Boolean) => self.boolean_open,
            Some(Command::Graft) => self.graft_open,
            Some(Command::AddModifier(_)) => false,
            Some(
                Command::Undo
                | Command::Redo
                | Command::Subdivide
                | Command::StepUp
                | Command::StepDown
                | Command::Reproject
                | Command::NewLayer
                | Command::RecordLayer
                | Command::MuteLayer,
            )
            | None => false,
        };
        let has_icon = icons::NAMES.contains(&slot.name);
        let label = if has_icon { "" } else { slot.short };
        // Undo and Redo only when there is something to take back or
        // bring back.
        let enabled = match command {
            None => false,
            Some(Command::Undo) => !self.undo.is_empty(),
            Some(Command::Redo) => !self.redo.is_empty(),
            // Scene Project works on the surface tier only.
            Some(Command::Brush(werks_brush::settings::BrushKind::SceneProject)) => !self
                .canvas
                .scene()
                .active()
                .is_some_and(|o| o.volume.is_some()),
            // Subdivide needs an active surface object; the steps need a
            // level to move to (M08).
            Some(Command::Subdivide) => self
                .canvas
                .scene()
                .active()
                .is_some_and(|o| o.volume.is_none()),
            Some(Command::StepUp) => self.detail_stack().is_some_and(|d| d.can_step_up()),
            Some(Command::StepDown) => self.detail_stack().is_some_and(|d| d.can_step_down()),
            // Reproject re-anchors detail, so it needs a level above the base.
            Some(Command::Reproject) => self.detail_stack().is_some_and(|d| d.top() > 0),
            // Sculpt layers are on the surface tier, dynamic topology off; the
            // steps need a layer to act on (M08 stage 3).
            Some(Command::NewLayer) => {
                !self.settings.dyntopo.on
                    && self
                        .canvas
                        .scene()
                        .active()
                        .is_some_and(|o| o.volume.is_none())
            }
            Some(Command::RecordLayer | Command::MuteLayer) => self
                .canvas
                .scene()
                .active()
                .is_some_and(|o| o.layers.as_ref().is_some_and(|l| !l.is_empty())),
            Some(_) => true,
        };
        let label = match command {
            // The brushes have no icons yet: their short labels.
            Some(_) if !has_icon => slot.short,
            Some(Command::Brush(_) | Command::DynamicTopology | Command::ShrinkwrapMode) => {
                slot.short
            }
            _ => label,
        };
        let response = ui.add_enabled(enabled, Button::new(label).min_size(size).selected(active));
        if has_icon && !matches!(command, Some(Command::Brush(_) | Command::DynamicTopology)) {
            let base = ui.visuals().widgets.inactive.fg_stroke.color;
            let color = if enabled {
                base
            } else {
                base.gamma_multiply(0.4)
            };
            icons::paint(ui.painter(), response.rect, slot.name, color);
        }
        match command {
            Some(command) => {
                if response.on_hover_text(slot.name).clicked() {
                    self.run(command);
                }
            }
            None => {
                response.on_disabled_hover_text(format!("{} — not available yet", slot.name));
            }
        }
    }

    /// Carries out a tool's command.
    fn run(&mut self, command: Command) {
        let tool = match command {
            Command::Orbit => NavTool::Orbit,
            Command::Pan => NavTool::Pan,
            Command::Zoom => NavTool::Zoom,
            Command::Undo => {
                self.undo_step();
                return;
            }
            Command::Redo => {
                self.redo_step();
                return;
            }
            Command::Brush(kind) => {
                let on = self.canvas.brush() != Some(kind);
                let volume = self
                    .canvas
                    .scene()
                    .active()
                    .is_some_and(|o| o.volume.is_some());
                if on && kind.is_volume() && !volume {
                    self.message =
                        Some(("Make It A Volume First: Surface To Volume".into(), self.now));
                    return;
                }
                self.canvas.set_brush(on.then_some(kind));
                self.mask_from = None;
                return;
            }
            Command::Mirror(k) => {
                self.settings.symmetry.mirror[k] = !self.settings.symmetry.mirror[k];
                self.settings.save(&self.paths.config);
                return;
            }
            Command::Radial => {
                self.settings.symmetry.radial = !self.settings.symmetry.radial;
                self.settings.save(&self.paths.config);
                return;
            }
            Command::MaskExpand => {
                let on = !self.canvas.expand_on();
                self.canvas.set_expand(on);
                self.mask_from = None;
                return;
            }
            Command::MaskFrom(which) => {
                if self.mask_from == Some(which) {
                    self.mask_from = None;
                } else {
                    self.mask_from = Some(which);
                    self.canvas.set_brush(None);
                    self.canvas.set_expand(false);
                }
                return;
            }
            Command::Select(tool) => {
                self.canvas.toggle_select(tool);
                self.mask_from = None;
                return;
            }
            Command::Trim(tool) => {
                self.canvas.toggle_trim(tool);
                self.mask_from = None;
                return;
            }
            Command::InsertMesh => {
                self.canvas.toggle_insert();
                self.mask_from = None;
                return;
            }
            Command::Measure(kind) => {
                self.canvas.toggle_measure(kind);
                self.mask_from = None;
                return;
            }
            Command::CurveInsert => {
                self.canvas.toggle_curve();
                self.mask_from = None;
                return;
            }
            Command::SelectKind(kind) => {
                let flips = self
                    .canvas
                    .active_mesh()
                    .map(|m| werks_mesh::selection::switch(m, kind))
                    .unwrap_or_default();
                self.select_edit(flips);
                self.canvas.set_select_kind(kind);
                if self.canvas.select_tool().is_none() {
                    self.canvas.toggle_select(crate::select::SelectTool::Tweak);
                    self.mask_from = None;
                }
                return;
            }
            Command::SelectAll | Command::SelectNone | Command::Invert => {
                use werks_mesh::selection;
                let kind = self.canvas.select_kind();
                let flips = self
                    .canvas
                    .active_mesh()
                    .map(|m| match command {
                        Command::SelectAll => selection::all(m, kind),
                        Command::SelectNone => selection::none(m, kind),
                        _ => selection::invert(m, kind),
                    })
                    .unwrap_or_default();
                self.select_edit(flips);
                return;
            }
            Command::ToVolume => {
                self.to_volume = if self.to_volume.is_some() {
                    None
                } else {
                    Some(None)
                };
                return;
            }
            Command::ToSurface => {
                self.make_surface();
                return;
            }
            Command::Construct(tool) => {
                self.canvas.toggle_construct(tool, self.settings.construct);
                self.mask_from = None;
                return;
            }
            Command::ExtractShell => {
                self.extract_open = !self.extract_open;
                return;
            }
            Command::Hollow => {
                self.hollow_open = !self.hollow_open;
                return;
            }
            Command::Lattice => {
                self.lattice_open = !self.lattice_open;
                return;
            }
            Command::Uniformity => {
                self.uniformity_open = !self.uniformity_open;
                return;
            }
            Command::Transform => {
                if self.transform_open {
                    self.take_back_transform();
                }
                self.transform_open = !self.transform_open;
                return;
            }
            Command::SetOrigin => {
                self.origin_open = !self.origin_open;
                return;
            }
            Command::Cursor => {
                self.cursor_open = !self.cursor_open;
                return;
            }
            Command::Boolean => {
                self.boolean_open = !self.boolean_open;
                return;
            }
            Command::Graft => {
                self.graft_open = !self.graft_open;
                return;
            }
            Command::Subdivide => {
                self.subdivide();
                return;
            }
            Command::StepUp => {
                self.step_detail(true);
                return;
            }
            Command::StepDown => {
                self.step_detail(false);
                return;
            }
            Command::Reproject => {
                self.reproject();
                return;
            }
            Command::NewLayer => {
                self.new_layer();
                return;
            }
            Command::RecordLayer => {
                self.toggle_layer_record();
                return;
            }
            Command::MuteLayer => {
                self.toggle_layer_mute();
                return;
            }
            Command::AddModifier(kind) => {
                self.add_modifier(kind);
                return;
            }
            Command::Groups => {
                // Opens the Vertex Groups tab (the suite's UI standard §1.1).
                let now = self.now;
                self.open_tab_panel(vertex_groups_tab(), now);
                return;
            }
            Command::Library => {
                self.library_open = !self.library_open;
                self.tip_names.0 = f64::NEG_INFINITY;
                return;
            }
            Command::ClearMask => {
                self.pending_mask = Some(crate::sculpt::MaskOp::Clear);
                return;
            }
            Command::InvertMask => {
                self.pending_mask = Some(crate::sculpt::MaskOp::Invert);
                return;
            }
            Command::DynamicTopology => {
                self.settings.dyntopo.on = !self.settings.dyntopo.on;
                self.settings.save(&self.paths.config);
                return;
            }
            Command::ShrinkwrapMode => {
                self.settings.wrap.on = !self.settings.wrap.on;
                self.settings.save(&self.paths.config);
                return;
            }
        };
        self.canvas.toggle_nav(tool);
    }

    /// Applies a change to layout `layout` and saves the layouts. A button
    /// dragged in from another layout is left where it was.
    fn change_panel(&mut self, layout: usize, change: PanelChange) {
        let layout = &mut self.layouts[layout];
        match change {
            PanelChange::Move(tool, group, before) => layout.move_tool(&tool, group, before),
            PanelChange::Hide(tool) => layout.hide(&tool),
            PanelChange::Shift(group, by) => {
                if let Some(to) = group.checked_add_signed(by) {
                    layout.move_group(group, to);
                }
            }
            PanelChange::Float(group, pos) => layout.set_floating(group, pos),
        }
        self.save_layouts();
    }

    /// Puts every layout into the settings and saves them.
    fn save_layouts(&mut self) {
        for (i, layout) in self.layouts.iter().enumerate() {
            self.settings
                .panel_layouts
                .insert(commands::layout_name(i).to_owned(), layout.clone());
        }
        self.settings.save(&self.paths.config);
    }

    /// Restores the Select group and the open tab's default panel.
    fn reset_panel(&mut self) {
        let tab = usize::from(self.tab()) + 1;
        for layout in [0, tab] {
            self.layouts[layout] = PanelLayout::from_defaults(&commands::defaults(layout));
        }
        self.save_layouts();
    }

    /// Carries out the action bound to a tapped key in the active keymap.
    pub fn key_tap(&mut self, key: TapKey) {
        if let Some(action) = self.keymap.tap_action(key) {
            self.run_key_action(action);
        }
    }

    /// Runs a shell-level keymap action (View Pie, Panel, Undo, Redo), from a
    /// key, a tap, or a pen barrel button. The brush and pie chords are
    /// matched at their own input sites.
    fn run_key_action(&mut self, action: Action) {
        match action {
            Action::ViewPie => self.canvas.toggle_pie_at_cursor(),
            Action::Panel => {
                self.settings.panel_open = !self.settings.panel_open;
                self.settings.save(&self.paths.config);
            }
            Action::Undo => self.undo_step(),
            Action::Redo => self.redo_step(),
            _ => {}
        }
    }

    /// While the Keys editor waits for a key, takes the first one pressed:
    /// Escape cancels, any other chord is bound to the waiting action
    /// (switching to Custom first). Runs before any key dispatch so the
    /// captured key reaches nothing else (0.0.67, M13).
    fn poll_keymap_capture(&mut self, ctx: &egui::Context) {
        let Some(action) = self.keymap_capture else {
            return;
        };
        let hit = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, modifiers)) = hit {
            self.keymap_capture = None;
            ctx.input_mut(|i| {
                let _ = i.consume_key(modifiers, key);
            });
            if key == egui::Key::Escape && modifiers.is_none() {
                return;
            }
            self.rebind(action, Chord::new(modifiers, key));
        }
    }

    /// Copies the active preset into Custom and switches to it, unless Custom
    /// is already active (so editing a preset never changes the preset).
    fn ensure_custom_keymap(&mut self) {
        if self.settings.keymap != Preset::Custom {
            self.keymap = std::mem::take(&mut self.keymap).into_custom();
            self.settings.keymap = Preset::Custom;
            self.settings.save(&self.paths.config);
        }
    }

    /// Binds `chord` to `action` in Custom and writes it.
    fn rebind(&mut self, action: Action, chord: Chord) {
        self.ensure_custom_keymap();
        self.keymap.assign(action, Binding::Key(chord));
        if let Err(why) = self.keymap.save_custom(&self.paths.config) {
            log::warn!("could not save Custom keymap: {why}");
        }
    }

    /// Puts `action`'s binding back as the preset Custom was copied from had
    /// it, and writes it.
    fn reset_binding(&mut self, action: Action) {
        self.ensure_custom_keymap();
        self.keymap.reset(action);
        if let Err(why) = self.keymap.save_custom(&self.paths.config) {
            log::warn!("could not save Custom keymap: {why}");
        }
    }

    /// Binds pen barrel button `pen` to `action` in Custom (or clears
    /// `action`'s pen button when `None`) and writes it.
    fn set_pen(&mut self, action: Action, pen: Option<PenButton>) {
        self.ensure_custom_keymap();
        match pen {
            Some(p) => self.keymap.assign(action, Binding::Pen(p)),
            None => {
                self.keymap.pens.remove(&action);
            }
        }
        if let Err(why) = self.keymap.save_custom(&self.paths.config) {
            log::warn!("could not save Custom keymap: {why}");
        }
    }

    /// Switches to keymap `preset` and reloads it.
    fn set_keymap_preset(&mut self, preset: Preset) {
        if preset != self.settings.keymap {
            self.settings.keymap = preset;
            self.settings.save(&self.paths.config);
            self.keymap = Keymap::load(preset, &self.paths.config);
            self.keymap_capture = None;
        }
    }

    /// `tip` with `action`'s tap after it, or its key when it has no tap, as
    /// the active keymap binds it.
    fn key_tip(&self, tip: &str, action: Action) -> String {
        if let Some(t) = self.keymap.taps.get(&action) {
            format!("{tip} \u{b7} {}", t.label())
        } else if let Some(c) = self.keymap.bindings.get(&action) {
            format!("{tip} \u{b7} {}", c.label())
        } else {
            tip.to_owned()
        }
    }

    // ----- the statistics overlay --------------------------------------------

    /// Starts the active object's figures on a worker when the scene has
    /// changed (and the overlay shows), and takes them when done; works out
    /// the scene's totals.
    /// What the figures are of: the scene's revision and the stack results
    /// drawn (0.0.39), as one key.
    fn stats_key(&self) -> u64 {
        let (scene, drawn) = self.canvas.drawn_revision();
        scene.wrapping_add(drawn << 40)
    }

    fn poll_stats(&mut self, ctx: &egui::Context) {
        let revision = self.stats_key();
        if let Some((r, rx)) = &self.stats_running
            && let Ok(s) = rx.try_recv()
        {
            self.stats = Some((*r, s));
            self.stats_running = None;
        }
        if !self.settings.show_statistics {
            return;
        }
        if self.totals.0 != revision {
            let scene = self.canvas.scene();
            let faces = (0..scene.objects.len())
                .filter_map(|i| self.canvas.drawn_mesh(i))
                .map(RawMesh::live_face_count)
                .sum();
            self.totals = (revision, scene.objects.len(), faces);
        }
        let current = self.stats.as_ref().is_some_and(|(r, _)| *r == revision);
        let running = self
            .stats_running
            .as_ref()
            .is_some_and(|(r, _)| *r == revision);
        if current || running {
            return;
        }
        let Some(mesh) = self
            .canvas
            .scene()
            .active
            .and_then(|i| self.canvas.drawn_mesh(i))
            .cloned()
        else {
            self.stats = None;
            return;
        };
        let (send, receive) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(statistics(&mesh));
            ctx.request_repaint();
        });
        self.stats_running = Some((revision, receive));
    }

    /// The overlay: plain lines in the canvas's top corner away from the
    /// Operations Bar, one each, never wrapped.
    fn statistics_overlay(&self, ui: &Ui, view: egui::Rect) {
        let left_side = self.settings.panel_side == PanelSide::Right;
        let (x, pivot, layout) = if left_side {
            (
                view.left() + 10.0,
                egui::Align2::LEFT_TOP,
                Layout::top_down(Align::Min),
            )
        } else {
            (
                view.right() - 10.0,
                egui::Align2::RIGHT_TOP,
                Layout::top_down(Align::Max),
            )
        };
        let grey = egui::Color32::from_gray(60);
        let text = |t: String| egui::RichText::new(t).size(12.0).color(grey);
        let revision = self.stats_key();
        let stats = self
            .stats
            .as_ref()
            .filter(|(r, _)| *r == revision)
            .map(|(_, s)| *s);
        let name = self
            .canvas
            .active_mesh()
            .map_or_else(|| "No Active Object".to_owned(), |m| m.name.clone());
        let (_, objects, faces) = self.totals;
        egui::Area::new(egui::Id::new("statistics_overlay"))
            .fixed_pos(egui::pos2(x, view.top() + 8.0))
            .pivot(pivot)
            .order(egui::Order::Middle)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.with_layout(layout, |ui| {
                    ui.label(text(name));
                    if let Some(f) = self.canvas.scene().active().and_then(|o| o.volume.as_ref()) {
                        ui.label(text(format!("Volume · Voxel {} mm", f.voxel)));
                    }
                    if self.canvas.active_mesh().is_some() {
                        match stats {
                            Some(s) => {
                                for line in statistics_lines(&s) {
                                    ui.label(text(line));
                                }
                            }
                            None => {
                                ui.label(text("Counting…".into()));
                            }
                        }
                    }
                    ui.add_space(4.0);
                    ui.label(text(format!(
                        "Scene: {} {} · Faces {}",
                        objects,
                        if objects == 1 { "Object" } else { "Objects" },
                        thousands(faces)
                    )));
                });
            });
    }

    // ----- the Objects list --------------------------------------------------

    /// The Objects list: in the canvas's bottom corner opposite Operation
    /// Inputs; collapsible. Each row: the eye, the padlock and the name,
    /// the active object's name strong; picked rows lit.
    fn objects_list(&mut self, ui: &mut Ui, view: egui::Rect) {
        let right = self.settings.panel_side == PanelSide::Right;
        let (pivot, corner) = if right {
            (egui::Align2::LEFT_BOTTOM, view.left_bottom())
        } else {
            (egui::Align2::RIGHT_BOTTOM, view.right_bottom())
        };
        let mut change = None;
        egui::Area::new(egui::Id::new("objects_list"))
            .fixed_pos(corner)
            .pivot(pivot)
            .order(egui::Order::Middle)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().panel_fill)
                    .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width(PANEL_WIDTH - 14.0);
                        egui::CollapsingHeader::new(egui::RichText::new("Objects").strong())
                            .id_salt("objects_list_header")
                            .default_open(true)
                            .show(ui, |ui| change = self.object_rows(ui));
                    });
            });
        if let Some(change) = change {
            self.change_objects(change);
        }
    }

    /// The Objects list's rows and its Combine button; returns what was
    /// asked for.
    fn object_rows(&mut self, ui: &mut Ui) -> Option<ObjectChange> {
        let scene = self.canvas.scene();
        if scene.is_empty() {
            ui.weak("No Objects");
            return None;
        }
        let mut change = None;
        ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for (i, o) in scene.objects.iter().enumerate() {
                ui.horizontal(|ui| {
                    if eye(ui, o.visible) {
                        change = Some(ObjectChange::Visible(i, !o.visible));
                    }
                    if padlock(ui, o.locked) {
                        change = Some(ObjectChange::Locked(i, !o.locked));
                    }
                    if let Some((at, name)) = &mut self.renaming
                        && *at == i
                    {
                        let edit = ui.text_edit_singleline(name);
                        edit.request_focus();
                        if ui.input(|k| k.key_pressed(egui::Key::Escape)) {
                            self.renaming = None;
                        } else if edit.lost_focus() {
                            change = Some(ObjectChange::Rename(i, name.clone()));
                        }
                        return;
                    }
                    let active = scene.active == Some(i);
                    let text = if active {
                        egui::RichText::new(&o.mesh.name).strong()
                    } else if o.visible {
                        egui::RichText::new(&o.mesh.name)
                    } else {
                        egui::RichText::new(&o.mesh.name).weak()
                    };
                    let r = ui.selectable_label(self.picked.contains(&i), text);
                    let r = r.on_hover_text(if o.locked {
                        "Locked · Cannot Be Active"
                    } else {
                        "Click Makes It Active · Ctrl-Click Picks Several · Double-Click Renames"
                    });
                    if r.double_clicked() {
                        self.renaming = Some((i, o.mesh.name.clone()));
                    } else if r.clicked() {
                        change = Some(if ui.input(|k| k.modifiers.command) {
                            ObjectChange::Pick(i)
                        } else {
                            ObjectChange::Activate(i)
                        });
                    }
                });
            }
        });
        ui.separator();
        let can_combine = self.picked.len() >= 2;
        if ui
            .add_enabled(can_combine, Button::new("Combine"))
            .on_hover_text("Puts The Picked Objects Into One, Without Joining Their Surfaces")
            .on_disabled_hover_text("Ctrl-Click Two Or More Objects First")
            .clicked()
        {
            change = Some(ObjectChange::Combine);
        }
        change
    }

    /// Carries out a change asked for in the Objects list. Every change
    /// but picking marks the file unsaved; Combine is one undo step.
    fn change_objects(&mut self, change: ObjectChange) {
        let edited = match change {
            ObjectChange::Visible(i, on) => self.canvas.edit_scene(|s| {
                s.set_visible(i, on);
                true
            }),
            ObjectChange::Locked(i, on) => self.canvas.edit_scene(|s| {
                s.set_locked(i, on);
                true
            }),
            ObjectChange::Activate(i) => {
                self.picked = vec![i];
                let changed = self
                    .canvas
                    .edit_scene(|s| s.active != Some(i) && s.activate(i));
                if !changed && !self.canvas.scene().can_activate(i) {
                    self.message = Some((
                        "A Hidden Or Locked Object Cannot Be Active".into(),
                        self.now,
                    ));
                }
                changed
            }
            ObjectChange::Pick(i) => {
                match self.picked.iter().position(|&p| p == i) {
                    Some(at) => {
                        self.picked.remove(at);
                    }
                    None => self.picked.push(i),
                }
                false
            }
            ObjectChange::Rename(i, name) => {
                self.renaming = None;
                self.canvas.edit_scene(|s| {
                    let before = s.objects[i].mesh.name.clone();
                    s.rename(i, name.trim()).as_deref() != Some(before.as_str())
                })
            }
            ObjectChange::Combine => self.combine(),
        };
        if edited {
            self.files.changed();
        }
    }

    /// Combines the picked objects (locked ones left out), as one undo step.
    fn combine(&mut self) -> bool {
        let scene = self.canvas.scene();
        let mut places: Vec<usize> = self
            .picked
            .iter()
            .copied()
            .filter(|&i| scene.objects.get(i).is_some_and(|o| !o.locked))
            .collect();
        places.sort_unstable();
        places.dedup();
        if places.len() < 2 {
            self.message = Some(("Pick Two Or More Unlocked Objects".into(), self.now));
            return false;
        }
        self.canvas.end_sculpt();
        self.forget_strokes();
        let scene = self.canvas.scene();
        let kept = Combined {
            objects: places.iter().map(|&i| scene.objects[i].clone()).collect(),
            active: scene.active,
            places: places.clone(),
        };
        let done = self.canvas.edit_scene(|s| s.combine(&places).is_some());
        if done {
            self.undo.push(UndoStep::Combine(kept));
            self.redo.clear();
            self.picked = vec![places[0]];
            self.message = Some((format!("Combined {} Objects", places.len()), self.now));
        }
        done
    }

    /// Undo: takes the last step back. A stroke of a session that has
    /// ended is dropped and the step before it taken.
    fn undo_step(&mut self) {
        self.evaluator.poke();
        while let Some(step) = self.undo.pop() {
            match step {
                UndoStep::Stack(place, before) => {
                    if let Some(after) = self.swap_stack(place, before) {
                        self.redo.push(RedoStep::Stack(place, after));
                    }
                    return;
                }
                UndoStep::Combine(c) => {
                    self.undo_combine(c);
                    return;
                }
                UndoStep::Replace(place, before) => {
                    let after = self.replace_object(place, *before);
                    self.redo.push(RedoStep::Replace(place, Box::new(after)));
                    return;
                }
                UndoStep::Edit(place, mut h) => {
                    let next = h.next_undo();
                    let moves = next.is_some_and(|e| !e.moved.is_empty());
                    let groups = next.is_some_and(werks_mesh::history::Edit::changes_groups);
                    if groups || moves {
                        self.canvas.end_sculpt();
                        self.forget_strokes();
                        self.files.changed();
                    }
                    if self.canvas.edit_marks(place, |m| h.undo(m)) {
                        self.redo.push(RedoStep::Edit(place, h));
                    }
                    if moves {
                        self.canvas.geometry_changed();
                    }
                    return;
                }
                UndoStep::Stroke(id) => {
                    if self.canvas.sculpt_session() == Some(id) && self.canvas.undo_stroke() {
                        self.redo.push(RedoStep::Stroke(id));
                        self.files.changed();
                        return;
                    }
                }
                UndoStep::Volume(place, edit) => {
                    if self.canvas.volume_step(place, &edit, true) {
                        self.redo.push(RedoStep::Volume(place, edit));
                        self.files.changed();
                        return;
                    }
                }
                UndoStep::Scene(before) => {
                    let after = self.swap_scene(*before);
                    self.redo.push(RedoStep::Scene(Box::new(after)));
                    return;
                }
                UndoStep::Profiles(before) => {
                    let after = self.canvas.swap_profiles(*before);
                    self.redo.push(RedoStep::Profiles(Box::new(after)));
                    self.files.changed();
                    return;
                }
                UndoStep::Origin(place, before) => {
                    if let Some(after) = self.canvas.swap_origin(place, before) {
                        self.redo.push(RedoStep::Origin(place, after));
                        self.files.changed();
                    }
                    return;
                }
            }
        }
    }

    /// Redo: does the last step taken back again.
    fn redo_step(&mut self) {
        self.evaluator.poke();
        while let Some(step) = self.redo.pop() {
            match step {
                RedoStep::Stack(place, after) => {
                    if let Some(before) = self.swap_stack(place, after) {
                        self.undo.push(UndoStep::Stack(place, before));
                    }
                    return;
                }
                RedoStep::Combine(places) => {
                    self.redo_combine(places);
                    return;
                }
                RedoStep::Replace(place, after) => {
                    let before = self.replace_object(place, *after);
                    self.undo.push(UndoStep::Replace(place, Box::new(before)));
                    return;
                }
                RedoStep::Edit(place, mut h) => {
                    let next = h.next_redo();
                    let moves = next.is_some_and(|e| !e.moved.is_empty());
                    let groups = next.is_some_and(werks_mesh::history::Edit::changes_groups);
                    if groups || moves {
                        self.canvas.end_sculpt();
                        self.forget_strokes();
                        self.files.changed();
                    }
                    if self.canvas.edit_marks(place, |m| h.redo(m)) {
                        self.undo.push(UndoStep::Edit(place, h));
                    }
                    if moves {
                        self.canvas.geometry_changed();
                    }
                    return;
                }
                RedoStep::Stroke(id) => {
                    if self.canvas.sculpt_session() == Some(id) && self.canvas.redo_stroke() {
                        self.undo.push(UndoStep::Stroke(id));
                        self.files.changed();
                        return;
                    }
                }
                RedoStep::Volume(place, edit) => {
                    if self.canvas.volume_step(place, &edit, false) {
                        self.undo.push(UndoStep::Volume(place, edit));
                        self.files.changed();
                        return;
                    }
                }
                RedoStep::Scene(after) => {
                    let before = self.swap_scene(*after);
                    self.undo.push(UndoStep::Scene(Box::new(before)));
                    return;
                }
                RedoStep::Profiles(after) => {
                    let before = self.canvas.swap_profiles(*after);
                    self.undo.push(UndoStep::Profiles(Box::new(before)));
                    self.files.changed();
                    return;
                }
                RedoStep::Origin(place, after) => {
                    if let Some(before) = self.canvas.swap_origin(place, after) {
                        self.undo.push(UndoStep::Origin(place, before));
                        self.files.changed();
                    }
                    return;
                }
            }
        }
    }

    /// Puts `object` at `place`, ending any sculpting session; returns what
    /// was there. Marks the file unsaved.
    fn replace_object(&mut self, place: usize, object: SceneObject) -> SceneObject {
        self.canvas.end_sculpt();
        self.forget_strokes();
        let mut old = None;
        self.canvas.edit_scene(|s| {
            if let Some(o) = s.objects.get_mut(place) {
                old = Some(std::mem::replace(o, object));
            }
            true
        });
        self.files.changed();
        old.unwrap_or_else(|| SceneObject::new(RawMesh::new("")))
    }

    /// Puts `scene` in place of the canvas's, ending any sculpting
    /// session and keeping the view; returns the scene that was. Marks the
    /// file unsaved.
    fn swap_scene(&mut self, scene: werks_mesh::scene::Scene) -> werks_mesh::scene::Scene {
        self.canvas.end_sculpt();
        self.forget_strokes();
        let mut old = None;
        self.canvas.edit_scene(|s| {
            old = Some(std::mem::replace(s, scene));
            true
        });
        self.files.changed();
        old.unwrap_or_default()
    }

    /// Changes the scene with `edit` as one undo step of the whole scene;
    /// `edit` returns whether it changed anything.
    fn scene_step(&mut self, edit: impl FnOnce(&mut werks_mesh::scene::Scene) -> bool) -> bool {
        let before = self.canvas.scene().clone();
        let mut after = before.clone();
        if !edit(&mut after) {
            return false;
        }
        self.swap_scene(after);
        self.undo.push(UndoStep::Scene(Box::new(before)));
        self.redo.clear();
        true
    }

    /// Joins a Construct tool's shape (`invert`: the other of Add and
    /// Subtract) into the active volume object, as one undo step; with no
    /// volume object active, an addition makes a new one. Split cuts the
    /// active volume object in two.
    fn construct_apply(&mut self, built: crate::construct::Built, invert: bool) {
        use crate::construct::Built;
        use werks_volume::construct as c;
        let v = self.settings.construct;
        let subtract = v.subtract != invert;
        let active = self.canvas.scene().active;
        let volume_place = active.filter(|&i| self.canvas.scene().objects[i].volume.is_some());
        if let Built::Split(point, normal) = built {
            let Some(place) = volume_place else {
                self.message = Some(("Make It A Volume First: Surface To Volume".into(), self.now));
                return;
            };
            let field = self.canvas.scene().objects[place].volume.clone();
            let Some((front, back)) = field.and_then(|f| c::split(&f, point, normal)) else {
                self.message = Some(("The Plane Misses The Object".into(), self.now));
                return;
            };
            let made = |g: &werks_volume::grid::Grid, name: &str| {
                let mut mesh = werks_volume::extract::Surface::of(g).mesh.compacted();
                mesh.name = name.to_owned();
                (mesh, g.to_field())
            };
            self.scene_step(|s| {
                let name = s.objects[place].mesh.name.clone();
                let (mesh, field) = made(&front, &name);
                s.objects[place].mesh = mesh;
                s.objects[place].volume = Some(Box::new(field));
                let (mesh, field) = made(&back, &name);
                let at = s.add(mesh);
                s.objects[at].volume = Some(Box::new(field));
                s.active = Some(place);
                true
            });
            self.message = Some(("Split In Two".into(), self.now));
            return;
        }
        let (shape, lo, hi, name): (Box<dyn Fn(werks_geom::DVec3) -> f64 + Sync>, _, _, &str) =
            match built {
                Built::Primitive(p) => {
                    let (lo, hi) = p.bounds();
                    (Box::new(move |q| p.distance(q)), lo, hi, p.kind.name())
                }
                Built::Sweep(sw) => {
                    let (lo, hi) = sw.bounds();
                    (Box::new(move |q| sw.distance(q)), lo, hi, "Sweep")
                }
                Built::Lathe(l) => {
                    let (lo, hi) = l.bounds();
                    (Box::new(move |q| l.distance(q)), lo, hi, "Lathe")
                }
                Built::Split(..) => return,
            };
        let blend = v.blend.max(0.0);
        match volume_place {
            Some(place) => {
                let edit = self
                    .canvas
                    .volume_edit(place, |g| c::join(g, &shape, lo, hi, subtract, blend));
                match edit {
                    Some(e) if !e.is_empty() => {
                        self.undo.push(UndoStep::Volume(place, Box::new(e)));
                        self.redo.clear();
                        self.files.changed();
                    }
                    _ => self.message = Some(("Nothing Changed".into(), self.now)),
                }
            }
            None if subtract => {
                self.message = Some((
                    "Nothing To Take From: Make It A Volume First".into(),
                    self.now,
                ));
            }
            None => {
                // A new volume object, its voxel the shape's box diagonal
                // over 200 (Surface To Volume's default).
                let voxel = ((hi - lo).length() / 200.0).max(1e-3);
                let grid = c::new_field(voxel, &shape, lo, hi);
                let mut mesh = werks_volume::extract::Surface::of(&grid).mesh.compacted();
                mesh.name = name.to_owned();
                let field = grid.to_field();
                self.scene_step(|s| {
                    let at = s.add(mesh);
                    s.objects[at].volume = Some(Box::new(field));
                    true
                });
                self.message = Some((format!("Made {name}"), self.now));
            }
        }
    }

    /// A Construct tool's values: Primitives' kind and size, Spline Sweep's
    /// profile, the blend, Add or Subtract, and Apply.
    fn construct_inputs(&mut self, ui: &mut Ui, tool: crate::construct::ConstructTool) {
        use crate::construct::ConstructTool as T;
        use crate::settings::{PrimitiveKind, SweepProfile};
        ui.separator();
        ui.label(tool.name());
        let before = self.settings.construct;
        let v = &mut self.settings.construct;
        let mm = |ui: &mut Ui, label: &str, x: &mut f64, tip: &str| {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(
                    egui::DragValue::new(x)
                        .range(0.001..=10_000.0)
                        .speed(0.05)
                        .suffix(" mm"),
                )
                .on_hover_text(tip);
            });
        };
        match tool {
            T::Primitives => {
                ui.horizontal_wrapped(|ui| {
                    for k in PrimitiveKind::ALL {
                        ui.selectable_value(&mut v.primitive, k, k.primitive().name());
                    }
                });
                mm(ui, "Size", &mut v.size, "The Size A Primitive Is Placed At");
            }
            T::Sweep => {
                ui.horizontal(|ui| {
                    ui.label("Profile");
                    ui.selectable_value(&mut v.profile, SweepProfile::Circle, "Circle");
                    ui.selectable_value(&mut v.profile, SweepProfile::Rectangle, "Rectangle");
                });
                if v.profile == SweepProfile::Circle {
                    mm(ui, "Radius", &mut v.radius, "The Circle's Radius");
                } else {
                    mm(ui, "Width", &mut v.width, "The Rectangle's Width");
                    mm(
                        ui,
                        "Height",
                        &mut v.height,
                        "The Rectangle's Height, Kept Upright",
                    );
                }
            }
            T::Lathe | T::Split => {}
        }
        if tool != T::Split {
            ui.horizontal(|ui| {
                ui.label("Blend");
                ui.add(
                    egui::DragValue::new(&mut v.blend)
                        .range(0.0..=1000.0)
                        .speed(0.05)
                        .suffix(" mm"),
                )
                .on_hover_text("How Far The Shape Rounds Into The Volume");
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut v.subtract, false, "Add");
                ui.selectable_value(&mut v.subtract, true, "Subtract")
                    .on_hover_text("Ctrl + Enter Does The Other");
            });
        }
        if self.settings.construct != before {
            self.brush_unsaved = true;
        }
        let ready = self.canvas.construct_started();
        let label = if tool == T::Split { "Split" } else { "Apply" };
        if ui
            .add_enabled(ready, Button::new(label))
            .on_hover_text("Or Enter On The Canvas")
            .clicked()
        {
            self.canvas.request_construct(false);
        }
    }

    /// Extract Shell's values and Apply: the active surface object's masked
    /// area made a solid of the Thickness, Out or In, as a new object.
    fn extract_inputs(&mut self, ui: &mut Ui) {
        use crate::settings::ShellSide;
        ui.separator();
        ui.label("Extract Shell");
        let before = self.settings.construct;
        let v = &mut self.settings.construct;
        ui.horizontal(|ui| {
            ui.label("Thickness");
            ui.add(
                egui::DragValue::new(&mut v.thickness)
                    .range(0.001..=1000.0)
                    .speed(0.05)
                    .suffix(" mm"),
            )
            .on_hover_text("The Shell's Wall");
        });
        ui.horizontal(|ui| {
            ui.label("Side");
            ui.selectable_value(&mut v.side, ShellSide::Out, "Out")
                .on_hover_text("Along The Surface's Normals");
            ui.selectable_value(&mut v.side, ShellSide::In, "In")
                .on_hover_text("Against Them");
        });
        if self.settings.construct != before {
            self.brush_unsaved = true;
        }
        if ui.button("Apply").clicked() {
            self.extract_shell();
        }
    }

    /// Extract Shell: the masked area of the active surface object made a
    /// solid of the set thickness, as a new object (MeshForge's Thicken
    /// Shell, `werks_mesh::shell`); one undo step.
    fn extract_shell(&mut self) {
        use werks_mesh::shell;
        let Some(o) = self.canvas.scene().active() else {
            self.message = Some(("No Active Object".into(), self.now));
            return;
        };
        if o.volume.is_some() {
            self.message = Some((
                "Make It A Surface First: Volume To Surface".into(),
                self.now,
            ));
            return;
        }
        let name = format!("{} Shell", o.mesh.name);
        let Some(mut sheet) = shell::masked_sheet(&o.mesh, &name) else {
            self.message = Some(("Mask An Area First".into(), self.now));
            return;
        };
        let v = self.settings.construct;
        let values = shell::Values {
            ungrouped: shell::Row {
                thickness: v.thickness,
                meld: None,
            },
            side: match v.side {
                crate::settings::ShellSide::Out => shell::Side::Out,
                crate::settings::ShellSide::In => shell::Side::In,
            },
            ..Default::default()
        };
        match shell::shell(&sheet, &values) {
            Ok(made) => {
                werks_mesh::history::History::default().apply(&mut sheet, made.edit);
                let solid = sheet.compacted();
                self.scene_step(|s| {
                    s.add(solid);
                    true
                });
                self.message = Some(("Shell Extracted".into(), self.now));
            }
            Err(e) => self.message = Some((e.into(), self.now)),
        }
    }

    /// Hollow's values and Apply: the active volume object made a shell
    /// with a closed cavity, the Wall thick.
    fn hollow_inputs(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.label("Hollow");
        let before = self.settings.construct;
        let v = &mut self.settings.construct;
        ui.horizontal(|ui| {
            ui.label("Wall");
            ui.add(
                egui::DragValue::new(&mut v.wall)
                    .range(0.001..=1000.0)
                    .speed(0.05)
                    .suffix(" mm"),
            )
            .on_hover_text("The Shell's Thickness, Inward From The Surface");
        });
        ui.horizontal(|ui| {
            ui.label("Tolerance");
            ui.add(
                egui::DragValue::new(&mut v.tolerance)
                    .range(0.001..=1000.0)
                    .speed(0.01)
                    .suffix(" mm"),
            )
            .on_hover_text("How Far Over The Profile's Maximum Wall A Section May Read");
        });
        if self.settings.construct != before {
            self.brush_unsaved = true;
        }
        let busy = self.hollowing.is_some();
        if ui
            .add_enabled(!busy, Button::new(if busy { "Working…" } else { "Apply" }))
            .clicked()
        {
            self.start_hollow(ui.ctx().clone());
        }
    }

    /// Starts Hollow on the active volume object, on a worker.
    fn start_hollow(&mut self, ctx: egui::Context) {
        use werks_volume::hollow::{Limit, Refused, hollow};
        let wall = self.settings.construct.wall;
        if let Some(why) = self.profile_refuses(&[("The Wall", wall)]) {
            self.message = Some((why, self.now));
            return;
        }
        // Held to the part's profile's maximum wall (production notes §4.7).
        let limit = self
            .active_profile()
            .and_then(|p| p.max_wall_mm)
            .map(|maximum| Limit {
                maximum,
                tolerance: self.settings.construct.tolerance,
            });
        self.start_volume_job(ctx, "hollow", move |field| {
            let h = hollow(field, wall, limit).map_err(|e| match e {
                Refused::WallTooThin { least } => {
                    format!("The Wall Must Be At Least Two Voxels: {least:.2} mm")
                }
                Refused::NoRoom => "Too Thin To Hollow At This Wall".to_owned(),
                Refused::ToleranceTooFine { least } => {
                    format!("The Tolerance Must Be At Least Half A Voxel: {least:.2} mm")
                }
            })?;
            let mut said = if h.cavities == 1 {
                "Hollowed: 1 Cavity".to_owned()
            } else {
                format!("Hollowed: {} Cavities", h.cavities)
            };
            if h.dropped > 0 {
                said += &format!(" · {} Too Small, Filled", h.dropped);
            }
            let thin = (h.thin_share * 100.0).round();
            if thin > 0.0 {
                said += &format!(" · {thin}% Of The Surface Too Thin To Hollow");
            }
            if h.thinned > 0.0 {
                let pct = h.thinned * 100.0;
                said += &if pct < 0.1 {
                    " · Under 0.1% Thinned To The Profile's Maximum".to_owned()
                } else {
                    format!(" · {pct:.1}% Thinned To The Profile's Maximum")
                };
            }
            if let Some(t) = h.thickest {
                said += &format!(" · Thickest {t:.2} mm");
            }
            Ok((h.grid, said))
        });
    }

    /// The active object's material profile (its own, else the default).
    fn active_profile(&self) -> Option<&werks_mesh::profile::Profile> {
        let s = self.canvas.scene();
        s.active.and_then(|i| s.profile_of(i))
    }

    /// Why the active object's profile refuses one of `walls` (what, mm),
    /// if it does (production notes §4.7; 0.0.27).
    fn profile_refuses(&self, walls: &[(&str, f64)]) -> Option<String> {
        let p = self.active_profile()?;
        walls
            .iter()
            .find_map(|&(what, mm)| p.check_wall(what, mm).err())
    }

    /// Starts Lattice Infill on the active volume object, on a worker.
    fn start_lattice(&mut self, ctx: egui::Context) {
        use crate::settings::GradeAxis;
        use werks_volume::hollow::Limit;
        use werks_volume::lattice::{Grading, Refused, Values, fill};
        let c = self.settings.construct;
        let mut walls = vec![("The Wall", c.lattice_wall)];
        if c.shell > 0.0 {
            walls.push(("The Shell", c.shell));
        }
        if c.grade != GradeAxis::Off {
            walls.push(("The End Wall", c.end_wall));
        }
        if let Some(why) = self.profile_refuses(&walls) {
            self.message = Some((why, self.now));
            return;
        }
        // The part's profile's grading rate, else the one typed.
        let max_rate = self
            .active_profile()
            .and_then(|p| p.max_grading_rate_pct_per_mm)
            .unwrap_or(c.max_grading_pct);
        let axis = match c.grade {
            GradeAxis::Off => None,
            GradeAxis::X => Some(0),
            GradeAxis::Y => Some(1),
            GradeAxis::Z => Some(2),
        };
        let values = Values {
            kind: c.lattice.kind(),
            cell: c.cell,
            wall: c.lattice_wall,
            shell: c.shell.max(0.0),
            grading: axis.map(|axis| Grading {
                axis,
                end_wall: c.end_wall,
                max_rate,
            }),
            // Held to the part's profile's maximum wall (0.0.33).
            limit: self
                .active_profile()
                .and_then(|p| p.max_wall_mm)
                .map(|maximum| Limit {
                    maximum,
                    tolerance: c.tolerance,
                }),
        };
        self.start_volume_job(ctx, "lattice", move |field| {
            let f = fill(field, &values).map_err(|e| match e {
                Refused::TooThin { least } => {
                    format!("Walls And Shell Must Be At Least Two Voxels: {least:.2} mm")
                }
                Refused::CellTooSmall { least } => {
                    format!("The Cell Must Be At Least Twice The Wall: {least:.2} mm")
                }
                Refused::TooSteep { end_wall } => {
                    format!("Grading Too Steep: End Wall At Most {end_wall:.2} mm")
                }
                Refused::NoRoom => "Nothing Inside The Shell To Fill".to_owned(),
                Refused::ToleranceTooFine { least } => {
                    format!("The Tolerance Must Be At Least Half A Voxel: {least:.2} mm")
                }
            })?;
            let name = values.kind.name();
            let mut said = match f.voids {
                0 => format!("{name} Lattice Made: Openwork"),
                1 => format!("{name} Lattice Made: 1 Void To Drain"),
                n => format!("{name} Lattice Made: {n} Voids To Drain"),
            };
            if f.pockets > 0 {
                said += &format!(" · {} Sealed Pockets Filled", f.pockets);
            }
            if f.narrow {
                said += " · Channels Narrow For The Voxel: Use A Finer Voxel Or A Larger Cell";
            }
            if f.thinned > 0.0 {
                let pct = f.thinned * 100.0;
                said += &if pct < 0.1 {
                    " · Under 0.1% Thinned To The Profile's Maximum".to_owned()
                } else {
                    format!(" · {pct:.1}% Thinned To The Profile's Maximum")
                };
            }
            if let Some(t) = f.thickest {
                said += &format!(" · Thickest {t:.2} mm");
            }
            Ok((f.grid, said))
        });
    }

    /// Runs `job` on the active volume object's field on a worker; its
    /// grid replaces the object's field when it is done ([`Self::poll_hollowing`]).
    fn start_volume_job(
        &mut self,
        ctx: egui::Context,
        what: &'static str,
        job: impl FnOnce(
            &werks_mesh::field::Field,
        ) -> Result<(werks_volume::grid::Grid, String), String>
        + Send
        + 'static,
    ) {
        let Some(place) = self.canvas.scene().active else {
            self.message = Some(("No Active Object".into(), self.now));
            return;
        };
        let Some(field) = self.canvas.scene().objects[place].volume.clone() else {
            self.message = Some(("Make It A Volume First: Surface To Volume".into(), self.now));
            return;
        };
        let name = self.canvas.scene().objects[place].mesh.name.clone();
        let job: VolumeJob = Box::new(job);
        // M12 over-budget guard: a field whose longest edge in samples passes
        // the volume budget may stall, so ask before it runs.
        let edge = field.dims.iter().copied().max().unwrap_or(0) as u64 * 8;
        let budget = self
            .performance
            .estimates(&self.settings.performance)
            .map(|e| e.volume_edge);
        if let Some(budget) = budget
            && budget > 0
            && edge > budget
        {
            self.pending_volume = Some(PendingVolume {
                ctx,
                what,
                place,
                name,
                field,
                job,
                edge,
                budget,
            });
            return;
        }
        self.spawn_volume_job(ctx, what, place, name, field, job);
    }

    /// Spawns a volume `job` on a worker; its grid replaces the object's
    /// field when it is done ([`Self::poll_hollowing`]).
    fn spawn_volume_job(
        &mut self,
        ctx: egui::Context,
        what: &'static str,
        place: usize,
        name: String,
        field: Box<werks_mesh::field::Field>,
        job: VolumeJob,
    ) {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let made = job(&field).map(|(grid, said)| {
                let extracted = werks_volume::extract::Surface::of(&grid);
                let mut surface = extracted.mesh.compacted();
                surface.name = name;
                (grid.to_field(), surface, grid, extracted, said)
            });
            log::info!("{what}: {} ms", started.elapsed().as_millis());
            let _ = send.send(made);
            ctx.request_repaint();
        });
        self.hollowing = Some((place, self.model_state(), receive));
    }

    /// The over-budget question for a held-back volume job (M12): Continue
    /// runs it, Cancel drops it.
    fn volume_budget_question(&mut self, ctx: &egui::Context) {
        let Some((edge, budget)) = self.pending_volume.as_ref().map(|p| (p.edge, p.budget)) else {
            return;
        };
        let mut decision = None;
        crate::files::dialog(ctx, "Large Operation", |ui| {
            ui.label(format!(
                "This Would Build About {edge} Samples Across, Over The Estimated Budget Of {budget}. It May Stall."
            ));
            ui.horizontal(|ui| {
                if ui.button("Continue").clicked() {
                    decision = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    decision = Some(false);
                }
            });
        });
        match decision {
            Some(true) => {
                let p = self.pending_volume.take().expect("pending job present");
                self.spawn_volume_job(p.ctx, p.what, p.place, p.name, p.field, p.job);
            }
            Some(false) => self.pending_volume = None,
            None => {}
        }
    }

    /// Takes Hollow's or Lattice Infill's result: the object takes the new
    /// field, as one undo step; the bottom line says what was found.
    fn poll_hollowing(&mut self, ctx: &egui::Context) {
        let Some((place, source, rx)) = &self.hollowing else {
            return;
        };
        let Some(result) = worker_result(rx, ctx, *source, self.model_state()) else {
            return;
        };
        let place = *place;
        self.hollowing = None;
        let made = match result {
            Ok(value) => value,
            Err(why) => {
                self.message = Some((why.into(), self.now));
                return;
            }
        };
        let (field, surface, grid, extracted, said) = match made {
            Ok(m) => m,
            Err(said) => {
                self.message = Some((said, self.now));
                return;
            }
        };
        let Some(old) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        let object = SceneObject {
            mesh: surface,
            visible: old.visible,
            locked: old.locked,
            volume: Some(Box::new(field)),
            profile: old.profile,
            origin: old.origin,
            modifiers: old.modifiers.clone(),
            // The volume tier has no subdivision levels or sculpt layers.
            detail: None,
            layers: None,
        };
        let before = self.replace_object(place, object);
        self.canvas.offer_volume(place, grid, extracted);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.files.changed();
        self.message = Some((said, self.now));
    }

    /// The Uniformity Check's panel: the active part's profile's limits,
    /// Check, and each finding's share with Select.
    fn uniformity_inputs(&mut self, ui: &mut Ui) {
        use werks_mesh::uniformity::Finding;
        ui.separator();
        ui.label("Uniformity Check");
        let Some(place) = self.canvas.scene().active else {
            ui.weak("No Active Object");
            return;
        };
        let Some(profile) = self.active_profile().cloned() else {
            ui.weak("Set A Profile First: Edit → Material Profiles…");
            return;
        };
        ui.weak(format!("Profile: {}", profile.name));
        egui::Grid::new("uniformity_limits")
            .num_columns(2)
            .show(ui, |ui| {
                for f in Finding::ALL {
                    ui.label(f.name());
                    match f.limit(&profile) {
                        Some(v) => {
                            let unit = match f {
                                Finding::Abrupt => "% / mm",
                                Finding::Uneven => "%",
                                _ => "mm",
                            };
                            let what = match f {
                                Finding::TooThick => "Over",
                                Finding::TooThin => "Under",
                                Finding::Abrupt | Finding::Uneven => "Over",
                                Finding::TightCorner => "Radius Under",
                            };
                            ui.label(format!("{what} {v} {unit}"));
                        }
                        None => {
                            ui.weak("Blank: Not Checked");
                        }
                    }
                    ui.end_row();
                }
            });
        let busy = self.checking.is_some();
        if ui
            .add_enabled(!busy, Button::new(if busy { "Checking…" } else { "Check" }))
            .clicked()
        {
            self.start_check(ui.ctx().clone(), place, profile);
        }
        self.invalidate_check();
        let Some((at, _, report)) = &self.checked else {
            return;
        };
        if *at != place {
            return;
        }
        let mut pick = None;
        egui::Grid::new("uniformity_found")
            .num_columns(3)
            .show(ui, |ui| {
                for f in Finding::ALL {
                    let Some(list) = report.faces_of(f) else {
                        continue;
                    };
                    ui.label(f.name());
                    ui.label(format!("{:.1}%", report.share_of(f) * 100.0));
                    if ui
                        .add_enabled(!list.is_empty(), Button::new("Select"))
                        .on_hover_text("Select These Faces")
                        .clicked()
                    {
                        pick = Some(list.to_vec());
                    }
                    ui.end_row();
                }
            });
        if let Some(list) = pick {
            self.select_found(list);
        }
    }

    /// Selects `faces` of the active object in place of the selection, in
    /// Faces mode with Tweak on, so they show: one selection step.
    fn select_found(&mut self, faces: Vec<u32>) {
        use werks_mesh::selection::{self, Found, Kind, Mode};
        if self.canvas.select_kind() != Kind::Faces {
            self.run(Command::SelectKind(Kind::Faces));
        } else if self.canvas.select_tool().is_none() {
            self.canvas.toggle_select(crate::select::SelectTool::Tweak);
            self.mask_from = None;
        }
        let flips = self
            .canvas
            .active_mesh()
            .map(|m| selection::change(m, &Found::Faces(faces), Mode::Set))
            .unwrap_or_default();
        self.select_edit(flips);
    }

    /// Starts the Uniformity Check of object `place` against `profile`, on
    /// a worker.
    fn start_check(
        &mut self,
        ctx: egui::Context,
        place: usize,
        profile: werks_mesh::profile::Profile,
    ) {
        let mesh = self.canvas.scene().objects[place].mesh.clone();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let _ = send.send(werks_mesh::uniformity::check(&mesh, &profile));
            log::info!("uniformity: {} ms", started.elapsed().as_millis());
            ctx.request_repaint();
        });
        self.checked = None;
        self.checking = Some((place, self.model_state(), receive));
    }

    fn invalidate_check(&mut self) {
        if self.checked.as_ref().is_some_and(|(at, state, _)| {
            Some(*at) != self.canvas.scene().active || *state != self.model_state()
        }) {
            self.checked = None;
        }
    }

    fn poll_checking(&mut self, ctx: &egui::Context) {
        use werks_mesh::uniformity::Finding;
        self.invalidate_check();
        let Some((place, source, rx)) = &self.checking else {
            return;
        };
        let (place, source) = (*place, *source);
        let Some(result) = worker_result(rx, ctx, source, self.model_state()) else {
            return;
        };
        self.checking = None;
        let report = match result {
            Ok(Some(report)) if self.canvas.scene().active == Some(place) => report,
            Ok(None) => {
                self.message = Some(("Every Limit Is Blank: Nothing To Check".into(), self.now));
                return;
            }
            _ => {
                self.message = Some((
                    "Check Interrupted Or Part Changed · Check Again".into(),
                    self.now,
                ));
                return;
            }
        };
        let found: Vec<String> = Finding::ALL
            .iter()
            .filter(|&&f| report.share_of(f) > 0.0)
            .map(|&f| format!("{} {:.1}%", f.name(), report.share_of(f) * 100.0))
            .collect();
        self.message = Some((
            if found.is_empty() {
                "Uniform: Nothing Found Against The Profile".to_owned()
            } else {
                format!("Found: {}", found.join(" · "))
            },
            self.now,
        ));
        self.checked = Some((place, source, report));
    }

    /// Lattice Infill's values and Apply: the active volume object's inside
    /// filled with a TPMS sheet lattice behind a solid shell, or openwork.
    fn lattice_inputs(&mut self, ui: &mut Ui) {
        use crate::settings::{GradeAxis, LatticeKind};
        ui.separator();
        ui.label("Lattice Infill");
        let before = self.settings.construct;
        let v = &mut self.settings.construct;
        ui.horizontal_wrapped(|ui| {
            for k in LatticeKind::ALL {
                ui.selectable_value(&mut v.lattice, k, k.kind().name());
            }
        });
        let mm = |ui: &mut Ui, label: &str, value: &mut f64, low: f64, tip: &str| {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.add(
                    egui::DragValue::new(value)
                        .range(low..=1000.0)
                        .speed(0.05)
                        .suffix(" mm"),
                )
                .on_hover_text(tip);
            });
        };
        mm(ui, "Cell", &mut v.cell, 0.001, "One Cell's Size");
        mm(ui, "Wall", &mut v.lattice_wall, 0.001, "The Lattice's Wall");
        mm(
            ui,
            "Shell",
            &mut v.shell,
            0.0,
            "The Solid Outer Shell: 0 For Openwork",
        );
        ui.horizontal(|ui| {
            ui.label("Tolerance");
            ui.add(
                egui::DragValue::new(&mut v.tolerance)
                    .range(0.001..=1000.0)
                    .speed(0.01)
                    .suffix(" mm"),
            )
            .on_hover_text("How Far Over The Profile's Maximum Wall A Section May Read");
        });
        ui.horizontal(|ui| {
            ui.label("Grading");
            for (a, name) in [
                (GradeAxis::Off, "Off"),
                (GradeAxis::X, "X"),
                (GradeAxis::Y, "Y"),
                (GradeAxis::Z, "Z"),
            ] {
                ui.selectable_value(&mut v.grade, a, name);
            }
        });
        if v.grade != GradeAxis::Off {
            mm(
                ui,
                "End Wall",
                &mut v.end_wall,
                0.001,
                "The Wall At The Far End Along The Axis",
            );
            ui.horizontal(|ui| {
                ui.label("Max Grading");
                ui.add(
                    egui::DragValue::new(&mut v.max_grading_pct)
                        .range(0.0..=1000.0)
                        .speed(0.1)
                        .suffix(" % / mm"),
                )
                .on_hover_text(
                    "The Steepest Change In Wall Allowed, Of The Thinner Wall: The Part's Profile's Takes Its Place",
                );
            });
        }
        if self.settings.construct != before {
            self.brush_unsaved = true;
        }
        let busy = self.hollowing.is_some();
        if ui
            .add_enabled(!busy, Button::new(if busy { "Working…" } else { "Apply" }))
            .clicked()
        {
            self.start_lattice(ui.ctx().clone());
        }
    }

    /// Surface To Volume's values: the voxel size and Apply.
    fn volume_inputs(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.label("Surface To Volume");
        let Some(mesh) = self.canvas.active_mesh() else {
            ui.weak("No Active Object");
            return;
        };
        let diagonal = mesh.bounds().map_or(1.0, |(lo, hi)| {
            let d = |k: usize| f64::from(hi[k]) - f64::from(lo[k]);
            (d(0) * d(0) + d(1) * d(1) + d(2) * d(2)).sqrt()
        });
        let mut voxel = self.to_volume.flatten().unwrap_or(diagonal / 200.0);
        ui.horizontal(|ui| {
            ui.label("Voxel Size");
            ui.add(
                egui::DragValue::new(&mut voxel)
                    .range(0.001..=1000.0)
                    .speed(0.01)
                    .suffix(" mm"),
            )
            .on_hover_text("The Field's Spacing: Finer Keeps More Detail, Costs More");
        });
        self.to_volume = Some(Some(voxel));
        let cells = (diagonal / voxel).powi(2) * 6.0;
        ui.weak(format!(
            "About {} Thousand Triangles",
            (cells / 1000.0).round()
        ));
        let busy = self.volumizing.is_some();
        if ui
            .add_enabled(!busy, Button::new(if busy { "Working…" } else { "Apply" }))
            .clicked()
            && let Some(place) = self.canvas.scene().active
        {
            let raw = mesh.clone();
            let (send, receive) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let started = std::time::Instant::now();
                let made = werks_volume::convert::from_mesh(&raw, voxel).map(|grid| {
                    let extracted = werks_volume::extract::Surface::of(&grid);
                    let mut surface = extracted.mesh.compacted();
                    surface.name = raw.name.clone();
                    (grid.to_field(), surface, grid, extracted)
                });
                log::info!(
                    "volume: made at {voxel} mm in {} ms",
                    started.elapsed().as_millis()
                );
                let _ = send.send(made);
                ctx.request_repaint();
            });
            self.volumizing = Some((place, self.model_state(), receive));
        }
    }

    /// Boolean's values and Apply (0.0.37, M09; production notes §4.5):
    /// the active object with the checked cutters, exact.
    fn boolean_inputs(&mut self, ui: &mut Ui) {
        ui.separator();
        ui.label("Object Boolean");
        let before = self.settings.boolean;
        let v = &mut self.settings.boolean;
        ui.horizontal(|ui| {
            for (i, name) in ["Union", "Difference", "Intersect"].iter().enumerate() {
                ui.selectable_value(&mut v.operation, i as u8, *name);
            }
        });
        let scene = self.canvas.scene();
        let active = scene.active;
        let others: Vec<(usize, String)> = scene
            .objects
            .iter()
            .enumerate()
            .filter(|(i, o)| Some(*i) != active && o.visible)
            .map(|(i, o)| (i, o.mesh.name.clone()))
            .collect();
        self.boolean_cutters
            .retain(|i| others.iter().any(|(o, _)| o == i));
        ui.label("Cutters");
        if others.is_empty() {
            ui.weak("No Other Shown Object To Cut With");
        }
        for (i, name) in &others {
            let mut on = self.boolean_cutters.contains(i);
            if ui.checkbox(&mut on, name.as_str()).changed() {
                if on {
                    self.boolean_cutters.insert(*i);
                } else {
                    self.boolean_cutters.remove(i);
                }
            }
        }
        ui.checkbox(&mut self.settings.boolean.hide_cutters, "Hide Cutters")
            .on_hover_text("The Cutters Hidden After Apply, Kept In The Objects List");
        if self.settings.boolean != before {
            self.brush_unsaved = true;
        }
        let busy = self.booleaning.is_some() || self.boolean_ask.is_some();
        if ui
            .add_enabled(!busy, Button::new(if busy { "Working…" } else { "Apply" }))
            .clicked()
        {
            self.start_boolean(ui.ctx().clone());
        }
    }

    /// Starts the exact Boolean of the active object with the checked
    /// cutters, on a worker.
    fn start_boolean(&mut self, ctx: egui::Context) {
        let scene = self.canvas.scene();
        let Some(place) = scene.active else {
            self.message = Some(("No Active Object".into(), self.now));
            return;
        };
        if scene.objects[place].locked {
            self.message = Some(("The Active Object Is Locked".into(), self.now));
            return;
        }
        let cutters: Vec<usize> = self.boolean_cutters.iter().copied().collect();
        if cutters.is_empty() {
            self.message = Some(("Choose A Cutter".into(), self.now));
            return;
        }
        let a = scene.objects[place].mesh.clone();
        let bs: Vec<RawMesh> = cutters
            .iter()
            .map(|&i| scene.objects[i].mesh.clone())
            .collect();
        let operation = self.settings.boolean.operation();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let refs: Vec<&RawMesh> = bs.iter().collect();
            let done = werks_boolean::boolean::boolean(&a, &refs, operation).map(|b| {
                let shells = werks_mesh::statistics::statistics(&b.mesh).shells;
                (b, shells)
            });
            log::info!(
                "boolean: {} in {} ms",
                operation.name(),
                started.elapsed().as_millis()
            );
            let _ = send.send(BooleanDone::Exact(done));
            ctx.request_repaint();
        });
        self.booleaning = Some(Booleaning {
            place,
            cutters,
            revision: self.model_state(),
            receive,
            modifier: None,
            trim: None,
        });
    }

    /// Graft's Operation Inputs: the Blend Radius and the parts to graft in
    /// (volume half; 0.0.50).
    fn refresh_graft_parts(&mut self) {
        let revision = self.canvas.revision();
        if self.graft_revision != revision {
            self.graft_parts.clear();
            self.graft_revision = revision;
        }
        let scene = self.canvas.scene();
        self.graft_parts.retain(|&i| {
            Some(i) != scene.active && scene.objects.get(i).is_some_and(|o| o.visible)
        });
    }

    fn graft_inputs(&mut self, ui: &mut Ui) {
        self.refresh_graft_parts();
        ui.separator();
        ui.label("Graft");
        let before = self.settings.graft_blend;
        ui.horizontal(|ui| {
            ui.label("Blend Radius");
            ui.add(
                egui::DragValue::new(&mut self.settings.graft_blend)
                    .range(0.0..=1000.0)
                    .speed(0.02)
                    .suffix(" mm"),
            )
            .on_hover_text("The Fillet At The Join · Held To The Field's Band (Three Voxels)");
        });
        if self.settings.graft_blend != before {
            self.brush_unsaved = true;
        }
        let scene = self.canvas.scene();
        let active = scene.active;
        let others: Vec<(usize, String)> = scene
            .objects
            .iter()
            .enumerate()
            .filter(|(i, o)| Some(*i) != active && o.visible)
            .map(|(i, o)| (i, o.mesh.name.clone()))
            .collect();
        ui.label("Parts");
        if others.is_empty() {
            ui.weak("No Other Shown Object To Graft In");
        }
        for (i, name) in &others {
            let mut on = self.graft_parts.contains(i);
            if ui.checkbox(&mut on, name.as_str()).changed() {
                if on {
                    self.graft_parts.insert(*i);
                } else {
                    self.graft_parts.remove(i);
                }
            }
        }
        let busy = self.hollowing.is_some();
        if ui
            .add_enabled(!busy, Button::new(if busy { "Working…" } else { "Apply" }))
            .clicked()
        {
            self.start_graft(ui.ctx().clone());
        }
    }

    /// Starts Graft on the active volume object with the checked parts, on a
    /// worker; the result replaces the object's field as one undo step
    /// ([`Self::poll_hollowing`]).
    fn start_graft(&mut self, ctx: egui::Context) {
        self.refresh_graft_parts();
        let scene = self.canvas.scene();
        let Some(place) = scene.active else {
            self.message = Some(("No Active Object".into(), self.now));
            return;
        };
        if scene.objects[place].locked {
            self.message = Some(("The Active Object Is Locked".into(), self.now));
            return;
        }
        if scene.objects[place].volume.is_none() {
            // Graft's surface half waits on MeshForge's modify engine.
            self.message = Some((
                "Graft Needs A Volume Object · Its Surface Half Waits On MeshForge".into(),
                self.now,
            ));
            return;
        }
        let parts: Vec<RawMesh> = self
            .graft_parts
            .iter()
            .filter_map(|&i| scene.objects.get(i).map(|o| o.mesh.clone()))
            .collect();
        if parts.is_empty() {
            self.message = Some(("Check A Part To Graft".into(), self.now));
            return;
        }
        let blend = self.settings.graft_blend;
        let count = parts.len();
        self.start_volume_job(ctx, "graft", move |field| {
            let grid = werks_volume::grid::Grid::from_field(field);
            let refs: Vec<&RawMesh> = parts.iter().collect();
            let g = werks_volume::graft::graft_into(grid, &refs, blend)
                .ok_or_else(|| "The Part Is Empty".to_owned())?;
            let said = if count == 1 {
                "Grafted 1 Part".to_owned()
            } else {
                format!("Grafted {count} Parts")
            };
            Ok((g, said))
        });
    }

    /// Takes a Boolean's result: applied as one undo step of the whole
    /// scene, or the volume question when the exact result is not whole.
    fn poll_boolean(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.booleaning else {
            return;
        };
        let Some(result) = worker_result(&job.receive, ctx, job.revision, self.model_state())
        else {
            return;
        };
        let Some(job) = self.booleaning.take() else {
            return;
        };
        let done = match result {
            Ok(value) => value,
            Err(why) => {
                self.message = Some((why.into(), self.now));
                return;
            }
        };
        let v = self.settings.boolean;
        let name = job.trim.as_ref().map_or(v.operation().name(), |t| t.name);
        let done = match done {
            BooleanDone::Trim(Err(reason)) => {
                self.message = Some((reason, self.now));
                return;
            }
            BooleanDone::Trim(Ok((_, TrimOutcome::Joined(mesh)))) => {
                let shells = werks_mesh::statistics::statistics(&mesh).shells;
                let said = format!(
                    "Join: {} Faces · {shells} {}",
                    mesh.live_face_count(),
                    if shells == 1 { "Shell" } else { "Shells" }
                );
                self.boolean_result(job.place, &[], *mesh, None);
                self.message = Some((said, self.now));
                return;
            }
            BooleanDone::Trim(Ok((piece, TrimOutcome::Exact(exact)))) => {
                let mut job = job;
                if let Some(t) = &mut job.trim {
                    t.piece = piece;
                }
                return self.take_trim_exact(job, *exact);
            }
            other => other,
        };
        match done {
            BooleanDone::Exact(Err(reason)) => self.ask_volume(job, reason.into()),
            BooleanDone::Exact(Ok((done, _))) if done.resolved.groups_skipped > 0 => {
                let reason = format!(
                    "{} Groups Of Crossings Would Not Come Out Whole",
                    done.resolved.groups_skipped
                );
                self.ask_volume(job, reason);
            }
            BooleanDone::Exact(Ok((done, shells))) => {
                let faces = done.mesh.live_face_count();
                if faces == 0 {
                    self.message = Some(("Nothing Is Inside Both".into(), self.now));
                    return;
                }
                let mut said = format!(
                    "{name}: {faces} Faces · {shells} {}",
                    if shells == 1 { "Shell" } else { "Shells" }
                );
                if done.resolved.left > 0 {
                    said += &format!(" · {} Crossings Left From Rounding", done.resolved.left);
                }
                self.boolean_result(job.place, &job.cutters, done.mesh, None);
                self.message = Some((said, self.now));
            }
            BooleanDone::Trim(_) => {}
            BooleanDone::Volume(None) => {
                self.message = Some(("Nothing To Fill".into(), self.now));
            }
            BooleanDone::Volume(Some((field, mesh))) => {
                if mesh.live_face_count() == 0 {
                    self.message = Some(("Nothing Is Inside Both".into(), self.now));
                    return;
                }
                let name = job.modifier.map_or(name, |(_, op)| op.name());
                let said = format!(
                    "{name} Through The Volume: {} Faces",
                    mesh.live_face_count()
                );
                if let Some((k, _)) = job.modifier {
                    self.boolean_modifier_result(job.place, k, mesh, field);
                    self.message = Some((said, self.now));
                    return;
                }
                self.boolean_result(job.place, &job.cutters, mesh, Some(field));
                self.message = Some((said, self.now));
            }
        }
    }

    /// Puts `mesh` (with `field`, through the volume) in place of the
    /// object at `place`, its name, origin and profile kept, and hides the
    /// cutters if asked: one undo step of the whole scene.
    fn boolean_result(
        &mut self,
        place: usize,
        cutters: &[usize],
        mut mesh: RawMesh,
        field: Option<werks_mesh::field::Field>,
    ) {
        let hide = self.settings.boolean.hide_cutters;
        self.scene_step(|s| {
            let Some(o) = s.objects.get_mut(place) else {
                return false;
            };
            mesh.name = o.mesh.name.clone();
            o.mesh = mesh;
            o.volume = field.map(Box::new);
            if hide {
                for &c in cutters {
                    if let Some(c) = s.objects.get_mut(c) {
                        c.visible = false;
                    }
                }
            }
            true
        });
        self.boolean_cutters.clear();
    }

    /// Asks whether to make the Boolean through the volume, the voxel to
    /// start the operands' box diagonal over 200.
    /// A Boolean modifier applied through the volume: the object takes the
    /// result and its field, the modifier leaves the stack, the cutters
    /// stay as they are; one undo step of the whole scene (0.0.40).
    fn boolean_modifier_result(
        &mut self,
        place: usize,
        k: usize,
        mut mesh: RawMesh,
        field: werks_mesh::field::Field,
    ) {
        self.scene_step(|s| {
            let Some(o) = s.objects.get_mut(place) else {
                return false;
            };
            mesh.name = o.mesh.name.clone();
            o.mesh = mesh;
            o.volume = Some(Box::new(field));
            if k < o.modifiers.len() {
                o.modifiers.remove(k);
            }
            true
        });
        self.evaluator.poke();
        let len = self
            .canvas
            .scene()
            .objects
            .get(place)
            .map_or(0, |o| o.modifiers.len());
        self.stack_panel.fit(len);
    }

    /// Starts a Trim of the active object with `shape`, on a worker: its
    /// solid, then Join's added shell or Cut's and Extrude's exact
    /// Boolean (0.0.45).
    fn start_trim(&mut self, shape: crate::trim::TrimShape, ctx: egui::Context) {
        use crate::trim::TrimMode;
        if self.booleaning.is_some() || self.boolean_ask.is_some() {
            self.message = Some(("Still Working On The Last One".into(), self.now));
            return;
        }
        let scene = self.canvas.scene();
        let Some(place) = scene.active else {
            self.message = Some(("No Active Object To Trim".into(), self.now));
            return;
        };
        if scene.objects[place].locked {
            self.message = Some(("The Active Object Is Locked".into(), self.now));
            return;
        }
        let a = scene.objects[place].mesh.clone();
        let values = self.settings.trim;
        let mode = shape.mode(values.mode);
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let done = crate::trim::solid(&a, &shape, values).map(|piece| {
                let outcome = match mode {
                    TrimMode::Join => {
                        TrimOutcome::Joined(Box::new(crate::trim::joined(&a, &piece)))
                    }
                    TrimMode::Cut | TrimMode::Extrude => {
                        let op = if mode == TrimMode::Cut {
                            werks_boolean::boolean::Operation::Difference
                        } else {
                            werks_boolean::boolean::Operation::Union
                        };
                        // Worked near the solid only (the Boolean modifier's
                        // local rounds): the whole Boolean's result.
                        let prepared = werks_boolean::local::prepare(&a);
                        TrimOutcome::Exact(Box::new(
                            werks_boolean::local::boolean_local(&prepared, &[&piece], op).map(
                                |b| {
                                    let shells = werks_mesh::statistics::statistics(&b.mesh).shells;
                                    (b, shells)
                                },
                            ),
                        ))
                    }
                };
                (piece, outcome)
            });
            log::info!(
                "trim: {} {} in {} ms",
                shape.tool.name(),
                mode.name(),
                started.elapsed().as_millis()
            );
            let _ = send.send(BooleanDone::Trim(done));
            ctx.request_repaint();
        });
        self.booleaning = Some(Booleaning {
            place,
            cutters: Vec::new(),
            revision: self.model_state(),
            receive,
            modifier: None,
            trim: Some(TrimJob {
                piece: RawMesh::new("Trim"),
                combine: if mode == TrimMode::Extrude {
                    werks_volume::boolean::Combine::Union
                } else {
                    werks_volume::boolean::Combine::Difference
                },
                name: mode.name(),
            }),
        });
    }

    /// A Trim's exact Boolean: applied as one undo step, or the volume
    /// question when it is not whole.
    fn take_trim_exact(
        &mut self,
        job: Booleaning,
        exact: Result<(werks_boolean::boolean::Booleaned, usize), &'static str>,
    ) {
        let name = job.trim.as_ref().map_or("Trim", |t| t.name);
        match exact {
            Err(reason) => self.ask_volume(job, reason.into()),
            Ok((done, _)) if done.resolved.groups_skipped > 0 => {
                let reason = format!(
                    "{} Groups Of Crossings Would Not Come Out Whole",
                    done.resolved.groups_skipped
                );
                self.ask_volume(job, reason);
            }
            Ok((done, shells)) => {
                let faces = done.mesh.live_face_count();
                if faces == 0 {
                    self.message = Some(("Nothing Is Left".into(), self.now));
                    return;
                }
                let mut said = format!(
                    "{name}: {faces} Faces · {shells} {}",
                    if shells == 1 { "Shell" } else { "Shells" }
                );
                if done.resolved.left > 0 {
                    said += &format!(" · {} Crossings Left From Rounding", done.resolved.left);
                }
                self.boolean_result(job.place, &[], done.mesh, None);
                self.message = Some((said, self.now));
            }
        }
    }

    fn ask_volume(&mut self, job: Booleaning, reason: String) {
        let scene = self.canvas.scene();
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        // A Trim's solid reaches past the object: the object's box alone.
        for &i in std::iter::once(&job.place).chain(&job.cutters) {
            if let Some((l, h)) = scene.objects.get(i).and_then(|o| o.mesh.bounds()) {
                for k in 0..3 {
                    lo[k] = lo[k].min(f64::from(l[k]));
                    hi[k] = hi[k].max(f64::from(h[k]));
                }
            }
        }
        let diagonal = (0..3)
            .map(|k| (hi[k] - lo[k]).max(0.0).powi(2))
            .sum::<f64>()
            .sqrt();
        self.boolean_ask = Some(BooleanAsk {
            revision: job.revision,
            place: job.place,
            cutters: job.cutters,
            reason,
            voxel: (diagonal / 200.0).max(1e-3),
            modifier: job.modifier,
            trim: job.trim,
        });
    }

    /// The volume question over the canvas: Yes makes the Boolean through
    /// the volume at the voxel typed, on a worker; No changes nothing.
    fn boolean_question(&mut self, ctx: &egui::Context) {
        if self
            .boolean_ask
            .as_ref()
            .is_some_and(|ask| ask.revision != self.model_state())
        {
            self.boolean_ask = None;
            self.message = Some(("Scene Changed · Apply Again".into(), self.now));
            return;
        }
        let Some(ask) = &mut self.boolean_ask else {
            return;
        };
        let mut answer = None;
        crate::files::dialog(ctx, "Boolean", |ui| {
            ui.label(format!(
                "Not Exact: {}. Make It Through The Volume?",
                ask.reason
            ));
            ui.horizontal(|ui| {
                ui.label("Voxel Size");
                ui.add(
                    egui::DragValue::new(&mut ask.voxel)
                        .range(0.001..=1000.0)
                        .speed(0.01)
                        .suffix(" mm"),
                )
                .on_hover_text("Sharp Edges Soften To The Voxel");
            });
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() {
                    answer = Some(true);
                }
                if ui.button("No").clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(yes) = answer else {
            return;
        };
        let Some(ask) = self.boolean_ask.take() else {
            return;
        };
        if !yes {
            return;
        }
        let scene = self.canvas.scene();
        let (Some(a), true) = (
            scene.objects.get(ask.place).map(|o| o.mesh.clone()),
            ask.cutters.iter().all(|&i| i < scene.objects.len()),
        ) else {
            return;
        };
        let mut bs: Vec<RawMesh> = ask
            .cutters
            .iter()
            .map(|&i| scene.objects[i].mesh.clone())
            .collect();
        if let Some(t) = &ask.trim {
            bs = vec![t.piece.clone()];
        }
        let combine = match ask.modifier {
            Some((_, op)) => match op {
                werks_mesh::modifier::BooleanOperation::Union => {
                    werks_volume::boolean::Combine::Union
                }
                werks_mesh::modifier::BooleanOperation::Difference => {
                    werks_volume::boolean::Combine::Difference
                }
                werks_mesh::modifier::BooleanOperation::Intersect => {
                    werks_volume::boolean::Combine::Intersect
                }
            },
            None => self.settings.boolean.combine(),
        };
        let combine = ask.trim.as_ref().map_or(combine, |t| t.combine);
        let voxel = ask.voxel;
        let (send, receive) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let refs: Vec<&RawMesh> = bs.iter().collect();
            let made = werks_volume::boolean::boolean(&a, &refs, combine, voxel).map(|grid| {
                let surface = werks_volume::extract::Surface::of(&grid).mesh.compacted();
                (grid.to_field(), surface)
            });
            log::info!(
                "boolean through the volume at {voxel} mm in {} ms",
                started.elapsed().as_millis()
            );
            let _ = send.send(BooleanDone::Volume(made));
            ctx.request_repaint();
        });
        self.booleaning = Some(Booleaning {
            place: ask.place,
            cutters: ask.cutters,
            revision: self.model_state(),
            receive,
            modifier: ask.modifier,
            trim: ask.trim,
        });
    }

    /// Takes Surface To Volume's result: the object becomes a volume
    /// object, as one undo step.
    fn poll_volumizing(&mut self, ctx: &egui::Context) {
        let Some((place, source, rx)) = &self.volumizing else {
            return;
        };
        let Some(result) = worker_result(rx, ctx, *source, self.model_state()) else {
            return;
        };
        let place = *place;
        self.volumizing = None;
        let made = match result {
            Ok(value) => value,
            Err(why) => {
                self.message = Some((why.into(), self.now));
                return;
            }
        };
        let Some((field, surface, grid, extracted)) = made else {
            self.message = Some(("Nothing To Fill".into(), self.now));
            return;
        };
        let Some(old) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        let object = SceneObject {
            mesh: surface,
            visible: old.visible,
            locked: old.locked,
            volume: Some(Box::new(field)),
            profile: old.profile,
            origin: old.origin,
            modifiers: old.modifiers.clone(),
            // The volume tier has no subdivision levels or sculpt layers.
            detail: None,
            layers: None,
        };
        let before = self.replace_object(place, object);
        self.canvas.offer_volume(place, grid, extracted);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.to_volume = None;
        self.message = Some(("Made A Volume".into(), self.now));
    }

    /// Volume To Surface: the active object lets its field go and keeps
    /// its surface, as one undo step.
    fn make_surface(&mut self) {
        let Some(place) = self.canvas.scene().active else {
            return;
        };
        let Some(old) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        if old.volume.is_none() {
            self.message = Some(("Already A Surface".into(), self.now));
            return;
        }
        let object = SceneObject {
            volume: None,
            ..old
        };
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.message = Some(("Made A Surface".into(), self.now));
    }

    /// The active object's detail-level stack, if it has one (M08).
    fn detail_stack(&self) -> Option<&werks_mesh::detail::DetailStack> {
        self.canvas.scene().active().and_then(|o| o.detail.as_ref())
    }

    /// Catmull-Clark subdivides the active surface object one level and shows
    /// the new, finer level (M08). Past the detail budget it asks first (M12,
    /// §4.10); otherwise it runs at once.
    fn subdivide(&mut self) {
        let Some(place) = self.canvas.scene().active else {
            return;
        };
        let tris = {
            let Some(object) = self.canvas.scene().objects.get(place) else {
                return;
            };
            if object.volume.is_some() {
                self.message = Some(("Detail Levels Work On The Surface Tier".into(), self.now));
                return;
            }
            let shown = object.detail.as_ref().map_or(&object.mesh, |d| d.shown());
            werks_detail::subdivided_tris(shown)
        };
        let budget = self
            .performance
            .estimates(&self.settings.performance)
            .map_or(0, |e| e.detail);
        if budget > 0 && tris > budget {
            self.pending_subdivide = Some(PendingSubdivide {
                place,
                tris,
                budget,
            });
            return;
        }
        self.do_subdivide(place);
    }

    /// Carries out the subdivision on object `place`: one undo step.
    fn do_subdivide(&mut self, place: usize) {
        let Some(mut object) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        // With sculpt layers, base the detail stack on the layer-free shown mesh
        // so the layers are not baked into the cage; they are injected back on
        // recompose (M08 detail-tier layers).
        if object.layers.as_ref().is_some_and(|l| !l.is_empty()) {
            let base = Self::layer_free_shown(&object);
            let mut stack = object
                .detail
                .take()
                .unwrap_or_else(|| werks_mesh::detail::DetailStack::new(base.clone()));
            stack.capture_shown(&base, werks_detail::subdivide);
            stack.recompute_above(werks_detail::subdivide);
            let finer = werks_detail::subdivide(stack.shown());
            let level = stack.push(finer);
            object.detail = Some(stack);
            Self::recompose_detail(&mut object);
            let before = self.replace_object(place, object);
            self.undo.push(UndoStep::Replace(place, Box::new(before)));
            self.redo.clear();
            self.message = Some((format!("Subdivided To Detail Level {level}"), self.now));
            return;
        }
        let mut stack = object
            .detail
            .take()
            .unwrap_or_else(|| werks_mesh::detail::DetailStack::new(object.mesh.clone()));
        // Keep any edits made at the shown level before subdividing it.
        stack.capture_shown(&object.mesh, werks_detail::subdivide);
        let finer = werks_detail::subdivide(stack.shown());
        let level = stack.push(finer);
        object.mesh = stack.shown().clone();
        object.detail = Some(stack);
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.message = Some((format!("Subdivided To Detail Level {level}"), self.now));
    }

    /// Shows the next finer level (`up`) or next coarser level of the active
    /// object's detail stack: one undo step. Edits made at the current level
    /// are kept before the move.
    fn step_detail(&mut self, up: bool) {
        let Some(place) = self.canvas.scene().active else {
            return;
        };
        let Some(mut object) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        if object.detail.is_none() {
            self.message = Some(("No Detail Levels Yet · Subdivide First".into(), self.now));
            return;
        }
        // With sculpt layers, settle the shown level layer-free, move, then
        // recompose with the layers at the new level (M08 detail-tier layers).
        if object.layers.as_ref().is_some_and(|l| !l.is_empty()) {
            Self::settle_detail(&mut object);
            let moved = {
                let stack = object.detail.as_mut().unwrap();
                if up {
                    stack.step_up()
                } else {
                    stack.step_down()
                }
            };
            if !moved {
                let edge = if up { "Top" } else { "Base" };
                self.message = Some((format!("Already At The {edge} Level"), self.now));
                return;
            }
            let level = object.detail.as_ref().unwrap().current();
            Self::recompose_detail(&mut object);
            let before = self.replace_object(place, object);
            self.undo.push(UndoStep::Replace(place, Box::new(before)));
            self.redo.clear();
            self.message = Some((format!("Detail Level {level}"), self.now));
            return;
        }
        let mut stack = object.detail.take().unwrap();
        // Record edits at the current level, then carry them up through the
        // finer levels before showing one (production notes §4.1).
        stack.capture_shown(&object.mesh, werks_detail::subdivide);
        stack.recompute_above(werks_detail::subdivide);
        let moved = if up {
            stack.step_up()
        } else {
            stack.step_down()
        };
        if !moved {
            // Nothing to move to: leave the scene untouched.
            let edge = if up { "Top" } else { "Base" };
            self.message = Some((format!("Already At The {edge} Level"), self.now));
            return;
        }
        let level = stack.current();
        object.mesh = stack.shown().clone();
        object.detail = Some(stack);
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.message = Some((format!("Detail Level {level}"), self.now));
    }

    /// Re-anchors the active object's detail levels onto the current base,
    /// keeping the shown geometry put (production notes §4.1, Reproject): one
    /// undo step. With the base unchanged this records no visible change; it
    /// carries existing detail onto a base that has been reshaped.
    fn reproject(&mut self) {
        let Some(place) = self.canvas.scene().active else {
            return;
        };
        let Some(mut object) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        if object.detail.is_none() {
            self.message = Some(("No Detail Levels Yet · Subdivide First".into(), self.now));
            return;
        }
        // With sculpt layers, settle layer-free, reproject, then recompose with
        // the layers (M08 detail-tier layers).
        if object.layers.as_ref().is_some_and(|l| !l.is_empty()) {
            Self::settle_detail(&mut object);
            object
                .detail
                .as_mut()
                .unwrap()
                .reproject(werks_detail::subdivide);
            Self::recompose_detail(&mut object);
            let before = self.replace_object(place, object);
            self.undo.push(UndoStep::Replace(place, Box::new(before)));
            self.redo.clear();
            self.message = Some(("Reprojected Detail".into(), self.now));
            return;
        }
        let mut stack = object.detail.take().unwrap();
        stack.capture_shown(&object.mesh, werks_detail::subdivide);
        stack.recompute_above(werks_detail::subdivide);
        stack.reproject(werks_detail::subdivide);
        object.mesh = stack.shown().clone();
        object.detail = Some(stack);
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.message = Some(("Reprojected Detail".into(), self.now));
    }

    /// The active object's sculpt-layer stack, if it has one (M08 stage 3).
    fn layer_stack(&self) -> Option<&werks_mesh::layers::LayerStack> {
        self.canvas.scene().active().and_then(|o| o.layers.as_ref())
    }

    /// The detail level the active object shows, 0 without a detail stack.
    fn shown_level(&self) -> usize {
        self.canvas
            .scene()
            .active()
            .and_then(|o| o.detail.as_ref())
            .map_or(0, |d| d.current())
    }

    /// The shown mesh with the sculpt layers' contribution stripped off — the
    /// object's own (non-layer) geometry at the shown level (M08 detail-tier
    /// layers). With a detail stack this subtracts the layers' effect through
    /// the subdivision chain; without one it subtracts the level-0 deltas.
    fn layer_free_shown(object: &werks_mesh::scene::SceneObject) -> werks_mesh::raw::RawMesh {
        let inject = object
            .layers
            .as_ref()
            .map_or_else(Vec::new, |s| s.injections());
        if inject.is_empty() {
            return object.mesh.clone();
        }
        let mut base = object.mesh.clone();
        match object.detail.as_ref() {
            Some(detail) if detail.top() > 0 => {
                let with = detail.reconstruct_with(&inject, werks_detail::subdivide);
                let without = detail.reconstruct_with(&[], werks_detail::subdivide);
                for p in 0..base.vertex_count() {
                    let m = object.mesh.positions()[p];
                    let w = with.positions()[p];
                    let o = without.positions()[p];
                    base.set_position(
                        p,
                        [
                            m[0] - (w[0] - o[0]),
                            m[1] - (w[1] - o[1]),
                            m[2] - (w[2] - o[2]),
                        ],
                    );
                }
            }
            // No detail yet: the layers sit at level 0, so strip their deltas
            // from the shown mesh directly.
            _ => {
                for (level, disp) in &inject {
                    if *level != 0 {
                        continue;
                    }
                    let n = base.vertex_count();
                    for (p, d) in disp.iter().enumerate().take(n) {
                        let m = base.positions()[p];
                        base.set_position(p, [m[0] - d[0], m[1] - d[1], m[2] - d[2]]);
                    }
                }
            }
        }
        base
    }

    /// Captures the shown detail level without the sculpt layers, so the detail
    /// stack keeps only detail displacement, then re-propagates (M08 detail-tier
    /// layers). Used before stepping or recomposing an object that carries both.
    /// A no-op without a finer detail level.
    fn settle_detail(object: &mut werks_mesh::scene::SceneObject) {
        if object.detail.as_ref().is_none_or(|d| d.top() == 0) {
            return;
        }
        let base = Self::layer_free_shown(object);
        if let Some(detail) = object.detail.as_mut() {
            detail.capture_shown(&base, werks_detail::subdivide);
            detail.recompute_above(werks_detail::subdivide);
        }
    }

    /// Rebuilds the shown composed mesh from the detail base and the sculpt
    /// layers ([`werks_mesh::detail::DetailStack::reconstruct_with`]); a no-op
    /// without a detail stack.
    fn recompose_detail(object: &mut werks_mesh::scene::SceneObject) {
        let werks_mesh::scene::SceneObject {
            layers,
            detail,
            mesh,
            ..
        } = object;
        let Some(detail) = detail.as_ref() else {
            return;
        };
        let inject = layers.as_ref().map_or_else(Vec::new, |s| s.injections());
        *mesh = detail.reconstruct_with(&inject, werks_detail::subdivide);
    }

    /// Adds a sculpt layer to the active surface object, making the stack on
    /// the first, and records into it: one undo step (M08 stage 3). The new
    /// layer is empty, so the shown mesh does not change.
    fn new_layer(&mut self) {
        let Some(place) = self.canvas.scene().active else {
            return;
        };
        let Some(mut object) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        if object.volume.is_some() {
            self.message = Some(("Sculpt Layers Work On The Surface Tier".into(), self.now));
            return;
        }
        if object.locked {
            self.message = Some(("The Object Is Locked".into(), self.now));
            return;
        }
        // The layer is anchored at the shown detail level (0 without detail).
        let level = object.detail.as_ref().map_or(0, |d| d.current());
        let n;
        {
            let werks_mesh::scene::SceneObject { layers, mesh, .. } = &mut object;
            let stack = layers.get_or_insert_with(werks_mesh::layers::LayerStack::new);
            n = stack.len() + 1;
            stack.add_layer(format!("Layer {n}"), mesh, level);
        }
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.message = Some((format!("Sculpt Layer {n} · Recording"), self.now));
    }

    /// Turns recording on the active sculpt layer on or off (M08 stage 3).
    fn toggle_layer_record(&mut self) {
        // Recording can only go into a layer anchored at the shown level, so
        // its deltas match that level's point count (M08 detail-tier layers).
        if let Some(stack) = self.layer_stack() {
            let anchor = stack.layers().get(stack.active()).map(|l| l.level());
            if stack.recording().is_none()
                && let Some(anchor) = anchor
                && anchor != self.shown_level()
            {
                let text = format!("Step To Detail Level {anchor} To Record Into This Layer");
                self.message = Some((text, self.now));
                return;
            }
        }
        if !self.layer_step(false, |s, m| s.toggle_record(m)) {
            return;
        }
        let on = self.layer_stack().and_then(|s| s.recording()).is_some();
        let text = if on {
            "Recording Into The Layer"
        } else {
            "Recording Off"
        };
        self.message = Some((text.into(), self.now));
    }

    /// Mutes or unmutes the active sculpt layer, moving the shown mesh to
    /// match: one undo step (M08 stage 3).
    fn toggle_layer_mute(&mut self) {
        let Some(stack) = self.layer_stack() else {
            return;
        };
        let active = stack.active();
        let muted = stack.layers().get(active).is_some_and(|l| l.muted);
        if self.layer_step(true, |s, m| s.set_muted(active, !muted, m)) {
            let text = if muted {
                "Layer Unmuted"
            } else {
                "Layer Muted"
            };
            self.message = Some((text.into(), self.now));
        }
    }

    /// Changes the active object's sculpt layers through `f`, which is handed
    /// the stack and the object's mesh. When `changes_mesh`, the mesh moved so
    /// the sculpt session is reset; one undo step. Returns whether it ran.
    fn layer_step(
        &mut self,
        changes_mesh: bool,
        f: impl FnOnce(&mut werks_mesh::layers::LayerStack, &mut werks_mesh::raw::RawMesh),
    ) -> bool {
        let Some(place) = self.canvas.scene().active else {
            return false;
        };
        let Some(mut object) = self.canvas.scene().objects.get(place).cloned() else {
            return false;
        };
        if object.locked {
            self.message = Some(("The Object Is Locked".into(), self.now));
            return false;
        }
        // On a detail object the shown mesh is composed from the detail base
        // and the layers, so `f`'s in-place move cannot stand: keep the mesh as
        // it was (its own edits intact, the stack mutation kept), then recompose
        // from the detail stack with the new layers (M08 detail-tier layers).
        let detail_mesh = object
            .detail
            .as_ref()
            .is_some_and(|d| d.top() > 0)
            .then(|| object.mesh.clone());
        {
            let werks_mesh::scene::SceneObject { layers, mesh, .. } = &mut object;
            let Some(stack) = layers.as_mut() else {
                return false;
            };
            f(stack, mesh);
        }
        if let Some(mesh) = detail_mesh {
            object.mesh = mesh;
            Self::settle_detail(&mut object);
            Self::recompose_detail(&mut object);
        }
        if changes_mesh {
            self.canvas.end_sculpt();
            self.forget_strokes();
        }
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        true
    }

    /// Over the detail budget, a subdivision asks before it runs (M12, M08).
    fn subdivide_budget_question(&mut self, ctx: &egui::Context) {
        let Some((tris, budget)) = self.pending_subdivide.as_ref().map(|p| (p.tris, p.budget))
        else {
            return;
        };
        let mut answer = None;
        crate::files::dialog(ctx, "Large Operation", |ui| {
            ui.label(format!(
                "Subdividing Makes About {tris} Triangles, Past The Detail Budget Of {budget}. Continue?"
            ));
            ui.horizontal(|ui| {
                if ui.button("Continue").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                let place = self
                    .pending_subdivide
                    .take()
                    .expect("pending subdivide present")
                    .place;
                self.do_subdivide(place);
            }
            Some(false) => self.pending_subdivide = None,
            None => {}
        }
    }

    /// A Sculpt brush chosen on a volume object: asks to make it a surface.
    fn volume_question(&mut self, ctx: &egui::Context) {
        let volume = self
            .canvas
            .scene()
            .active()
            .is_some_and(|o| o.volume.is_some());
        if self.canvas.brush().is_none_or(|b| b.is_volume()) || !volume {
            return;
        }
        let mut answer = None;
        crate::files::dialog(ctx, "Volume Object", |ui| {
            ui.label("Sculpting The Surface Leaves The Volume Behind. Make It A Surface?");
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() {
                    answer = Some(true);
                }
                if ui.button("No").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => self.make_surface(),
            Some(false) => self.canvas.set_brush(None),
            None => {}
        }
    }

    /// Dynamic topology on for an object not all triangles: asks to make
    /// it triangles (one undo step), or turns dynamic topology off.
    fn triangles_question(&mut self, ctx: &egui::Context) {
        if !self.canvas.needs_triangles() {
            return;
        }
        let mut answer = None;
        crate::files::dialog(ctx, "Dynamic Topology", |ui| {
            ui.label(
                "Dynamic Topology Works On Triangles. Make This Object Triangles? Its Quads And Larger Faces Are Split; Undo Puts Them Back.",
            );
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() {
                    answer = Some(true);
                }
                if ui.button("No").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                let Some(place) = self.canvas.scene().active else {
                    return;
                };
                let object = &self.canvas.scene().objects[place];
                let mut tri = object.clone();
                tri.mesh = werks_surface::convert::triangulated(&object.mesh);
                let before = self.replace_object(place, tri);
                self.undo.push(UndoStep::Replace(place, Box::new(before)));
                self.redo.clear();
                self.message = Some(("Made Triangles For Dynamic Topology".into(), self.now));
            }
            Some(false) => {
                self.settings.dyntopo.on = false;
                self.settings.save(&self.paths.config);
            }
            None => {}
        }
    }

    /// Applies `flips` to the active object's selection as one undo step.
    fn select_edit(&mut self, flips: werks_mesh::selection::Flips) {
        self.apply_edit(flips.into_edit());
    }

    /// Applies `edit` (selection, vertex groups or a Tweak move) to the
    /// active object as one undo step. A change of groups or a move ends
    /// the sculpting session and marks the file unsaved.
    fn apply_edit(&mut self, edit: werks_mesh::history::Edit) {
        if edit.is_empty() {
            return;
        }
        self.evaluator.poke();
        let Some(place) = self.canvas.scene().active else {
            return;
        };
        let moves = !edit.moved.is_empty();
        if edit.changes_groups() || moves {
            self.canvas.end_sculpt();
            self.forget_strokes();
            self.files.changed();
        }
        let mut h = werks_mesh::history::History::default();
        self.canvas.edit_marks(place, |m| {
            h.apply(m, edit);
            true
        });
        if moves {
            self.canvas.geometry_changed();
        }
        self.undo.push(UndoStep::Edit(place, Box::new(h)));
        self.redo.clear();
    }

    // ----- modifiers (0.0.39, M10) -------------------------------------------

    /// Whether the Modifiers tab's panel is open.
    fn modifiers_open(&self) -> bool {
        self.settings.panel_open && self.tab() == crate::modifiers::modifiers_tab()
    }

    /// Whether Operation Inputs show a modifier's values: the Modifiers
    /// tab open with one picked.
    fn modifier_inputs_shown(&self) -> bool {
        self.modifiers_open()
            && self.stack_panel.picked.is_some_and(|k| {
                self.canvas
                    .scene()
                    .active()
                    .is_some_and(|o| k < o.modifiers.len())
            })
    }

    /// Puts `stack` as object `place`'s; returns the stack that was.
    /// Marks the file unsaved.
    fn swap_stack(
        &mut self,
        place: usize,
        stack: Vec<werks_mesh::modifier::Modifier>,
    ) -> Option<Vec<werks_mesh::modifier::Modifier>> {
        let mut old = None;
        self.canvas.edit_stack(place, |s| {
            old = Some(std::mem::replace(s, stack));
            true
        });
        if old.is_some() {
            self.files.changed();
            self.evaluator.poke();
        }
        old
    }

    /// Changes object `place`'s stack with `edit` as one undo step; `edit`
    /// returns whether it changed anything.
    fn stack_step(
        &mut self,
        place: usize,
        edit: impl FnOnce(&mut Vec<werks_mesh::modifier::Modifier>) -> bool,
    ) -> bool {
        self.end_stack_change_now();
        let Some(before) = self
            .canvas
            .scene()
            .objects
            .get(place)
            .map(|o| o.modifiers.clone())
        else {
            return false;
        };
        let mut after = before.clone();
        if !edit(&mut after) || after == before {
            return false;
        }
        self.swap_stack(place, after);
        self.undo.push(UndoStep::Stack(place, before));
        self.redo.clear();
        true
    }

    /// Adds a modifier of `kind` to the active object's stack, with the
    /// values last used for it, working about the object's origin; picks it.
    fn add_modifier(&mut self, kind: werks_mesh::modifier::Kind) {
        let Some(place) = self.canvas.scene().active else {
            self.message = Some(("No Active Object".into(), self.now));
            return;
        };
        let Some(o) = self.canvas.scene().active() else {
            return;
        };
        if o.locked {
            self.message = Some(("The Object Is Locked".into(), self.now));
            return;
        }
        let origin = o.origin;
        let name = werks_mesh::modifier::free_name(&o.modifiers, kind.name());
        let mut values = self.settings.modifier_values(kind);
        values.centre_at(origin);
        // Curve and Lattice start fitted to the object (0.0.42).
        if let Some((lo, hi)) = o.mesh.bounds() {
            values.fit_to(lo.map(f64::from), hi.map(f64::from));
        }
        let mut m = werks_mesh::modifier::Modifier::with_values(kind, values);
        m.name = name;
        let mut at = 0;
        self.stack_step(place, |s| {
            s.push(m);
            at = s.len() - 1;
            true
        });
        self.stack_panel.picked = Some(at);
        if !self.modifiers_open() {
            let now = self.now;
            self.open_tab_panel(crate::modifiers::modifiers_tab(), now);
        }
    }

    /// The Modifiers tab's stack window, for the active object.
    fn stack_window(&mut self, ui: &mut Ui) {
        let Some(place) = self.canvas.scene().active else {
            ui.weak("No Active Object");
            return;
        };
        let Some(o) = self.canvas.scene().active() else {
            return;
        };
        let stack = o.modifiers.clone();
        let locked = o.locked;
        if self.evaluator.busy(place) && !stack.is_empty() {
            ui.weak("Working Out The Stack…");
        }
        let Some(change) = self.stack_panel.show(ui, &stack) else {
            return;
        };
        if locked {
            self.message = Some(("The Object Is Locked".into(), self.now));
            return;
        }
        use crate::modifiers::{StackChange, Toggle};
        match change {
            StackChange::Rename(k, name) => {
                let name = werks_mesh::modifier::free_name(&stack, &name);
                self.stack_step(place, |s| {
                    s[k].name = name;
                    true
                });
            }
            StackChange::Toggle(k, which) => {
                self.stack_step(place, |s| {
                    let m = &mut s[k];
                    match which {
                        Toggle::Canvas => m.canvas = !m.canvas,
                        Toggle::Export => m.export = !m.export,
                        Toggle::Cage => m.cage = !m.cage,
                    }
                    true
                });
            }
            StackChange::Move(from, to) => {
                self.stack_step(place, |s| {
                    if from >= s.len() || to >= s.len() {
                        return false;
                    }
                    let m = s.remove(from);
                    s.insert(to, m);
                    true
                });
            }
            StackChange::Remove(k) => {
                self.stack_step(place, |s| {
                    if k >= s.len() {
                        return false;
                    }
                    s.remove(k);
                    true
                });
                self.stack_panel.fit(stack.len().saturating_sub(1));
            }
            StackChange::Apply(k) => self.apply_modifier(place, Some(k), true),
            StackChange::ApplyAll => self.apply_modifier(place, None, true),
            StackChange::CopyTo => {
                self.stack_panel.copy_open = true;
                self.stack_panel.copy_to.clear();
            }
        }
    }

    /// The picked modifier's values in Operation Inputs: a change is shown
    /// at once, and becomes one undo step when the drag or typing ends.
    fn modifier_inputs(&mut self, ui: &mut Ui) {
        let (Some(place), Some(k)) = (self.canvas.scene().active, self.stack_panel.picked) else {
            return;
        };
        let Some(o) = self.canvas.scene().active() else {
            return;
        };
        let Some(mut m) = o.modifiers.get(k).cloned() else {
            return;
        };
        let groups: Vec<String> = o
            .mesh
            .vertex_groups()
            .iter()
            .map(|g| g.name.clone())
            .collect();
        let others: Vec<String> = self
            .canvas
            .scene()
            .objects
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != place)
            .map(|(_, c)| c.mesh.name.clone())
            .collect();
        let bounds = o
            .mesh
            .bounds()
            .map(|(lo, hi)| (lo.map(f64::from), hi.map(f64::from)));
        let context = crate::modifiers::InputsContext {
            cursor: self.canvas.cursor(),
            origin: o.origin,
            groups: &groups,
            others: &others,
            handle: self.canvas.picked_handle(),
            bounds,
        };
        let locked = o.locked;
        let out = crate::modifiers::inputs(ui, &mut m, &context);
        if locked && out != crate::modifiers::InputsOutcome::default() {
            self.message = Some(("The Object Is Locked".into(), self.now));
            return;
        }
        if out.changed {
            if self.stack_before.as_ref().is_none_or(|(p, _)| *p != place) {
                self.end_stack_change_now();
                self.stack_before =
                    Some((place, self.canvas.scene().objects[place].modifiers.clone()));
            }
            self.settings.set_modifier_values(&m.values);
            self.brush_unsaved = true;
            self.canvas.edit_stack(place, |s| {
                s[k] = m.clone();
                true
            });
            self.files.changed();
            self.evaluator.poke();
        }
        if out.bind {
            let scene = self.canvas.scene();
            let o = &scene.objects[place];
            let context = werks_modifier::stack::context(scene, place);
            let is_surface = matches!(
                o.modifiers.get(k).map(|m| &m.values),
                Some(werks_mesh::modifier::Values::SurfaceDeform(_))
            );
            if is_surface {
                // Surface Deform: the points as they reach it, tied to the
                // target (0.0.41).
                match werks_modifier::stack::bind_surface(&o.mesh, &o.modifiers, k, &context) {
                    Some(binding) => {
                        let n = binding.triangle.len();
                        self.stack_step(place, |s| {
                            if let werks_mesh::modifier::Values::SurfaceDeform(d) = &mut s[k].values
                            {
                                d.binding = binding;
                                true
                            } else {
                                false
                            }
                        });
                        self.message = Some((format!("Bound {n} Points"), self.now));
                    }
                    None => {
                        self.message =
                            Some((werks_modifier::surface_deform::NO_TARGET.into(), self.now));
                    }
                }
            } else {
                let points = werks_modifier::stack::bind(&o.mesh, &o.modifiers, k, &context);
                self.stack_step(place, |s| {
                    if let werks_mesh::modifier::Values::CorrectiveSmooth(c) = &mut s[k].values {
                        c.bound = points;
                        c.rest = werks_mesh::modifier::Rest::Bound;
                        true
                    } else {
                        false
                    }
                });
                self.message = Some(("Bound".into(), self.now));
            }
        }
        if out.choose_image && self.image_choosing.is_none() {
            let parent = self.files.dialog_parent().to_owned();
            let (send, receive) = std::sync::mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let request = crate::portal::Request {
                    title: "Displace Image".into(),
                    filters: vec![crate::portal::Filter::extensions("PNG Images", &["png"])],
                    ..crate::portal::Request::default()
                };
                let picked = crate::portal::open_file(&parent, &request)
                    .ok()
                    .flatten()
                    .map(|p| p.path);
                let _ = send.send(picked);
                ctx.request_repaint();
            });
            self.image_choosing = Some((place, k, receive));
        }
    }

    /// The picked modifier's handles to the canvas, and handles moved there
    /// back into the stack, shown at once, one undo step when the drag ends
    /// (0.0.42).
    fn modifier_handles(&mut self) {
        if let Some((place, k, h, at)) = self.canvas.take_handle_move() {
            let locked = self
                .canvas
                .scene()
                .objects
                .get(place)
                .is_none_or(|o| o.locked);
            if locked {
                self.message = Some(("The Object Is Locked".into(), self.now));
            } else {
                if self.stack_before.as_ref().is_none_or(|(p, _)| *p != place) {
                    self.end_stack_change_now();
                    self.stack_before =
                        Some((place, self.canvas.scene().objects[place].modifiers.clone()));
                }
                self.canvas.edit_stack(place, |s| {
                    s.get_mut(k).is_some_and(|m| m.values.set_handle(h, at))
                });
                self.files.changed();
                self.evaluator.poke();
            }
        }
        let shown = if self.modifiers_open() {
            self.canvas.scene().active.and_then(|place| {
                let k = self.stack_panel.picked?;
                let m = self.canvas.scene().objects.get(place)?.modifiers.get(k)?;
                Some((place, k, m.values.handles()?))
            })
        } else {
            None
        };
        self.canvas.set_handles(shown);
    }

    /// Ends a change of values once the pointer is up and nothing is being
    /// typed: one undo step of the stack as it was.
    fn end_stack_change(&mut self, ctx: &egui::Context) {
        if self.stack_before.is_none() {
            return;
        }
        let busy = ctx.input(|i| i.pointer.any_down()) || ctx.memory(|m| m.focused().is_some());
        if !busy {
            self.end_stack_change_now();
        }
    }

    /// Ends a change of values now.
    fn end_stack_change_now(&mut self) {
        if let Some((place, before)) = self.stack_before.take()
            && self
                .canvas
                .scene()
                .objects
                .get(place)
                .is_some_and(|o| o.modifiers != before)
        {
            self.undo.push(UndoStep::Stack(place, before));
            self.redo.clear();
        }
    }

    /// Displace's chosen image, when it arrives.
    fn poll_image_choice(&mut self) {
        let Some((place, k, rx)) = &self.image_choosing else {
            return;
        };
        let Ok(picked) = rx.try_recv() else {
            return;
        };
        let (place, k) = (*place, *k);
        self.image_choosing = None;
        let Some(path) = picked else {
            return;
        };
        let path = path.to_string_lossy().into_owned();
        self.stack_step(place, |s| match s.get_mut(k).map(|m| &mut m.values) {
            Some(werks_mesh::modifier::Values::Displace(d)) => {
                d.image = path;
                true
            }
            _ => false,
        });
    }

    /// Applies object `place`'s modifier `which` (`None`: the whole
    /// stack) into its mesh, as one undo step; a volume object is asked
    /// first (`ask`) whether to leave its volume behind.
    fn apply_modifier(&mut self, place: usize, which: Option<usize>, ask: bool) {
        self.end_stack_change_now();
        let Some(old) = self.canvas.scene().objects.get(place).cloned() else {
            return;
        };
        if old.volume.is_some() && ask {
            self.apply_ask = Some((place, which));
            return;
        }
        let context = werks_modifier::stack::context(self.canvas.scene(), place);
        let (ev, rest, said) = match which {
            Some(k) => {
                let Some(m) = old.modifiers.get(k) else {
                    return;
                };
                // A Boolean that is not exact asks to go through the volume.
                if let werks_mesh::modifier::Values::Boolean(b) = &m.values
                    && let Err(why) = werks_modifier::boolean::run(&old.mesh, b, &context)
                {
                    if why.contains("Choose A Cutter") {
                        self.message = Some((why, self.now));
                        return;
                    }
                    let scene = self.canvas.scene();
                    let cutters: Vec<usize> = b
                        .cutters
                        .iter()
                        .filter_map(|n| scene.objects.iter().position(|o| &o.mesh.name == n))
                        .collect();
                    let (_, receive) = std::sync::mpsc::channel();
                    let reason = why
                        .trim_start_matches("Boolean: ")
                        .trim_start_matches("Not Exact: ")
                        .to_owned();
                    self.ask_volume(
                        Booleaning {
                            place,
                            cutters,
                            revision: self.model_state(),
                            receive,
                            modifier: Some((k, b.operation)),
                            trim: None,
                        },
                        reason,
                    );
                    return;
                }
                let ev = werks_modifier::stack::apply_one(&old.mesh, m, &context);
                let mut rest = old.modifiers.clone();
                rest.remove(k);
                let said = if old.modifiers[..k].iter().any(|m| m.canvas) {
                    format!(
                        "Applied {}; Not First, The Modifiers Above It Not Applied",
                        m.name
                    )
                } else {
                    format!("Applied {}", m.name)
                };
                (ev, rest, said)
            }
            None => {
                let ev = werks_modifier::stack::evaluate(
                    &old.mesh,
                    &old.modifiers,
                    &context,
                    werks_modifier::stack::Purpose::Canvas,
                );
                let n = old.modifiers.iter().filter(|m| m.canvas).count();
                (ev, Vec::new(), format!("Applied {n} Modifiers"))
            }
        };
        let mut mesh = ev.mesh;
        mesh.name = old.mesh.name.clone();
        let object = SceneObject {
            mesh,
            volume: None,
            modifiers: rest,
            // A fresh mesh: any old subdivision levels or sculpt layers no
            // longer fit it.
            detail: None,
            layers: None,
            ..old
        };
        let before = self.replace_object(place, object);
        self.undo.push(UndoStep::Replace(place, Box::new(before)));
        self.redo.clear();
        self.evaluator.poke();
        let mut text = said;
        if !ev.notes.is_empty() {
            text += &format!(" · {}", ev.notes.join(" · "));
        }
        self.message = Some((text, self.now));
        if which.is_some() {
            self.stack_panel
                .fit(self.canvas.scene().objects[place].modifiers.len());
        } else {
            self.stack_panel.picked = None;
        }
    }

    /// Apply's question on a volume object.
    fn apply_question(&mut self, ctx: &egui::Context) {
        let Some((place, which)) = self.apply_ask else {
            return;
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::new("apply_volume_question")).show(ctx, |ui| {
            ui.label("Applying Leaves The Volume Behind. Make It A Surface?");
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() {
                    answer = Some(true);
                }
                if ui.button("No").clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                self.apply_ask = None;
                self.apply_modifier(place, which, false);
            }
            Some(false) => self.apply_ask = None,
            None => {}
        }
    }

    /// Copy To…: the other shown objects, checked to take a copy of the
    /// picked modifier; Copy is one undo step of the scene.
    fn copy_to_window(&mut self, ctx: &egui::Context) {
        if !self.stack_panel.copy_open {
            return;
        }
        let scene = self.canvas.scene();
        let (Some(place), Some(k)) = (scene.active, self.stack_panel.picked) else {
            self.stack_panel.copy_open = false;
            return;
        };
        let Some(m) = scene
            .objects
            .get(place)
            .and_then(|o| o.modifiers.get(k))
            .cloned()
        else {
            self.stack_panel.copy_open = false;
            return;
        };
        let others: Vec<(usize, String)> = scene
            .objects
            .iter()
            .enumerate()
            .filter(|(i, o)| *i != place && o.visible && !o.locked)
            .map(|(i, o)| (i, o.mesh.name.clone()))
            .collect();
        self.stack_panel
            .copy_to
            .retain(|i| others.iter().any(|(o, _)| o == i));
        let mut open = true;
        let mut copy = false;
        egui::Window::new(format!("Copy {} To", m.name))
            .id(egui::Id::new("copy_modifier_to"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                if others.is_empty() {
                    ui.weak("No Other Shown, Unlocked Object");
                }
                for (i, name) in &others {
                    let mut on = self.stack_panel.copy_to.contains(i);
                    if ui.checkbox(&mut on, name.as_str()).changed() {
                        if on {
                            self.stack_panel.copy_to.insert(*i);
                        } else {
                            self.stack_panel.copy_to.remove(i);
                        }
                    }
                }
                let any = !self.stack_panel.copy_to.is_empty();
                if ui.add_enabled(any, Button::new("Copy")).clicked() {
                    copy = true;
                }
            });
        if copy {
            let targets: Vec<usize> = self.stack_panel.copy_to.iter().copied().collect();
            let n = targets.len();
            self.end_stack_change_now();
            self.scene_step(|s| {
                for &t in &targets {
                    if let Some(o) = s.objects.get_mut(t) {
                        let mut c = m.clone();
                        c.name = werks_mesh::modifier::free_name(&o.modifiers, &m.name);
                        o.modifiers.push(c);
                    }
                }
                true
            });
            self.evaluator.poke();
            self.message = Some((format!("Copied {} To {n} Objects", m.name), self.now));
            open = false;
        }
        if !open {
            self.stack_panel.copy_open = false;
        }
    }

    /// Whether the Vertex Groups tab's panel is open.
    fn vertex_groups_open(&self) -> bool {
        self.settings.panel_open && self.tab() == vertex_groups_tab()
    }

    /// The Vertex Groups tab's panel, for the active object.
    fn vertex_groups_panel(&mut self, ui: &mut Ui) {
        let Some(mesh) = self.canvas.active_mesh() else {
            ui.weak("No Active Object");
            return;
        };
        let before = self.settings.group_weight;
        let out = self.vgroups.show(ui, mesh, &mut self.settings.group_weight);
        if self.settings.group_weight != before {
            self.brush_unsaved = true;
        }
        if let Some(text) = out.message {
            self.message = Some((text, self.now));
        }
        if let Some(edit) = out.edit {
            self.apply_edit(edit);
        }
        if let Some(flips) = out.flips {
            self.select_edit(flips);
        }
    }

    /// The Detail tab's Sculpt Layers list, for the active surface object
    /// (M08 stage 3): each layer's name, a Record toggle, a Mute toggle and a
    /// strength slider, with New Layer in the Levels groups below.
    fn sculpt_layers_panel(&mut self, ui: &mut Ui) {
        enum LayerUi {
            Active(usize),
            Record(Option<usize>),
            Mute(usize, bool),
            Strength(usize, f32),
        }
        struct Row {
            name: String,
            strength: f32,
            muted: bool,
        }
        let Some(o) = self.canvas.scene().active() else {
            return;
        };
        if o.volume.is_some() {
            // The volume tier has no sculpt layers; the Levels groups still show.
            return;
        }
        let (rows, active, recording): (Vec<Row>, usize, Option<usize>) = match &o.layers {
            Some(s) => (
                s.layers()
                    .iter()
                    .map(|l| Row {
                        name: l.name.clone(),
                        strength: l.strength,
                        muted: l.muted,
                    })
                    .collect(),
                s.active(),
                s.recording(),
            ),
            None => (Vec::new(), 0, None),
        };
        ui.strong("Sculpt Layers");
        if rows.is_empty() {
            ui.weak("No Layers · New Layer To Start");
            return;
        }
        let mut change: Option<LayerUi> = None;
        for (i, row) in rows.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui.selectable_label(i == active, &row.name).clicked() {
                    change = Some(LayerUi::Active(i));
                }
                let rec = recording == Some(i);
                if ui
                    .selectable_label(rec, "Rec")
                    .on_hover_text("Record Strokes Into This Layer")
                    .clicked()
                {
                    change = Some(LayerUi::Record(if rec { None } else { Some(i) }));
                }
                let mut muted = row.muted;
                if ui.checkbox(&mut muted, "Mute").changed() {
                    change = Some(LayerUi::Mute(i, muted));
                }
            });
            let mut strength = row.strength;
            let resp = ui.add(egui::Slider::new(&mut strength, 0.0..=1.0).text("Strength"));
            if resp.drag_stopped() || resp.lost_focus() || (resp.changed() && !resp.dragged()) {
                change = Some(LayerUi::Strength(i, strength));
            }
        }
        match change {
            Some(LayerUi::Active(i)) => {
                self.layer_step(false, |s, _| s.set_active(i));
            }
            Some(LayerUi::Record(r)) => {
                // Recording goes into a layer anchored at the shown level.
                let anchor = r.and_then(|i| {
                    self.layer_stack()
                        .and_then(|s| s.layers().get(i))
                        .map(|l| l.level())
                });
                if let Some(anchor) = anchor
                    && anchor != self.shown_level()
                {
                    let text = format!("Step To Detail Level {anchor} To Record Into This Layer");
                    self.message = Some((text, self.now));
                } else {
                    self.layer_step(false, |s, m| s.set_recording(r, m));
                }
            }
            Some(LayerUi::Mute(i, m)) => {
                self.layer_step(true, |s, mesh| s.set_muted(i, m, mesh));
            }
            Some(LayerUi::Strength(i, v)) => {
                self.layer_step(true, |s, mesh| s.set_strength(i, v, mesh));
            }
            None => {}
        }
    }

    /// A select tool's values: its mode (Box and Lasso five, Circle three,
    /// as Blender's), Select Circle's diameter, and how much is selected.
    fn select_inputs(&mut self, ui: &mut Ui, tool: crate::select::SelectTool) {
        use crate::select::{SelectTool, mode_label};
        use crate::settings::SelectMode;
        let v = &mut self.settings.select;
        let before = *v;
        ui.label(tool.name());
        let mode = match tool {
            SelectTool::Box => Some(&mut v.box_mode),
            SelectTool::Lasso => Some(&mut v.lasso_mode),
            SelectTool::Circle => Some(&mut v.circle_mode),
            SelectTool::Tweak => None,
        };
        if let Some(mode) = mode {
            ui.horizontal(|ui| {
                for &m in tool.modes() {
                    let (label, tip) = mode_label(m);
                    let on = mode.mode() == m;
                    if ui.selectable_label(on, label).on_hover_text(tip).clicked() {
                        *mode = SelectMode::from_mode(m);
                    }
                }
            });
        }
        if tool == SelectTool::Circle {
            ui.horizontal(|ui| {
                ui.label("Circle Diameter (px)");
                ui.add(egui::DragValue::new(&mut v.circle_diameter).range(2.0..=2000.0))
                    .on_hover_text("The Brush's Size On Screen");
            });
        }
        if *v != before {
            self.brush_unsaved = true;
        }
        if let Some(mesh) = self.canvas.active_mesh() {
            ui.weak(match self.canvas.select_kind() {
                werks_mesh::selection::Kind::Vertices => {
                    format!("{} Vertices Selected", mesh.selected_point_count())
                }
                werks_mesh::selection::Kind::Edges => {
                    format!("{} Edges Selected", mesh.selected_edges().len())
                }
                werks_mesh::selection::Kind::Faces => {
                    format!("{} Faces Selected", mesh.selected_count())
                }
            });
        }
    }

    /// Drops the strokes from the undo lists: their session is ending.
    fn forget_strokes(&mut self) {
        self.undo.retain(|s| !matches!(s, UndoStep::Stroke(_)));
        self.redo.retain(|s| !matches!(s, RedoStep::Stroke(_)));
    }

    /// Takes Combine `step` back, the objects in their places again.
    fn undo_combine(&mut self, step: Combined) {
        self.canvas.end_sculpt();
        self.forget_strokes();
        let places = step.places.clone();
        self.canvas.edit_scene(|s| {
            let mut objects = step.objects.into_iter();
            if let (Some(&first), Some(o)) = (step.places.first(), objects.next()) {
                s.objects[first] = o;
            }
            for (&at, o) in step.places[1..].iter().zip(objects) {
                s.objects.insert(at.min(s.objects.len()), o);
            }
            s.active = step.active;
            s.settle_active();
            true
        });
        self.redo.push(RedoStep::Combine(places));
        self.picked.clear();
        self.files.changed();
    }

    /// Does a Combine taken back again, at `places`.
    fn redo_combine(&mut self, places: Vec<usize>) {
        let redo = std::mem::take(&mut self.redo);
        self.picked = places;
        if self.combine() {
            self.files.changed();
        }
        self.redo = redo;
    }

    /// Export Canvas Image's window (SD-SW-008): size, background, overlays
    /// and JPG quality, then the save dialog.
    fn image_window(&mut self, ctx: &egui::Context) {
        if let Some(r) = &self.image_writing
            && let Ok(done) = r.try_recv()
        {
            self.image_writing = None;
            let text = done.unwrap_or_else(|why| format!("Export Canvas Image: {why}"));
            log::info!("{text}");
            self.message = Some((text, self.now));
        }
        if !self.image_open {
            return;
        }
        let mut open = true;
        let before = self.settings.image;
        let mut export = false;
        fn number(v: &mut u32) -> egui::DragValue<'_> {
            egui::DragValue::new(v).range(1..=65535).speed(0.0)
        }
        egui::Window::new("Export Canvas Image")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let v = &mut self.settings.image;
                egui::Grid::new("image_values")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Size");
                        ui.horizontal(|ui| {
                            for (i, name) in ["Canvas", "2×", "4×", "Custom"].iter().enumerate() {
                                ui.selectable_value(&mut v.size, i as u8, *name);
                            }
                        });
                        ui.end_row();
                        if v.size == 3 {
                            ui.label("Width × Height (px)");
                            ui.horizontal(|ui| {
                                ui.add(number(&mut v.width));
                                ui.label("×");
                                ui.add(number(&mut v.height));
                            });
                            ui.end_row();
                        }
                        ui.label("Background");
                        ui.horizontal(|ui| {
                            for (i, name) in
                                ["As On Canvas", "White", "Transparent"].iter().enumerate()
                            {
                                let r = ui.selectable_value(&mut v.background, i as u8, *name);
                                if i == 2 {
                                    r.on_hover_text("PNG Only");
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("Overlays");
                        ui.checkbox(&mut v.overlays, "")
                            .on_hover_text("The Selection, Hover And Sculpt Mask");
                        ui.end_row();
                        ui.label("JPG Quality");
                        ui.add(
                            egui::DragValue::new(&mut v.quality)
                                .range(1..=100)
                                .speed(0.0),
                        );
                        ui.end_row();
                    });
                let busy = self.image_writing.is_some();
                if ui
                    .add_enabled(!busy, Button::new("Export…"))
                    .on_hover_text("Choose PNG Or JPG In The Save Dialog")
                    .clicked()
                {
                    export = true;
                }
                if busy {
                    ui.weak("Writing…");
                }
            });
        if self.settings.image != before {
            self.settings.save(&self.paths.config);
        }
        if export {
            self.files.pick_image(ctx);
        }
        self.image_open = open;
    }

    /// Renders the canvas image and writes it to `path` on a worker,
    /// beside it first and renamed over it.
    fn export_image(&mut self, path: std::path::PathBuf, jpg: bool, ctx: &egui::Context) {
        use werks_render::export::{ImageFormat, encode};
        let v = self.settings.image;
        let (rgba, w, h) = match self
            .canvas
            .export_image(v.size(), v.background(jpg), v.overlays)
        {
            Ok(image) => image,
            Err(why) => {
                self.message = Some((format!("Export Canvas Image: {why}"), self.now));
                return;
            }
        };
        let format = if jpg {
            ImageFormat::Jpg(v.quality)
        } else {
            ImageFormat::Png
        };
        let (send, receive) = std::sync::mpsc::channel();
        let ctx2 = ctx.clone();
        std::thread::spawn(move || {
            let result = encode(&rgba, w, h, format).and_then(|bytes| {
                let tmp = path.with_extension("part");
                std::fs::write(&tmp, &bytes)
                    .and_then(|()| std::fs::rename(&tmp, &path))
                    .map_err(|e| e.to_string())
            });
            let _ = send.send(
                result
                    .map(|()| format!("Canvas Image Exported: {w} × {h} px · {}", path.display())),
            );
            ctx2.request_repaint();
        });
        self.image_writing = Some(receive);
    }

    /// Edit → Preferences…: the list of every action with its key.
    fn preferences_window(&mut self, ui: &mut Ui) {
        // Collected inside the window (which borrows `self.show_preferences`),
        // applied after it so the whole-`self` methods do not clash.
        let mut want_preset: Option<Preset> = None;
        let mut want_reset: Option<Action> = None;
        let mut want_pen: Option<(Action, Option<PenButton>)> = None;
        egui::Window::new("Preferences")
            .vscroll(true)
            .max_height((ui.ctx().content_rect().height() - 64.0).max(160.0))
            .open(&mut self.show_preferences)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                egui::Grid::new("preferences_general_grid")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("Autosave Every (min)");
                        let changed = ui
                            .add(
                                egui::DragValue::new(&mut self.settings.autosave_minutes)
                                    .range(0..=120)
                                    .speed(0.0),
                            )
                            .on_hover_text("0 Turns Autosave Off")
                            .changed();
                        if changed {
                            self.autosave_due = None;
                            self.settings.save(&self.paths.config);
                        }
                        ui.end_row();
                    });
                egui::CollapsingHeader::new("Graphics And Performance").show(ui, |ui| {
                    if self
                        .performance
                        .preferences(ui, &mut self.settings.performance)
                    {
                        self.settings.save(&self.paths.config);
                    }
                });
                egui::CollapsingHeader::new("Keys")
                    .id_salt("preferences_keys")
                    .default_open(true)
                    .show(ui, |ui| {
                        // Preset: editing any preset copies it into Custom.
                        let mut chosen = self.settings.keymap;
                        ui.horizontal(|ui| {
                            ui.label("Preset");
                            for p in Preset::ALL {
                                ui.selectable_value(&mut chosen, p, p.label());
                            }
                        });
                        if chosen != self.settings.keymap {
                            want_preset = Some(chosen);
                        }
                        ui.add_space(4.0);
                        ui.weak(
                            "Click a key to change it, then press the new key (Esc cancels). \
                             The pen's two barrel buttons can be bound to the view pie, panel, \
                             undo or redo.",
                        );
                        ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                            let mut capture: Option<Action> = None;
                            let mut reset: Option<Action> = None;
                            let mut pen_change: Option<(Action, Option<PenButton>)> = None;
                            egui::Grid::new("preferences_keys_grid")
                                .num_columns(5)
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.strong("Action");
                                    ui.strong("Key");
                                    ui.strong("Tap");
                                    ui.strong("Pen");
                                    ui.label("");
                                    ui.end_row();
                                    for action in [
                                        Action::ViewPie,
                                        Action::Panel,
                                        Action::Undo,
                                        Action::Redo,
                                        Action::BrushRadius,
                                        Action::BrushStrength,
                                        Action::PivotPie,
                                        Action::SnapPie,
                                    ] {
                                        ui.label(action.label());
                                        let waiting = self.keymap_capture == Some(action);
                                        let text = if waiting {
                                            "Press a key\u{2026}".to_owned()
                                        } else {
                                            self.keymap
                                                .label(action)
                                                .unwrap_or_else(|| "Unbound".to_owned())
                                        };
                                        if ui.add(Button::new(text).selected(waiting)).clicked() {
                                            capture = Some(action);
                                        }
                                        match self.keymap.taps.get(&action) {
                                            Some(t) => ui.weak(t.label()),
                                            None => ui.weak("\u{2014}"),
                                        };
                                        // The pen's barrel buttons bind only to
                                        // the shell actions the pen can reach.
                                        let pen_ok = matches!(
                                            action,
                                            Action::ViewPie
                                                | Action::Panel
                                                | Action::Undo
                                                | Action::Redo
                                        );
                                        if pen_ok {
                                            let current = self.keymap.pens.get(&action).copied();
                                            let mut choice = current;
                                            egui::ComboBox::from_id_salt(("pen", action))
                                                .selected_text(
                                                    choice.map_or("\u{2014}", PenButton::label),
                                                )
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(
                                                        &mut choice,
                                                        None,
                                                        "\u{2014}",
                                                    );
                                                    for pb in PenButton::ALL {
                                                        ui.selectable_value(
                                                            &mut choice,
                                                            Some(pb),
                                                            pb.label(),
                                                        );
                                                    }
                                                });
                                            if choice != current {
                                                pen_change = Some((action, choice));
                                            }
                                        } else {
                                            ui.weak("\u{2014}");
                                        }
                                        if ui.small_button("Reset").clicked() {
                                            reset = Some(action);
                                        }
                                        ui.end_row();
                                    }
                                });
                            if let Some(a) = capture {
                                self.keymap_capture = Some(a);
                            }
                            if let Some(a) = reset {
                                want_reset = Some(a);
                            }
                            if let Some(change) = pen_change {
                                want_pen = Some(change);
                            }
                            ui.add_space(6.0);
                            egui::CollapsingHeader::new("Fixed (not rebindable)")
                                .id_salt("preferences_keys_fixed")
                                .show(ui, |ui| {
                                    egui::Grid::new("preferences_keys_readonly")
                                        .num_columns(2)
                                        .striped(true)
                                        .show(ui, |ui| {
                                            for (name, key) in crate::keymap::FIXED {
                                                ui.label(*name);
                                                ui.label(*key);
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                    });
            });
        if let Some(preset) = want_preset {
            self.set_keymap_preset(preset);
        }
        if let Some(action) = want_reset {
            self.reset_binding(action);
        }
        if let Some((action, pen)) = want_pen {
            self.set_pen(action, pen);
        }
    }

    /// Autosave (SD-SW-006): once the scene has unsaved changes not yet
    /// copied, a copy is due one interval later; changes in between do not
    /// postpone it. With nothing unsaved there is no copy.
    fn autosave_tick(&mut self, ctx: &egui::Context) {
        if self.files.saved {
            self.autosave.clear();
            self.autosaved = None;
            self.autosave_due = None;
            return;
        }
        if self.autosave.pending() {
            match self.autosave.poll() {
                None => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    return;
                }
                Some(Ok(revision)) => self.autosaved = Some(revision),
                Some(Err(why)) => {
                    self.autosave_failed(ctx, why);
                    return;
                }
            }
        }
        if self.autosaved == Some(self.files.revision()) {
            self.autosave_due = None;
            return;
        }
        let now = std::time::Instant::now();
        if self.autosave_due.is_none() {
            let Some(every) = crate::autosave::interval(self.settings.autosave_minutes) else {
                return;
            };
            self.autosave_due = Some(now + every);
        }
        if let Some(due) = self.autosave_due {
            if now >= due {
                self.autosave_now(ctx);
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
    }

    fn autosave_failed(&mut self, ctx: &egui::Context, why: String) {
        log::warn!("autosave failed: {why}");
        let retry = std::time::Duration::from_secs(15);
        self.message = Some((
            format!("Autosave Failed: {why} · Retrying In 15 Seconds"),
            self.now,
        ));
        self.autosave_due = Some(std::time::Instant::now() + retry);
        ctx.request_repaint();
        ctx.request_repaint_after(retry);
    }

    fn autosave_now(&mut self, ctx: &egui::Context) {
        let current = self.files.current.as_ref();
        let meta = crate::autosave::Meta {
            source: current.map(|c| c.path.clone()),
            newer: current.is_some_and(|c| c.newer),
            version: env!("CARGO_PKG_VERSION").into(),
        };
        self.autosave_due = None;
        match self
            .autosave
            .write(self.canvas.scene().clone(), meta, self.files.revision())
        {
            Ok(()) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Err(why) => self.autosave_failed(ctx, why),
        }
    }

    /// The recovery question for a copy a crashed session left: Recover
    /// reads it as the original's unsaved work; Discard deletes it; Later
    /// keeps it for the next start.
    fn recovery_window(&mut self, ctx: &egui::Context) {
        if self.recovering.is_some() {
            return;
        }
        let Some(r) = self.recover.first().cloned() else {
            return;
        };
        let mut answer = None;
        egui::Window::new("Recover Work")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(format!(
                    "Recover {}, Autosaved {}?",
                    r.display_name(),
                    r.age()
                ));
                ui.label("SculptWerks Ended Without Saving It.");
                ui.horizontal(|ui| {
                    if ui.button("Recover").clicked() {
                        answer = Some(0);
                    }
                    if ui.button("Discard").clicked() {
                        answer = Some(1);
                    }
                    if ui.button("Later").clicked() {
                        answer = Some(2);
                    }
                });
            });
        match answer {
            Some(0) => {
                self.recover.remove(0);
                self.files
                    .recover(ctx, r.model.clone(), r.meta.source.clone(), r.meta.newer);
                self.recovering = Some(r);
            }
            Some(1) => {
                self.recover.remove(0);
                self.autosave.forget(&r);
            }
            Some(_) => {
                self.recover.remove(0);
            }
            None => {}
        }
    }

    /// A copy read for recovery: shown as unsaved work, copied again at
    /// once so it is never unprotected, the old copy then forgotten; or,
    /// unread, kept for the next start.
    fn recovered(&mut self, result: Result<Box<Scene>, String>, now: f64) {
        let Some(r) = self.recovering.take() else {
            return;
        };
        let text = match result {
            Ok(scene) => {
                // A second recovery does not discard the first document.
                if !self.autosave.is_idle() {
                    self.autosave = crate::autosave::Autosave::start(&self.paths.state);
                }
                self.show_scene(*scene);
                self.canvas.frame_shown();
                log::info!("recovered work from {}", r.model.display());
                let text = format!("Recovered {}: Unsaved", r.display_name());
                self.autosave.adopt(r);
                self.autosave_due = Some(std::time::Instant::now());
                text
            }
            Err(e) => format!("Couldn't Recover {}: {e} (Kept For Now)", r.display_name()),
        };
        log::info!("{text}");
        self.message = Some((text, now));
    }

    fn about_window(&mut self, ui: &mut Ui) {
        egui::Window::new(format!("About {APP_NAME}"))
            .open(&mut self.show_about)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ui.ctx(), |ui| {
                ui.heading(APP_NAME);
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label("A sculpting application.");
                ui.add_space(6.0);
                ui.label("Licence: GPL-3.0-or-later");
                ui.hyperlink(env!("CARGO_PKG_REPOSITORY"));
                self.performance.show(ui, &self.settings.performance);
            });
    }
}

/// An icon button for the top bar, lit when `on`, with `tip` as its hover
/// text.
fn icon_toggle(ui: &mut Ui, icon: &str, on: bool, tip: &str) -> egui::Response {
    let size = Vec2::splat(ui.spacing().interact_size.y + 4.0);
    let response = ui.add(Button::new("").min_size(size).selected(on));
    let color = if ui.is_enabled() {
        ui.visuals().widgets.inactive.fg_stroke.color
    } else {
        ui.visuals()
            .widgets
            .inactive
            .fg_stroke
            .color
            .gamma_multiply(0.4)
    };
    icons::paint(ui.painter(), response.rect, icon, color);
    response.on_hover_text(tip)
}

/// An icon button on the Operations Bar strip.
fn strip_button(ui: &mut Ui, icon: &str, tip: &str) -> egui::Response {
    let response = ui.add(Button::new("").min_size(Vec2::splat(STRIP_BUTTON_SIZE)));
    let color = ui.visuals().widgets.inactive.fg_stroke.color;
    icons::paint(ui.painter(), response.rect, icon, color);
    response.on_hover_text(tip)
}

/// An on / off icon button on the Operations Bar strip.
fn strip_toggle(ui: &mut Ui, icon: &str, on: bool) -> egui::Response {
    let response = ui.add(
        Button::new("")
            .min_size(Vec2::splat(STRIP_BUTTON_SIZE))
            .selected(on),
    );
    let color = ui.visuals().widgets.inactive.fg_stroke.color;
    icons::paint(ui.painter(), response.rect, icon, color);
    response.on_hover_text(icon)
}

/// A tool button that can be dragged (customising): drawn like the panel
/// button but not clickable. While dragged, its icon follows the cursor.
fn draggable_button(ui: &mut Ui, slot: &ToolSlot) -> egui::Response {
    let has_icon = icons::NAMES.contains(&slot.name);
    let label = if has_icon { "" } else { slot.short };
    let size = Vec2::splat(TOOL_BUTTON_SIZE);
    let resp = ui.add(Button::new(label).min_size(size).sense(egui::Sense::drag()));
    let color = ui.visuals().widgets.inactive.fg_stroke.color;
    if has_icon {
        icons::paint(ui.painter(), resp.rect, slot.name, color);
    }
    resp.dnd_set_drag_payload(DragTool(slot.name.to_owned()));
    if resp.dragged()
        && let Some(at) = ui.ctx().pointer_interact_pos()
    {
        let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("panel_drag_ghost"));
        let painter = ui.ctx().layer_painter(layer);
        let ghost = egui::Rect::from_center_size(at, size);
        painter.rect_filled(ghost, 4.0, ui.visuals().widgets.hovered.bg_fill);
        if has_icon {
            icons::paint(&painter, ghost, slot.name, color);
        } else {
            painter.text(
                ghost.center(),
                egui::Align2::CENTER_CENTER,
                slot.short,
                egui::FontId::proportional(12.0),
                color,
            );
        }
    }
    resp.on_hover_text(slot.name)
}

/// A tool group's heading in a panel.
fn group_title(ui: &mut Ui, title: &str) {
    ui.add(egui::Label::new(egui::RichText::new(title).strong()));
}

/// Points around a quarter circle at a tab's canvas-side corner: centre
/// `c`, radius `r`; `right` for a bar on the right (the tip faces left),
/// `top` for the upper corner. Runs from the tab's top or bottom edge round
/// to its tip.
fn tip_arc(c: egui::Pos2, r: f32, right: bool, top: bool) -> Vec<egui::Pos2> {
    let sx = if right { -1.0 } else { 1.0 };
    let sy = if top { -1.0 } else { 1.0 };
    let steps = 4;
    (0..=steps)
        .map(|i| {
            let a = std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32;
            egui::pos2(c.x + sx * r * a.sin(), c.y + sy * r * a.cos())
        })
        .collect()
}

/// The overlay's lines for an object's figures: Faces · Points · Shells,
/// then its size, with the volume when it is closed.
fn statistics_lines(s: &Statistics) -> [String; 2] {
    let mut size = format!(
        "X {:.1} · Y {:.1} · Z {:.1} mm",
        s.size[0], s.size[1], s.size[2]
    );
    if let Some(v) = s.volume {
        size += &format!(" · Volume {} mm³", thousands(v.abs().round() as usize));
    }
    [
        format!(
            "Faces {} · Points {} · Shells {}",
            thousands(s.faces),
            thousands(s.points),
            s.shells
        ),
        size,
    ]
}

/// `n` with commas between thousands.
fn thousands(n: usize) -> String {
    let t = n.to_string();
    let mut out = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// An object's eye: open and dark when shown, grey when hidden. Returns
/// whether it was clicked.
fn eye(ui: &mut Ui, shown: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 16.0), egui::Sense::click());
    let colour = if shown {
        egui::Color32::from_gray(35)
    } else {
        egui::Color32::from_gray(175)
    };
    let c = rect.center();
    let (w, h) = (8.0, 4.5);
    // The lids: two arcs meeting at the corners.
    let lid = |sign: f32| -> Vec<egui::Pos2> {
        (0..=12)
            .map(|i| {
                let t = -1.0 + 2.0 * i as f32 / 12.0;
                egui::pos2(c.x + t * w, c.y + sign * h * (1.0 - t * t))
            })
            .collect()
    };
    let stroke = egui::Stroke::new(1.6, colour);
    ui.painter().add(egui::Shape::line(lid(-1.0), stroke));
    ui.painter().add(egui::Shape::line(lid(1.0), stroke));
    ui.painter().circle_filled(c, 2.4, colour);
    response
        .on_hover_text(if shown {
            "Shown · Click To Hide"
        } else {
            "Hidden · Click To Show"
        })
        .clicked()
}

/// An object's padlock: closed and dark when locked, open and grey when
/// not. Returns whether it was clicked.
fn padlock(ui: &mut Ui, locked: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
    let colour = if locked {
        egui::Color32::from_gray(35)
    } else {
        egui::Color32::from_gray(175)
    };
    let c = rect.center();
    // The body, and the shackle: shut on it when locked, lifted when open.
    let body = egui::Rect::from_center_size(egui::pos2(c.x, c.y + 2.5), egui::vec2(9.0, 6.5));
    ui.painter().rect_filled(body, 1.0, colour);
    let lift = if locked { 0.0 } else { 2.5 };
    let shackle: Vec<egui::Pos2> = (0..=12)
        .map(|i| {
            let a = std::f32::consts::PI * i as f32 / 12.0;
            egui::pos2(c.x - 3.0 * a.cos(), body.top() - lift - 3.5 * a.sin())
        })
        .collect();
    let stroke = egui::Stroke::new(1.5, colour);
    ui.painter().add(egui::Shape::line(shackle, stroke));
    let foot = |x: f32| [egui::pos2(x, body.top() - lift), egui::pos2(x, body.top())];
    ui.painter().line_segment(foot(c.x + 3.0), stroke);
    if locked {
        ui.painter().line_segment(foot(c.x - 3.0), stroke);
    }
    response
        .on_hover_text(if locked {
            "Locked · Click To Unlock"
        } else {
            "Unlocked · Click To Lock"
        })
        .clicked()
}

/// The Vertex Groups tab's place on the Operations Bar (the last).
fn vertex_groups_tab() -> u8 {
    TABS.iter()
        .position(|t| t.name == commands::VERTEX_GROUPS)
        .unwrap_or(TABS.len() - 1) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statistics_read_as_the_overlay_shows_them() {
        let s = statistics(&werks_mesh::test_meshes::quad_box(20.0));
        assert_eq!(
            statistics_lines(&s),
            [
                "Faces 6 · Points 8 · Shells 1".to_owned(),
                "X 20.0 · Y 20.0 · Z 20.0 mm · Volume 8,000 mm³".to_owned()
            ]
        );
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }

    #[test]
    fn autosave_retries_then_tracks_only_the_submitted_revision() {
        use std::time::{Duration, Instant};
        let dir =
            std::env::temp_dir().join(format!("sculptwerks-shell-retry-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let state = dir.join("state");
        std::fs::write(&state, "unavailable").unwrap();
        let mut shell = Shell::new(
            AppPaths {
                config: dir.join("config"),
                data: dir.join("data"),
                state: state.clone(),
            },
            None,
        );
        let ctx = egui::Context::default();
        shell.import(werks_mesh::test_meshes::quad_box(20.0));
        shell.autosave_now(&ctx);
        assert!(shell.autosaved.is_none());
        assert!(
            shell
                .message
                .as_ref()
                .unwrap()
                .0
                .contains("Autosave Failed")
        );
        let due = shell.autosave_due.unwrap();
        assert!(due > Instant::now() && due <= Instant::now() + Duration::from_secs(15));
        std::fs::remove_file(state).unwrap();
        shell.autosave_due = Some(Instant::now());
        shell.autosave_tick(&ctx);
        let revision = shell.files.revision();
        shell.import(werks_mesh::test_meshes::quad_box(10.0));
        let end = Instant::now() + Duration::from_secs(10);
        while shell.autosave.pending() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(2));
            shell.autosave_tick(&ctx);
        }
        assert_eq!(shell.autosaved, Some(revision));
        assert_ne!(revision, shell.files.revision());
        shell.autosave_now(&ctx);
        shell.show_scene(Scene::default());
        assert!(!shell.autosave.pending());
        assert!(shell.autosaved.is_none());
        shell.autosave.finish();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn slow_stopped_and_retried_workers_are_distinct() {
        let ctx = egui::Context::default();
        let (send, rx) = std::sync::mpsc::channel::<usize>();
        let state = (2, 3);
        assert!(worker_result(&rx, &ctx, state, state).is_none());
        drop(send);
        assert!(
            worker_result(&rx, &ctx, state, state)
                .unwrap()
                .unwrap_err()
                .contains("Stopped")
        );
        for now in [(2, 4), (3, 3), state] {
            let (send, rx) = std::sync::mpsc::channel();
            send.send(42).unwrap();
            let result = worker_result(&rx, &ctx, state, now).unwrap();
            assert_eq!(result.ok(), (now == state).then_some(42));
        }
    }

    #[test]
    fn volume_results_require_the_original_scene_and_edit() {
        use werks_geom::DVec3;
        let dir = std::env::temp_dir().join(format!("sculptwerks-jobs-{}", std::process::id()));
        let mut shell = Shell::new(
            AppPaths {
                config: dir.join("config"),
                data: dir.join("data"),
                state: dir.join("state"),
            },
            None,
        );
        let ctx = egui::Context::default();
        shell.import(werks_mesh::test_meshes::quad_box(20.0));
        let state = shell.model_state();
        let (tx, rx) = std::sync::mpsc::channel();
        shell.volumizing = Some((0, state, rx));
        shell.poll_volumizing(&ctx);
        assert!(shell.volumizing.is_some());
        let mut next = Scene::default();
        next.add(werks_mesh::test_meshes::quad_box(10.0));
        shell.show_scene(next);
        shell.picked = vec![0];
        let grid = werks_volume::grid::Grid::new(1.0, -DVec3::ONE, DVec3::ONE);
        let make = || {
            (
                grid.to_field(),
                werks_mesh::test_meshes::quad_box(5.0),
                grid.clone(),
                werks_volume::extract::Surface::of(&grid),
            )
        };
        tx.send(Some(make())).unwrap();
        shell.poll_volumizing(&ctx);
        assert!(shell.volumizing.is_none());
        assert!(shell.canvas.scene().objects[0].volume.is_none());
        // Hollow, Lattice and Graft share this worker path.
        {
            let (tx, rx) = std::sync::mpsc::channel();
            shell.hollowing = Some((0, shell.model_state(), rx));
            shell.files.changed();
            let (f, m, g, s) = make();
            tx.send(Ok((f, m, g, s, "done".into()))).unwrap();
            shell.poll_hollowing(&ctx);
            assert!(shell.hollowing.is_none());
            assert!(shell.canvas.scene().objects[0].volume.is_none());
            assert_eq!(shell.picked, vec![0]);
            assert!(shell.undo.is_empty());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        shell.volumizing = Some((0, shell.model_state(), rx));
        drop(tx);
        shell.poll_volumizing(&ctx);
        assert!(shell.volumizing.is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        shell.volumizing = Some((0, shell.model_state(), rx));
        tx.send(Some(make())).unwrap();
        shell.poll_volumizing(&ctx);
        assert_eq!(shell.undo.len(), 1);
        assert!(shell.canvas.scene().objects[0].volume.is_some());
        let (tx, rx) = std::sync::mpsc::channel();
        shell.hollowing = Some((0, shell.model_state(), rx));
        shell.undo_step();
        let (f, m, g, s) = make();
        tx.send(Ok((f, m, g, s, "done".into()))).unwrap();
        shell.poll_hollowing(&ctx);
        assert!(shell.canvas.scene().objects[0].volume.is_none());
        assert_eq!(shell.redo.len(), 1);
        let (tx, rx) = std::sync::mpsc::channel();
        shell.hollowing = Some((0, shell.model_state(), rx));
        drop(tx);
        shell.poll_hollowing(&ctx);
        assert!(shell.hollowing.is_none());
        let (tx, receive) = std::sync::mpsc::channel();
        shell.booleaning = Some(Booleaning {
            place: 0,
            cutters: Vec::new(),
            revision: shell.model_state(),
            receive,
            modifier: None,
            trim: None,
        });
        drop(tx);
        shell.poll_boolean(&ctx);
        assert!(shell.booleaning.is_none());
        assert!(shell.message.as_ref().unwrap().0.contains("Stopped"));
        assert_eq!(shell.redo.len(), 1);
        shell.autosave.finish();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn checks_and_graft_parts_cannot_follow_reused_slots() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-reports-{}", std::process::id()));
        let mut shell = Shell::new(
            AppPaths {
                config: dir.join("config"),
                data: dir.join("data"),
                state: dir.join("state"),
            },
            None,
        );
        let ctx = egui::Context::default();
        let mut scene = Scene::default();
        scene.add(werks_mesh::test_meshes::quad_box(10.0));
        scene.add(werks_mesh::test_meshes::quad_box(20.0));
        scene.add_profile("Clay");
        scene.default_profile = Some(0);
        shell.show_scene(scene.clone());
        shell.refresh_graft_parts();
        shell.graft_parts.extend([0, 1, 2]);
        shell.refresh_graft_parts();
        assert_eq!(shell.graft_parts.iter().copied().collect::<Vec<_>>(), [0]);
        shell.show_scene(scene);
        assert!(shell.graft_parts.is_empty());
        shell.refresh_graft_parts();
        shell.graft_parts.insert(0);
        shell.checked = Some((1, shell.model_state(), Default::default()));
        shell.canvas.edit_scene(|s| {
            s.objects[1].mesh.set_position(0, [0.0; 3]);
            true
        });
        shell.poll_checking(&ctx);
        assert!(shell.checked.is_none());
        shell.refresh_graft_parts();
        assert!(shell.graft_parts.is_empty());
        let source = shell.model_state();
        shell.checked = Some((1, source, Default::default()));
        let (tx, rx) = std::sync::mpsc::channel();
        shell.checking = Some((1, source, rx));
        let mut profiles = shell.canvas.scene().profile_state();
        profiles.profiles[0].max_wall_mm = Some(4.0);
        shell.canvas.swap_profiles(profiles);
        shell.files.changed();
        tx.send(Some(Default::default())).unwrap();
        shell.poll_checking(&ctx);
        assert!(shell.checked.is_none() && shell.checking.is_none());
        shell.autosave.finish();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
