//! SculptWerks — the File menu | v0.0.67 | Wednesday 23 December 2026
//!
//! The native file is a `.glb` (production notes §4.11, `werks_io::native`):
//! the scene's objects in the `SCULPTWERKS_model` extension, with a viewer
//! layer any glTF viewer shows.
//!
//! * **New** clears the scene: no objects and no current file ("Untitled"),
//!   the view back to its start.
//! * **Open…** (with nothing in the scene) and **Import…** (once an object
//!   is there; Overwatch, Friday 13 November 2026: a second file adds, it
//!   does not open again) pick a file in the desktop's dialog, of any format
//!   SculptWerks reads: GLB, STL, OBJ, PLY, 3MF, glTF and Blender's `.blend`
//!   (`werks_io::open`). Every file but our own `.glb` comes in as a new
//!   object. STL, OBJ, PLY and `.blend` name no unit, so a unit is asked
//!   first: Blender (m), Print (mm) or Custom, the last choice kept. A
//!   `.blend` holding several mesh objects asks which. A `.glb` is sorted
//!   first by the owner check (`werks_io::owner`):
//!   - SculptWerks' own file opens, replacing the scene; through Import…
//!     its objects are added to the scene instead;
//!   - a SketchSmith file asks: "This is a SketchSmith file. Open it in
//!     SketchSmith, or import it here as meshes?" **Open In SketchSmith**
//!     hands the file to the desktop portal's Open With chooser
//!     (`portal::open_with`); **Import Here** adds its viewer layer to the
//!     scene as one object;
//!   - another program's `.glb` is "Made by Another Program": Import Here
//!     adds it to the scene, as SketchSmith imports one.
//!
//!   What an imported file held that SculptWerks does not keep (UVs,
//!   materials, colours, textures) is said in a note.
//! * **Open Recent** opens a file from the list as Open… does, replacing
//!   the scene (asking first if anything is unsaved).
//! * **Save** writes the scene over the current file; with none it is Save
//!   As…. A file saved by a newer SculptWerks asks first, as saving over it
//!   loses what this build does not know.
//! * **Save As…** writes the scene to a chosen `.glb`, which becomes the
//!   current file.
//! * **Export…** (M01) opens the save dialog with every format to choose
//!   from (STL, GLB, OBJ, PLY, 3MF, glTF, Blender), the last one exported
//!   first. The list entry left chosen decides the format, and the name's
//!   extension is put right to match (`ox.stl` with GLB chosen writes
//!   `ox.glb`); if the dialog does not say which entry was chosen, the
//!   extension typed decides, else the last format (MeshForge's Export).
//!   STL, OBJ, PLY and `.blend` ask the unit first, as importing does, the
//!   choice shared with it; glTF and GLB are metres and 3MF millimetres, as
//!   they say. **Active Object Only**, under it: on, the active object is
//!   written; off, every shown object, joined into one mesh named after the
//!   file (`Scene::joined`). A format that holds no vertex groups (STL,
//!   OBJ, PLY, 3MF) says on the status line that they were left out.
//!   Exporting leaves the current file and the unsaved state as they are.
//! * **Export Canvas Image…** (SD-SW-008) opens its window (`shell.rs`);
//!   its Export… asks where in the save dialog, PNG or JPG, the typed
//!   extension deciding, else the list entry.
//!
//! Every file is written whole beside its target and renamed over it
//! (`werks_io::write_atomic`). GLB stops at 4 GB: a save within a tenth of
//! it says so, and one past it fails with the reason.
//!
//! **Unsaved changes.** New, Open…, Open Recent and Quit (and closing the
//! window) each put the work away, so with unsaved changes they ask first:
//! Save Changes To <file>? — Save, Don't Save, or Cancel.
//!
//! The dialogs are the desktop portal's (`portal.rs`). Dialogs, reading and
//! writing run on worker threads that wake the window when done; their
//! results arrive through [`Files::poll`].

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use egui::{Button, Ui};
use werks_io::native::{self, NativeOpened};
use werks_io::owner::{self, Owner};
use werks_io::{FileError, Format, MorphTarget, Opened};
use werks_mesh::detail::DetailStack;
use werks_mesh::layers::{LayerStack, SculptLayer};
use werks_mesh::raw::RawMesh;
use werks_mesh::scene::{Scene, SceneObject};

use crate::portal::{self, Failure, Filter, Picked};
use crate::settings::{FileUnits, Units};

/// The file the scene came from or was last saved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Current {
    /// Its path.
    pub path: PathBuf,
    /// It was saved by a newer SculptWerks: saving over it asks first.
    pub newer: bool,
}

/// What a finished worker hands back.
enum Done {
    /// A file was picked (or not) for `Purpose`, or the dialog failed.
    Picked(Purpose, Result<Option<Picked>, String>),
    /// A file was sorted by the owner check; `true` when it is imported.
    Sorted(PathBuf, bool, Result<Owner, String>),
    /// A native file was read; `true` when it is imported.
    Read(PathBuf, bool, Result<Box<NativeOpened>, String>),
    /// A `.blend` holds several mesh objects: which to import (its path,
    /// unit and the objects' names).
    Choose(PathBuf, f64, Vec<String>),
    /// Another program's file was read for importing, with the suite's
    /// shared extension when a glTF or GLB carries one (0.0.27): its
    /// profiles and the one its parts share.
    Imported(PathBuf, Result<Box<Opened>, String>, Option<Carried>),
    /// A file was written: its size, or why not.
    Written(PathBuf, DocumentState, Result<u64, String>),
    /// An autosaved copy was read for recovery (0.0.31): the file it
    /// belongs to, that file's newer flag, and the scene or why not.
    Recovered(Option<PathBuf>, bool, Result<Box<NativeOpened>, String>),
    /// The portal's Open With chooser was asked for, or failed.
    Handed(PathBuf, Result<(), String>),
    /// An export was written (its triangles, whether vertex groups were
    /// left out by the format, and whether sculpt layers were not written as
    /// morph targets although the object had some), or why not.
    Exported(PathBuf, usize, Option<Format>, bool, Result<u64, String>),
}

/// The morph targets an export carries (resolved from the object's sculpt
/// layers), and whether the object had layers a GLB or glTF could carry but
/// this export left out (so the Exported message can say so).
struct ExportLayers {
    targets: Vec<MorphTarget>,
    skipped: bool,
}

/// What a picked file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Open,
    Import,
    SaveAs,
    Export,
    /// Export Canvas Image (SD-SW-008).
    Image,
}

/// What waits behind the save-changes question.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    /// File → New.
    New,
    /// File → Open….
    Open,
    /// File → Open Recent, this file (or a file named at start).
    Recent(PathBuf),
    /// Quit, or the window closing.
    Quit,
}

/// A question over the canvas about a file being opened.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ask {
    /// Another suite application's file: open it there, or import it.
    Owner(PathBuf, &'static str),
    /// Another program's file: import it?
    Foreign(PathBuf),
    /// Saving over a file from a newer SculptWerks.
    Newer(PathBuf),
}

/// What the shell must do after [`Files::poll`].
/// What an imported glTF or GLB carried in `SUITE_shared` (0.0.27).
#[derive(Debug)]
pub struct Carried {
    /// Its profiles, all of them.
    pub profiles: Vec<werks_mesh::profile::Profile>,
    /// The profile its parts shared, if they shared one.
    pub profile: Option<usize>,
}

pub enum Event {
    /// Show this scene, in place of the one shown.
    Scene(Box<Scene>),
    /// Add this mesh to the scene as a new object.
    Import(Box<RawMesh>),
    /// Add these objects (a native file imported) to the scene.
    ImportScene(Box<Scene>),
    /// Say this on the status line.
    Message(String),
    /// Put this file at the top of Open Recent.
    Recent(PathBuf),
    /// Remember this format as the one last exported.
    Exported(Format),
    /// Export Canvas Image… was chosen: open its window.
    ImageWindow,
    /// Write the canvas image to this file, JPG if `true`, else PNG.
    ExportImage(PathBuf, bool),
    /// Quit.
    Quit,
    /// An autosaved copy was recovered (0.0.31): show this scene, unsaved;
    /// or it could not be read, and why.
    Recovered(Result<Box<Scene>, String>),
}

/// A native save belongs to exactly one document and edit, even when
/// two successive documents share a path or the same number of edits.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct DocumentState {
    document: u64,
    revision: u64,
}

/// The File menu's state.
pub struct Files {
    /// The current file, if the scene came from or was saved to one.
    pub current: Option<Current>,
    /// Whether the scene is as last opened or saved: nothing unsaved.
    pub saved: bool,
    state: DocumentState,
    writing: bool,
    send: Sender<Done>,
    receive: Receiver<Done>,
    /// A worker is running.
    busy: bool,
    /// A note about what an imported file held that is not kept.
    warning: Option<String>,
    /// A file waiting for its unit before it is read.
    ask_unit: Option<PathBuf>,
    /// A `.blend` waiting for its object to be chosen: path, unit, names.
    ask_object: Option<(PathBuf, f64, Vec<String>)>,
    /// The portal's name for the main window, so dialogs stay over it.
    parent: String,
    /// The save-changes question, and what waits behind it.
    asking: Option<Pending>,
    /// A question about the file being opened or saved.
    ask: Option<Ask>,
    /// What runs once the save the question asked for is written.
    after_save: Option<Pending>,
    /// Events raised outside [`Files::poll`], handed out by it.
    queued: Vec<Event>,
    /// The format last exported: first in Export's list.
    export_first: Format,
    /// Export → Active Object Only, as the menu last showed it.
    export_active_only: bool,
    /// An export waiting for its unit: path, format and the mesh.
    ask_export: Option<(PathBuf, Format, Box<RawMesh>)>,
    /// The origin the mesh being exported is measured from in a `.blend`:
    /// the active object's with Active Object Only, else the world's
    /// (0.0.30, SD-SW-010).
    export_origin: [f64; 3],
}

impl Files {
    /// No file yet.
    pub fn new() -> Self {
        let (send, receive) = channel();
        Self {
            current: None,
            saved: true,
            state: DocumentState::default(),
            writing: false,
            send,
            receive,
            busy: false,
            warning: None,
            ask_unit: None,
            ask_object: None,
            parent: String::new(),
            asking: None,
            ask: None,
            after_save: None,
            queued: Vec::new(),
            export_first: Format::Stl,
            export_active_only: false,
            ask_export: None,
            export_origin: [0.0; 3],
        }
    }

    /// Sets the window the dialogs open over ([`portal::parent_of`]).
    pub fn set_dialog_parent(&mut self, parent: String) {
        self.parent = parent;
    }

    /// The window the dialogs open over.
    pub fn dialog_parent(&self) -> &str {
        &self.parent
    }

    /// The File menu's items. `scene` is the scene shown; `active_only` is
    /// Export's Active Object Only and `last_export` the format last
    /// exported, both kept in the settings. Returns whether `active_only`
    /// changed.
    pub fn menu(
        &mut self,
        ui: &mut Ui,
        scene: &Scene,
        recent: &[PathBuf],
        active_only: &mut bool,
        last_export: Option<Format>,
    ) -> bool {
        if let Some(f) = last_export {
            self.export_first = f;
        }
        let idle = !self.busy;
        let something = !scene.is_empty() || self.current.is_some();
        if ui
            .add_enabled(idle && something, Button::new("New"))
            .on_hover_text("Clears The Scene")
            .clicked()
        {
            self.ask_then(ui.ctx(), scene, Pending::New);
            ui.close();
        }
        if scene.is_empty() {
            if ui
                .add_enabled(idle, Button::new("Open…"))
                .on_hover_text("GLB, STL, OBJ, PLY, 3MF, glTF Or Blender")
                .clicked()
            {
                self.ask_then(ui.ctx(), scene, Pending::Open);
                ui.close();
            }
        } else if ui
            .add_enabled(idle, Button::new("Import…"))
            .on_hover_text("Adds A File's Meshes To The Scene")
            .clicked()
        {
            self.pick(ui.ctx(), Purpose::Import);
            ui.close();
        }
        ui.add_enabled_ui(idle && !recent.is_empty(), |ui| {
            ui.menu_button("Open Recent", |ui| {
                for path in recent {
                    if ui
                        .button(file_name(path))
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        self.ask_then(ui.ctx(), scene, Pending::Recent(path.clone()));
                        ui.close();
                    }
                }
            });
        });
        ui.separator();
        if ui
            .add_enabled(idle, Button::new("Save"))
            .on_hover_text("Saves Over The File · Asks Where With None")
            .clicked()
        {
            self.save(ui.ctx(), scene);
            ui.close();
        }
        if ui.add_enabled(idle, Button::new("Save As…")).clicked() {
            self.pick(ui.ctx(), Purpose::SaveAs);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(idle && !scene.is_empty(), Button::new("Export…"))
            .on_hover_text("STL, GLB, OBJ, PLY, 3MF, glTF Or Blender")
            .clicked()
        {
            self.export_active_only = *active_only;
            self.pick(ui.ctx(), Purpose::Export);
            ui.close();
        }
        let before = *active_only;
        ui.checkbox(active_only, "Active Object Only")
            .on_hover_text("Off: Every Shown Object, Joined Into One Mesh");
        if ui
            .add_enabled(idle, Button::new("Export Canvas Image…"))
            .on_hover_text("The Canvas As A PNG Or JPG")
            .clicked()
        {
            self.queued.push(Event::ImageWindow);
            ui.close();
        }
        ui.separator();
        if ui.button("Quit").clicked() {
            self.quit(ui.ctx(), scene);
        }
        *active_only != before
    }

    /// Export Canvas Image's save dialog (SD-SW-008): PNG or JPG.
    pub fn pick_image(&mut self, ctx: &egui::Context) {
        self.pick(ctx, Purpose::Image);
    }

    /// Quit, or the window closing: asks first if anything is unsaved.
    pub fn quit(&mut self, ctx: &egui::Context, scene: &Scene) {
        // Do not start a second writer from the window close button.
        if self.writing {
            self.after_save.get_or_insert(Pending::Quit);
            return;
        }
        self.ask_then(ctx, scene, Pending::Quit);
    }

    /// Opens `path`, named on the command line at start, as Open Recent
    /// does.
    pub fn open_at_start(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.run(ctx, Pending::Recent(path));
    }

    /// Include edits that do not redraw geometry, such as a profile swap.
    pub fn changed(&mut self) {
        self.state.revision += 1;
        self.saved = false;
    }

    pub fn revision(&self) -> u64 {
        self.state.revision
    }

    fn replaced(&mut self, saved: bool) {
        self.state.document += 1;
        self.state.revision = 0;
        self.saved = saved;
        self.after_save = None;
        self.asking = None;
    }

    /// Whether the scene has changes not yet saved.
    fn unsaved(&self, scene: &Scene) -> bool {
        !self.saved && (!scene.is_empty() || self.current.is_some())
    }

    /// Runs `pending` at once, or asks the save-changes question first if
    /// anything is unsaved.
    fn ask_then(&mut self, ctx: &egui::Context, scene: &Scene, pending: Pending) {
        if self.unsaved(scene) {
            self.asking = Some(pending);
        } else {
            self.run(ctx, pending);
        }
    }

    /// Carries out what waited behind the question.
    fn run(&mut self, ctx: &egui::Context, pending: Pending) {
        match pending {
            Pending::New => {
                self.current = None;
                self.replaced(true);
                self.queued.push(Event::Scene(Box::default()));
            }
            Pending::Open => self.pick(ctx, Purpose::Open),
            Pending::Recent(path) => self.chosen(ctx, path, false),
            Pending::Quit => self.queued.push(Event::Quit),
        }
        ctx.request_repaint();
    }

    /// Reads the autosaved copy at `model` on a worker, for recovery
    /// (0.0.31, SD-SW-006): it comes back as the unsaved work of `source`
    /// (none for Untitled).
    pub fn recover(
        &mut self,
        ctx: &egui::Context,
        model: PathBuf,
        source: Option<PathBuf>,
        newer: bool,
    ) {
        self.spawn(ctx, move || {
            let result = std::fs::read(&model)
                .map_err(|e| e.to_string())
                .and_then(|bytes| native::read_native(&bytes).map_err(|e| e.to_string()))
                .map(Box::new);
            Done::Recovered(source, newer, result)
        });
    }

    /// Whether a save can start now.
    pub fn idle(&self) -> bool {
        !self.busy
    }

    /// Save: over the current file, asking first if a newer SculptWerks
    /// wrote it; with no current file, Save As….
    pub fn save(&mut self, ctx: &egui::Context, scene: &Scene) {
        match self.current.clone() {
            Some(c) if c.newer => self.ask = Some(Ask::Newer(c.path)),
            Some(c) => self.write(ctx, c.path, scene),
            None => self.pick(ctx, Purpose::SaveAs),
        }
    }

    /// Runs `work` on a worker, its result sent back as a [`Done`].
    fn spawn(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        let send = self.send.clone();
        let ctx = ctx.clone();
        self.busy = true;
        std::thread::spawn(move || {
            let _ = send.send(work());
            ctx.request_repaint();
        });
    }

    /// The desktop's file dialog, on a worker.
    fn pick(&mut self, ctx: &egui::Context, purpose: Purpose) {
        let current = self.current.clone();
        let parent = self.parent.clone();
        let first = self.export_first;
        self.spawn(ctx, move || {
            let folder = current
                .as_ref()
                .and_then(|c| c.path.parent().map(Into::into));
            let picked = match purpose {
                Purpose::Open | Purpose::Import => {
                    let exts: Vec<&str> = Format::ALL.iter().map(|f| f.extension()).collect();
                    let request = portal::Request {
                        title: if purpose == Purpose::Open {
                            "Open".into()
                        } else {
                            "Import".into()
                        },
                        filters: vec![Filter::extensions(
                            "Meshes (GLB, STL, OBJ, PLY, 3MF, glTF, Blender)",
                            &exts,
                        )],
                        folder,
                        ..portal::Request::default()
                    };
                    portal::open_file(&parent, &request)
                }
                Purpose::SaveAs => {
                    let filters = vec![Filter::extensions("SculptWerks Files (.glb)", &["glb"])];
                    let request = portal::Request {
                        title: "Save As".into(),
                        filters,
                        name: Some(
                            current
                                .as_ref()
                                .map_or_else(|| "Untitled.glb".to_owned(), |c| file_name(&c.path)),
                        ),
                        folder,
                        ..portal::Request::default()
                    };
                    portal::save_file(&parent, &request)
                }
                Purpose::Image => {
                    let request = portal::Request {
                        title: "Export Canvas Image".into(),
                        filters: vec![
                            Filter::extensions("PNG Image (.png)", &["png"]),
                            Filter::extensions("JPG Image (.jpg)", &["jpg", "jpeg"]),
                        ],
                        name: Some(
                            current
                                .as_ref()
                                .and_then(|c| c.path.file_stem())
                                .map_or_else(
                                    || "Untitled.png".to_owned(),
                                    |s| format!("{}.png", s.to_string_lossy()),
                                ),
                        ),
                        folder,
                        ..portal::Request::default()
                    };
                    portal::save_file(&parent, &request)
                }
                Purpose::Export => {
                    let stem = current
                        .as_ref()
                        .and_then(|c| c.path.file_stem())
                        .map_or_else(
                            || "Untitled".to_owned(),
                            |s| s.to_string_lossy().into_owned(),
                        );
                    let request = portal::Request {
                        title: "Export".into(),
                        filters: export_order(first).into_iter().map(filter_of).collect(),
                        name: Some(format!("{stem}.{}", first.extension())),
                        folder,
                        ..portal::Request::default()
                    };
                    portal::save_file(&parent, &request)
                }
            };
            Done::Picked(purpose, picked.map_err(failure_text))
        });
    }

    /// A file picked to open (`adding`: to import): a `.glb` goes to the
    /// owner check; a file naming no unit asks for one; the rest are read.
    fn chosen(&mut self, ctx: &egui::Context, path: PathBuf, adding: bool) {
        match Format::of(&path) {
            Some(Format::Glb) => self.sort(ctx, path, adding),
            Some(f) if f.has_unit() => self.import(ctx, path, 1.0, None),
            Some(_) => self.ask_unit = Some(path),
            None => self.queued.push(Event::Message(format!(
                "Couldn't Open {}: Not A Format SculptWerks Reads",
                file_name(&path)
            ))),
        }
    }

    /// The owner check on `path`, on a worker.
    fn sort(&mut self, ctx: &egui::Context, path: PathBuf, adding: bool) {
        self.spawn(ctx, move || {
            let owner = owner::owner(&path).map_err(|e| e.to_string());
            Done::Sorted(path, adding, owner)
        });
    }

    /// Reads native file `path` on a worker.
    fn read(&mut self, ctx: &egui::Context, path: PathBuf, adding: bool) {
        self.spawn(ctx, move || {
            let result = std::fs::read(&path)
                .map_err(FileError::from)
                .and_then(|bytes| native::read_native(&bytes))
                .map(Box::new)
                .map_err(|e| e.to_string());
            Done::Read(path, adding, result)
        });
    }

    /// Reads `path`'s meshes for importing, on a worker, `mm_per_unit`
    /// scaling a file that names no unit; for a `.blend`, mesh object
    /// `object`, or, with `None`, asking which when it holds several.
    fn import(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        mm_per_unit: f64,
        object: Option<String>,
    ) {
        self.spawn(ctx, move || {
            if Format::of(&path) == Some(Format::Blend) && object.is_none() {
                match werks_io::blend::mesh_objects(&path) {
                    Ok(names) if names.len() > 1 => return Done::Choose(path, mm_per_unit, names),
                    Ok(_) => {}
                    Err(e) => return Done::Imported(path, Err(e.to_string()), None),
                }
            }
            let mut result = werks_io::open(&path, mm_per_unit, object.as_deref())
                .map(Box::new)
                .map_err(|e| e.to_string());
            // The suite's shared extension (SUITE_FORMAT.md v1.0): profiles
            // carried through, and the locks by group name.
            let mut carried = None;
            if matches!(Format::of(&path), Some(Format::Glb | Format::Gltf))
                && let Ok((shared, merged)) = werks_io::suite::read_file(&path)
                && shared.present
                && let Ok(opened) = &mut result
            {
                let mesh = &mut opened.mesh;
                for name in shared.all_locked() {
                    if let Some(g) = mesh.vertex_groups().iter().position(|g| g.name == name) {
                        mesh.set_vertex_group_locked(g, true);
                    }
                }
                carried = Some(Carried {
                    profiles: shared.profiles,
                    profile: merged,
                });
            }
            Done::Imported(path, result, carried)
        });
    }

    /// Writes `mesh` to `path` as `format` on a worker, dividing its
    /// millimetres by `mm_per_unit` where the format names no unit. `layers`
    /// carries the morph targets to write (empty for none) and whether some
    /// sculpt layers were left out (for the message).
    fn export(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        format: Format,
        mm_per_unit: f64,
        mesh: RawMesh,
        layers: ExportLayers,
    ) {
        let lost = (!format.keeps_groups() && !mesh.vertex_groups().is_empty()).then_some(format);
        let triangles = mesh.triangle_count();
        let origin = self.export_origin;
        let ExportLayers {
            targets,
            skipped: skipped_layers,
        } = layers;
        self.spawn(ctx, move || {
            let result = werks_io::export(&mesh, format, mm_per_unit, origin, &path, &targets)
                .map_err(|e| e.to_string());
            Done::Exported(path, triangles, lost, skipped_layers, result)
        });
    }

    /// Hands `path` to the desktop portal's Open With chooser, on a worker.
    fn hand_over(&mut self, ctx: &egui::Context, path: PathBuf) {
        let parent = self.parent.clone();
        self.spawn(ctx, move || {
            let result = portal::open_with(&parent, &path).map_err(failure_text);
            Done::Handed(path, result)
        });
    }

    /// Writes `scene` to `path` on a worker.
    fn write(&mut self, ctx: &egui::Context, path: PathBuf, scene: &Scene) {
        let scene = scene.clone();
        let state = self.state;
        self.writing = true;
        self.spawn(ctx, move || {
            let result = native::write_native(&scene)
                .and_then(|bytes| {
                    werks_io::write_atomic(&path, &bytes)?;
                    Ok(bytes.len() as u64)
                })
                .map_err(|e| e.to_string());
            Done::Written(path, state, result)
        });
    }

    /// Takes finished work and says what the shell must do. `scene` is the
    /// scene shown, for a Save As picked.
    pub fn poll(&mut self, ctx: &egui::Context, scene: &Scene) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.queued);
        while let Ok(done) = self.receive.try_recv() {
            self.busy = false;
            match done {
                Done::Picked(_, Ok(None)) => self.after_save = None,
                Done::Picked(_, Err(why)) => {
                    self.after_save = None;
                    events.push(Event::Message(why));
                }
                Done::Picked(Purpose::Open, Ok(Some(p))) => self.chosen(ctx, p.path, false),
                Done::Picked(Purpose::Import, Ok(Some(p))) => self.chosen(ctx, p.path, true),
                Done::Picked(Purpose::SaveAs, Ok(Some(p))) => {
                    self.write(ctx, with_glb(p.path), scene);
                }
                Done::Picked(Purpose::Image, Ok(Some(p))) => {
                    let (path, jpg) = image_target(p.path, p.filter);
                    events.push(Event::ExportImage(path, jpg));
                }
                Done::Picked(Purpose::Export, Ok(Some(p))) => {
                    let listed = export_order(self.export_first);
                    let format =
                        export_format(&listed, p.filter, &p.path).unwrap_or(self.export_first);
                    let path = with_extension(p.path, format);
                    log::info!(
                        "export: list entry {:?}, {}, {}",
                        p.filter,
                        path.display(),
                        format.name()
                    );
                    self.export_first = format;
                    events.push(Event::Exported(format));
                    let stem = path
                        .file_stem()
                        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                    self.export_origin = match (self.export_active_only, scene.active()) {
                        (true, Some(o)) => o.origin,
                        _ => [0.0; 3],
                    };
                    // Only GLB and glTF can carry sculpt layers (as morph
                    // targets); note it when the object has some but they go.
                    let could_carry_layers = matches!(format, Format::Glb | Format::Gltf)
                        && scene
                            .active()
                            .is_some_and(|o| o.layers.as_ref().is_some_and(|l| !l.is_empty()));
                    match export_payload(scene, self.export_active_only, format, &stem) {
                        None => events.push(Event::Message("Nothing To Export".into())),
                        Some((mesh, targets)) if format.has_unit() => {
                            let skipped = could_carry_layers && targets.is_empty();
                            self.export(
                                ctx,
                                path,
                                format,
                                1.0,
                                mesh,
                                ExportLayers { targets, skipped },
                            );
                        }
                        Some((mesh, _)) => self.ask_export = Some((path, format, Box::new(mesh))),
                    }
                }
                Done::Exported(path, triangles, lost, skipped_layers, Ok(_)) => {
                    let mut text = format!("Exported {}: {triangles} Triangles", file_name(&path));
                    if let Some(f) = lost {
                        text += &format!(" · Vertex Groups Left Out: {} Holds None", f.name());
                    }
                    if skipped_layers {
                        text += " · Sculpt Layers Not Exported";
                    }
                    events.push(Event::Message(text));
                }
                Done::Exported(path, _, _, _, Err(why)) => {
                    events.push(Event::Message(format!(
                        "Couldn't Export {}: {why}",
                        file_name(&path)
                    )));
                }
                Done::Sorted(path, adding, Ok(Owner::SculptWerks)) => self.read(ctx, path, adding),
                Done::Sorted(path, _, Ok(Owner::Other)) => self.ask = Some(Ask::Foreign(path)),
                Done::Sorted(path, _, Ok(owner)) => {
                    let app = owner.app_name().unwrap_or("Another Program");
                    self.ask = Some(Ask::Owner(path, app));
                }
                Done::Choose(path, mm, names) => self.ask_object = Some((path, mm, names)),
                Done::Sorted(path, _, Err(why)) | Done::Read(path, _, Err(why)) => {
                    events.push(Event::Message(format!(
                        "Couldn't Open {}: {why}",
                        file_name(&path)
                    )));
                }
                Done::Recovered(_, _, Err(why)) => events.push(Event::Recovered(Err(why))),
                Done::Recovered(source, newer, Ok(opened)) => {
                    self.current = source.map(|path| Current {
                        path,
                        newer: newer || opened.newer,
                    });
                    self.replaced(false);
                    events.push(Event::Recovered(Ok(Box::new(opened.scene))));
                }
                Done::Read(path, true, Ok(opened)) => {
                    let count = opened.scene.objects.len();
                    events.push(Event::Message(format!(
                        "Imported {}: {count} {}",
                        file_name(&path),
                        plural(count, "Object")
                    )));
                    self.changed();
                    events.push(Event::ImportScene(Box::new(opened.scene)));
                }
                Done::Read(path, false, Ok(opened)) => {
                    let name = file_name(&path);
                    let count = opened.scene.objects.len();
                    let mut text = format!("Opened {name}: {count} {}", plural(count, "Object"));
                    if opened.newer {
                        text.push_str(" · Saved By A Newer SculptWerks");
                    }
                    events.push(Event::Message(text));
                    self.current = Some(Current {
                        path: path.clone(),
                        newer: opened.newer,
                    });
                    self.replaced(true);
                    events.push(Event::Recent(path));
                    events.push(Event::Scene(Box::new(opened.scene)));
                }
                Done::Imported(path, Ok(opened), carried) => {
                    let name = file_name(&path);
                    let mut text = format!(
                        "Imported {name}: {} Triangles",
                        opened.mesh.triangle_count()
                    );
                    if opened.collapsed > 0 {
                        text += &format!(
                            " · {} {} With No Area Dropped",
                            opened.collapsed,
                            plural(opened.collapsed, "Face")
                        );
                    }
                    events.push(Event::Message(text));
                    if !opened.dropped.is_empty() {
                        self.warning = Some(format!(
                            "{name} Holds {}. SculptWerks Keeps Geometry Only; They Were Not Imported.",
                            title_list(&opened.dropped)
                        ));
                    }
                    self.changed();
                    match carried {
                        // Its profiles come too, the part taking the one
                        // its parts shared.
                        Some(c) => {
                            let mut object = SceneObject::new(opened.mesh);
                            object.profile = c.profile;
                            events.push(Event::ImportScene(Box::new(Scene {
                                objects: vec![object],
                                profiles: c.profiles,
                                ..Scene::default()
                            })));
                        }
                        None => events.push(Event::Import(Box::new(opened.mesh))),
                    }
                }
                Done::Imported(path, Err(why), _) => {
                    events.push(Event::Message(format!(
                        "Couldn't Import {}: {why}",
                        file_name(&path)
                    )));
                }
                Done::Handed(path, result) => events.push(Event::Message(match result {
                    Ok(()) => format!("Choose The Application For {}", file_name(&path)),
                    Err(why) => format!("Couldn't Hand Over {}: {why}", file_name(&path)),
                })),
                Done::Written(path, state, Ok(bytes)) => {
                    self.writing = false;
                    // MeshForge 84c420c checks the submitted state on XYZ
                    // conversion. Guard every native save here, including Save As.
                    if state.document != self.state.document {
                        events.push(Event::Message(format!(
                            "Saved Previous Document {}",
                            file_name(&path)
                        )));
                        continue;
                    }
                    let current = state.revision == self.state.revision;
                    let mut text = format!("Saved {}", file_name(&path));
                    if !current {
                        text += " · Newer Changes Still Unsaved";
                    }
                    if native::near_limit(bytes) {
                        text.push_str(" · Nearing GLB's 4 GB Limit");
                    }
                    events.push(Event::Message(text));
                    events.push(Event::Recent(path.clone()));
                    self.current = Some(Current { path, newer: false });
                    // Save As still establishes the new destination for
                    // this document. Only the exact edit may close it.
                    self.saved = current;
                    if let Some(pending) = self.after_save.take() {
                        if current {
                            self.run(ctx, pending);
                        } else {
                            self.asking = Some(pending);
                        }
                    }
                }
                Done::Written(path, state, Err(why)) => {
                    self.writing = false;
                    if state.document == self.state.document {
                        self.after_save = None;
                    }
                    events.push(Event::Message(format!(
                        "Couldn't Save {}: {why}",
                        file_name(&path)
                    )));
                }
            }
        }
        events.append(&mut self.queued);
        events
    }

    fn answer(&mut self, ctx: &egui::Context, scene: &Scene, pending: Pending, answer: Answer) {
        self.asking = None;
        match answer {
            Answer::Save => {
                self.after_save = Some(pending);
                self.save(ctx, scene);
            }
            // As in SketchSmith c4f1690, permission to continue is not
            // a save. Only a successful replacement retires this document.
            Answer::DontSave => self.run(ctx, pending),
            Answer::Cancel => {}
        }
    }

    /// The questions over the canvas: save changes, a file's owner, saving
    /// over a newer file, and the note on importing.
    /// `units` is the unit last chosen for files that name none; returns
    /// whether it changed, so the settings are saved.
    pub fn windows(&mut self, ctx: &egui::Context, scene: &Scene, units: &mut FileUnits) -> bool {
        let mut changed = false;
        if let Some(path) = self.ask_unit.clone() {
            let mut go = None;
            dialog(ctx, "Unit", |ui| {
                ui.label(format!("{} Names No Unit. Its Unit:", file_name(&path)));
                changed |= unit_choice(ui, units);
                ui.horizontal(|ui| {
                    if ui.button("Import").clicked() {
                        go = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        go = Some(false);
                    }
                });
            });
            if let Some(go) = go {
                self.ask_unit = None;
                if go {
                    self.import(ctx, path, units.mm_per_unit(), None);
                }
            }
        }
        if let Some((path, format)) = self.ask_export.as_ref().map(|(p, f, _)| (p.clone(), *f)) {
            let mut go = None;
            dialog(ctx, "Unit", |ui| {
                ui.label(format!(
                    "{} Names No Unit. Export {} In:",
                    format.name(),
                    file_name(&path)
                ));
                changed |= unit_choice(ui, units);
                ui.horizontal(|ui| {
                    if ui.button("Export").clicked() {
                        go = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        go = Some(false);
                    }
                });
            });
            if let Some(go) = go
                && let Some((path, format, mesh)) = self.ask_export.take()
                && go
            {
                // Only unit-naming formats (OBJ, Blender) reach this dialog,
                // and none of them carries sculpt layers.
                self.export(
                    ctx,
                    path,
                    format,
                    units.mm_per_unit(),
                    *mesh,
                    ExportLayers {
                        targets: Vec::new(),
                        skipped: false,
                    },
                );
            }
        }
        if let Some((path, mm, names)) = self.ask_object.clone() {
            let mut chosen: Option<Option<String>> = None;
            dialog(ctx, "Import Which Object?", |ui| {
                ui.label(format!(
                    "{} Holds {} Mesh Objects",
                    file_name(&path),
                    names.len()
                ));
                for name in &names {
                    if ui.button(name).clicked() {
                        chosen = Some(Some(name.clone()));
                    }
                }
                if ui.button("Cancel").clicked() {
                    chosen = Some(None);
                }
            });
            if let Some(choice) = chosen {
                self.ask_object = None;
                if let Some(name) = choice {
                    self.import(ctx, path, mm, Some(name));
                }
            }
        }
        if let Some(pending) = self.asking.clone() {
            let name = self
                .current
                .as_ref()
                .map_or_else(|| "Untitled".to_owned(), |c| file_name(&c.path));
            let mut answer = None;
            dialog(ctx, "Unsaved Changes", |ui| {
                ui.label(format!("Save Changes To {name}?"));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        answer = Some(Answer::Save);
                    }
                    if ui.button("Don't Save").clicked() {
                        answer = Some(Answer::DontSave);
                    }
                    if ui.button("Cancel").clicked() {
                        answer = Some(Answer::Cancel);
                    }
                });
            });
            if let Some(answer) = answer {
                self.answer(ctx, scene, pending, answer);
            }
        }
        if let Some(ask) = self.ask.clone() {
            let mut close = false;
            match &ask {
                Ask::Owner(path, app) => {
                    dialog(ctx, &format!("{app} File"), |ui| {
                        ui.label(owner_question(app));
                        ui.horizontal(|ui| {
                            if ui.button(format!("Open In {app}")).clicked() {
                                self.hand_over(ctx, path.clone());
                                close = true;
                            }
                            if ui.button("Import Here").clicked() {
                                self.import(ctx, path.clone(), 1.0, None);
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                close = true;
                            }
                        });
                    });
                }
                Ask::Foreign(path) => {
                    dialog(ctx, "Made by Another Program", |ui| {
                        ui.label(format!(
                            "{} Was Made By Another Program. Import It Here As Meshes?",
                            file_name(path)
                        ));
                        ui.horizontal(|ui| {
                            if ui.button("Yes").clicked() {
                                self.import(ctx, path.clone(), 1.0, None);
                                close = true;
                            }
                            if ui.button("No").clicked() {
                                close = true;
                            }
                        });
                    });
                }
                Ask::Newer(path) => {
                    dialog(ctx, "Saved By A Newer SculptWerks", |ui| {
                        ui.label(format!(
                            "{} Was Saved By A Newer SculptWerks. Saving Over It Loses What This Version Does Not Know.",
                            file_name(path)
                        ));
                        ui.horizontal(|ui| {
                            if ui.button("Save Over").clicked() {
                                self.write(ctx, path.clone(), scene);
                                close = true;
                            }
                            if ui.button("Save As…").clicked() {
                                self.pick(ctx, Purpose::SaveAs);
                                close = true;
                            }
                            if ui.button("Cancel").clicked() {
                                self.after_save = None;
                                close = true;
                            }
                        });
                    });
                }
            }
            if close {
                self.ask = None;
            }
        }
        if let Some(text) = self.warning.clone() {
            dialog(ctx, "Not Imported", |ui| {
                ui.label(text);
                if ui.button("OK").clicked() {
                    self.warning = None;
                }
            });
        }
        changed
    }
}

/// A Yes / No question over the canvas, centred.
pub fn dialog(ctx: &egui::Context, title: &str, contents: impl FnOnce(&mut Ui)) {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            contents(ui);
        });
}

/// The owner check's question (production notes §3, M00).
fn owner_question(app: &str) -> String {
    format!("This is a {app} file. Open it in {app}, or import it here as meshes?")
}

/// A reply to the save-changes question.
#[derive(Clone, Copy)]
enum Answer {
    Save,
    DontSave,
    Cancel,
}

/// The unit choice: Blender (m), Print (mm) or Custom with its unit.
/// Returns whether it changed.
fn unit_choice(ui: &mut Ui, units: &mut FileUnits) -> bool {
    let before = *units;
    ui.horizontal(|ui| {
        ui.selectable_value(units, FileUnits::Blender, "Blender (m)");
        ui.selectable_value(units, FileUnits::Print, "Print (mm)");
        let custom = matches!(units, FileUnits::Custom(_));
        if ui.selectable_label(custom, "Custom").clicked() && !custom {
            *units = FileUnits::Custom(Units::Mm);
        }
    });
    if let FileUnits::Custom(unit) = units {
        ui.horizontal(|ui| {
            ui.label("Unit");
            for u in Units::ALL {
                ui.selectable_value(unit, u, u.symbol());
            }
        });
    }
    *units != before
}

/// A portal failure, as the status line says it.
fn failure_text(e: Failure) -> String {
    match e {
        Failure::NoPortal => "No File Dialog: Install xdg-desktop-portal".to_owned(),
        Failure::Other(why) => format!("File Dialog Failed: {why}"),
    }
}

/// Where Export Canvas Image writes and whether as JPG: the typed
/// extension decides, else the dialog's list entry (1: JPG); a name with
/// neither extension takes the format's.
fn image_target(path: PathBuf, filter: Option<usize>) -> (PathBuf, bool) {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    let jpg = match ext.as_deref() {
        Some("jpg" | "jpeg") => true,
        Some("png") => false,
        _ => filter == Some(1),
    };
    if ext
        .as_deref()
        .is_some_and(|e| ["png", "jpg", "jpeg"].contains(&e))
    {
        (path, jpg)
    } else {
        (path.with_extension(if jpg { "jpg" } else { "png" }), jpg)
    }
}

/// `path` ending in `.glb`: kept if it does, added otherwise (a name typed
/// with a trailing dot takes it once).
fn with_glb(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
    {
        return path;
    }
    let text = path.to_string_lossy();
    PathBuf::from(format!("{}.glb", text.trim_end_matches('.')))
}

/// What Export writes: the active object (`active_only`), or every shown
/// object joined into one mesh called `name`, each through its modifier
/// stack's Export toggles (0.0.39); `None` when there is none.
fn export_mesh(scene: &Scene, active_only: bool, name: &str) -> Option<RawMesh> {
    let (evaluated, _) = crate::modifiers::exported(scene);
    let scene = &evaluated;
    if active_only {
        return scene.active().map(|o| o.mesh.compacted());
    }
    let shown: Vec<usize> = (0..scene.objects.len())
        .filter(|&i| scene.objects[i].visible)
        .collect();
    scene.joined(&shown, name)
}

/// The mesh and the morph targets to export. A GLB or glTF export of a single
/// active object carries its sculpt layers as morph targets, so that path hands
/// back the object's composed mesh in its stored point order (no compaction)
/// with one [`MorphTarget`] per layer. For a surface object a target holds the
/// layer's per-point delta directly; for a detail object the layer's
/// contribution is up-propagated to the shown level (M08 sub-stage B) so every
/// target shares one point count. It is taken only when the object has no
/// modifiers, so its stored mesh is what is written; every other case (another
/// format, the whole scene, or a modifier that could change the points) falls
/// back to [`export_mesh`] with no targets.
fn export_payload(
    scene: &Scene,
    active_only: bool,
    format: Format,
    name: &str,
) -> Option<(RawMesh, Vec<MorphTarget>)> {
    if active_only
        && matches!(format, Format::Glb | Format::Gltf)
        && let Some(o) = scene.active()
        && o.modifiers.is_empty()
        && let Some(stack) = &o.layers
        && !stack.is_empty()
    {
        return Some((o.mesh.clone(), morph_targets(stack, o.detail.as_ref())));
    }
    export_mesh(scene, active_only, name).map(|mesh| (mesh, Vec::new()))
}

/// Resolves one [`MorphTarget`] per sculpt layer: its shown weight (strength, 0
/// while muted) and a per-shown-point object-space displacement (mm). For a
/// surface stack the displacement is the layer's own per-point delta; for a
/// detail stack it is the layer's contribution up-propagated to the shown level
/// via [`werks_mesh::detail::DetailStack::reconstruct_with`] — inject that one
/// layer at full strength and subtract the layer-free reconstruction — so every
/// target matches the exported (shown) mesh's point count (M08 sub-stage B).
fn morph_targets(stack: &LayerStack, detail: Option<&DetailStack>) -> Vec<MorphTarget> {
    let weight = |l: &SculptLayer| if l.muted { 0.0 } else { l.strength };
    match detail.filter(|d| d.top() > 0) {
        None => stack
            .layers()
            .iter()
            .map(|l| MorphTarget {
                name: l.name.clone(),
                weight: weight(l),
                deltas: (0..l.points()).map(|p| l.delta(p)).collect(),
            })
            .collect(),
        Some(detail) => {
            let without = detail.reconstruct_with(&[], werks_detail::subdivide);
            stack
                .layers()
                .iter()
                .map(|l| {
                    let unit = [(l.level(), (0..l.points()).map(|p| l.delta(p)).collect())];
                    let with = detail.reconstruct_with(&unit, werks_detail::subdivide);
                    let deltas = with
                        .positions()
                        .iter()
                        .zip(without.positions())
                        .map(|(w, o)| [w[0] - o[0], w[1] - o[1], w[2] - o[2]])
                        .collect();
                    MorphTarget {
                        name: l.name.clone(),
                        weight: weight(l),
                        deltas,
                    }
                })
                .collect()
        }
    }
}

/// Every format in Export's list order: `first` (the last exported) first,
/// then the rest.
fn export_order(first: Format) -> Vec<Format> {
    std::iter::once(first)
        .chain(Format::ALL.into_iter().filter(|f| *f != first))
        .collect()
}

/// The dialog's list entry for `format`.
fn filter_of(format: Format) -> Filter {
    Filter::extensions(
        format!("{} (.{})", format.name(), format.extension()),
        &[format.extension()],
    )
}

/// The format Export writes: the list entry left chosen, else the typed
/// extension; `None` when neither says.
fn export_format(listed: &[Format], entry: Option<usize>, path: &Path) -> Option<Format> {
    entry
        .and_then(|i| listed.get(i).copied())
        .or_else(|| Format::of(path))
}

/// `path` with `format`'s extension: kept if it has it, put in place of
/// another format's, added otherwise.
fn with_extension(path: PathBuf, format: Format) -> PathBuf {
    match Format::of(&path) {
        Some(f) if f == format => return path,
        Some(_) => return path.with_extension(format.extension()),
        None => {}
    }
    // A name typed with a trailing dot ("ox.") takes the extension once.
    let text = path.to_string_lossy();
    PathBuf::from(format!(
        "{}.{}",
        text.trim_end_matches('.'),
        format.extension()
    ))
}

/// `path`'s file name, as shown.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// `word`, with an `s` unless `n` is one.
fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        word.to_owned()
    } else {
        format!("{word}s")
    }
}

/// "UVs, Materials And Colours".
fn title_list(items: &[&str]) -> String {
    let cap = |s: &str| {
        let mut c = s.chars();
        c.next()
            .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
    };
    let words: Vec<String> = items.iter().map(|s| cap(s)).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} And {last}", rest.join(", ")),
        _ => words.join(""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn morph_targets_surface_takes_layer_deltas_directly() {
        // A surface object's morph targets are its layers' per-point deltas,
        // weighted by each layer's shown factor (0 while muted); M08 stage 4b.
        let base = werks_mesh::test_meshes::quad_box(10.0);
        let n = base.vertex_count();
        let mut d = vec![[0.0f32; 3]; n];
        d[0] = [1.0, 2.0, 3.0];
        let stack = LayerStack::from_parts(
            vec![
                SculptLayer::from_parts("bump", d, 0.5, false, 0),
                SculptLayer::from_parts("hidden", vec![[9.0; 3]; n], 1.0, true, 0),
            ],
            0,
        );
        let targets = morph_targets(&stack, None);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].name, "bump");
        assert!((targets[0].weight - 0.5).abs() < 1e-6);
        assert_eq!(targets[0].deltas.len(), n);
        assert_eq!(targets[0].deltas[0], [1.0, 2.0, 3.0]);
        // A muted layer keeps its deltas but exports at weight 0.
        assert_eq!(targets[1].weight, 0.0);
        assert_eq!(targets[1].deltas[0], [9.0, 9.0, 9.0]);
    }

    #[test]
    fn morph_targets_detail_up_propagate_to_the_shown_level() {
        // A detail object's layer is anchored below the shown level, so its
        // target is up-propagated through the subdivision to the shown point
        // count — the M08 sub-stage B resolution.
        let base = werks_mesh::test_meshes::quad_box(10.0);
        let n0 = base.vertex_count();
        let mut stack = DetailStack::new(base.clone());
        stack.push(werks_detail::subdivide(stack.shown()));
        stack.recompute_above(werks_detail::subdivide);
        let mut d0 = vec![[0.0f32; 3]; n0];
        d0[0] = [0.0, 0.0, 3.0]; // a level-0 push
        let layers =
            LayerStack::from_parts(vec![SculptLayer::from_parts("bump", d0, 0.5, false, 0)], 0);
        let shown = stack.reconstruct_with(&[], werks_detail::subdivide);
        let targets = morph_targets(&layers, Some(&stack));
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].name, "bump");
        assert!((targets[0].weight - 0.5).abs() < 1e-6);
        assert!(shown.vertex_count() > n0); // the shown level is finer
        assert_eq!(targets[0].deltas.len(), shown.vertex_count());
        // The level-0 displacement reaches the shown level after propagation.
        assert!(
            targets[0]
                .deltas
                .iter()
                .any(|d| d.iter().any(|&x| x.abs() > 1e-6))
        );
    }

    #[test]
    fn image_names() {
        let t = |p: &str, f| image_target(PathBuf::from(p), f);
        assert_eq!(t("a/ox.png", Some(1)), (PathBuf::from("a/ox.png"), false));
        assert_eq!(t("a/ox.JPEG", None), (PathBuf::from("a/ox.JPEG"), true));
        assert_eq!(t("a/ox", Some(1)), (PathBuf::from("a/ox.jpg"), true));
        assert_eq!(t("a/ox.v2", None), (PathBuf::from("a/ox.png"), false));
    }

    #[test]
    fn names_and_lists() {
        assert_eq!(with_glb(PathBuf::from("a/ox")), PathBuf::from("a/ox.glb"));
        assert_eq!(with_glb(PathBuf::from("a/ox.")), PathBuf::from("a/ox.glb"));
        assert_eq!(
            with_glb(PathBuf::from("a/ox.GLB")),
            PathBuf::from("a/ox.GLB")
        );
        assert_eq!(
            with_glb(PathBuf::from("a/ox.v2")),
            PathBuf::from("a/ox.v2.glb")
        );
        assert_eq!(title_list(&["UVs", "materials"]), "UVs And Materials");
        assert_eq!(title_list(&["colours"]), "Colours");
        assert_eq!(plural(1, "Object"), "Object");
        assert_eq!(plural(0, "Object"), "Objects");
        assert_eq!(
            owner_question("SketchSmith"),
            "This is a SketchSmith file. Open it in SketchSmith, or import it here as meshes?"
        );
    }

    /// Every event `files` hands out now.
    fn drain(files: &mut Files, ctx: &egui::Context) -> Vec<&'static str> {
        drain_with(files, ctx, &Scene::default())
    }

    /// As [`drain`], with `scene` shown.
    fn drain_with(files: &mut Files, ctx: &egui::Context, scene: &Scene) -> Vec<&'static str> {
        files
            .poll(ctx, scene)
            .iter()
            .map(|e| match e {
                Event::Scene(_) => "scene",
                Event::Import(_) => "import",
                Event::ImportScene(_) => "import scene",
                Event::Quit => "quit",
                Event::Message(_) => "message",
                Event::Recent(_) => "recent",
                Event::Exported(_) => "exported",
                Event::ImageWindow => "image window",
                Event::ExportImage(..) => "export image",
                Event::Recovered(Ok(_)) => "recovered",
                Event::Recovered(Err(_)) => "not recovered",
            })
            .collect()
    }

    fn one_object() -> Scene {
        let mut s = Scene::default();
        s.add(werks_mesh::test_meshes::quad_box(1.0));
        s
    }

    #[test]
    fn new_and_quit_run_at_once_with_nothing_unsaved() {
        let ctx = egui::Context::default();
        let scene = one_object();
        let mut f = Files::new();
        f.current = Some(Current {
            path: PathBuf::from("/t/ox.glb"),
            newer: false,
        });
        f.ask_then(&ctx, &scene, Pending::New);
        assert!(f.asking.is_none());
        assert!(f.current.is_none() && f.saved);
        assert_eq!(drain(&mut f, &ctx), ["scene"]);
        f.quit(&ctx, &scene);
        assert_eq!(drain(&mut f, &ctx), ["quit"]);
    }

    #[test]
    fn unsaved_changes_ask_first() {
        let ctx = egui::Context::default();
        let mut f = Files::new();
        f.saved = false;
        f.quit(&ctx, &one_object());
        assert_eq!(f.asking, Some(Pending::Quit));
        assert!(
            drain(&mut f, &ctx).is_empty(),
            "nothing runs until answered"
        );
        // An empty scene with no file: nothing to lose, so no question.
        f.asking = None;
        f.ask_then(&ctx, &Scene::default(), Pending::New);
        assert!(f.asking.is_none());
        assert_eq!(drain(&mut f, &ctx), ["scene"]);
    }

    #[test]
    fn saving_over_a_newer_file_asks_first() {
        let ctx = egui::Context::default();
        let mut f = Files::new();
        f.current = Some(Current {
            path: PathBuf::from("/t/new.glb"),
            newer: true,
        });
        f.save(&ctx, &one_object());
        assert_eq!(f.ask, Some(Ask::Newer(PathBuf::from("/t/new.glb"))));
        assert!(!f.busy, "nothing written until answered");
    }

    /// Polls until no worker runs, through any chain of workers (the
    /// owner check, then the read), and returns every event handed out.
    fn settle(f: &mut Files, ctx: &egui::Context) -> Vec<&'static str> {
        let mut events = Vec::new();
        for _ in 0..500 {
            events.extend(drain(f, ctx));
            if !f.busy {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        events
    }

    #[test]
    fn a_recovered_copy_comes_back_as_its_files_unsaved_work() {
        let ctx = egui::Context::default();
        let d = std::env::temp_dir().join(format!("sculptwerks-recover-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let copy = d.join("copy.glb");
        std::fs::write(&copy, native::write_native(&one_object()).unwrap()).unwrap();
        let mut f = Files::new();
        f.recover(&ctx, copy.clone(), Some(PathBuf::from("/t/part.glb")), true);
        assert_eq!(settle(&mut f, &ctx), ["recovered"]);
        assert!(!f.saved, "recovered work is unsaved");
        let c = f.current.clone().unwrap();
        assert_eq!(c.path, PathBuf::from("/t/part.glb"));
        assert!(c.newer);
        // Untitled work stays Untitled; a copy gone is said so.
        let mut f = Files::new();
        f.recover(&ctx, copy, None, false);
        assert_eq!(settle(&mut f, &ctx), ["recovered"]);
        assert!(f.current.is_none() && !f.saved);
        f.recover(&ctx, d.join("gone.glb"), None, false);
        assert_eq!(settle(&mut f, &ctx), ["not recovered"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_saved_scene_opens_again_and_a_sketchsmith_file_asks() {
        let ctx = egui::Context::default();
        let d = std::env::temp_dir().join(format!("sculptwerks-files-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("scene.glb");
        let mut f = Files::new();
        f.write(&ctx, path.clone(), &one_object());
        assert_eq!(settle(&mut f, &ctx), ["message", "recent"]);
        assert!(f.saved);
        assert_eq!(
            f.current.as_ref().map(|c| c.path.clone()),
            Some(path.clone())
        );
        f.open_at_start(&ctx, path.clone());
        assert_eq!(settle(&mut f, &ctx), ["message", "recent", "scene"]);
        let sketch = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../werks-io/tests/fixtures/sketchsmith_cube_10mm.glb"
        ));
        f.open_at_start(&ctx, sketch.clone());
        assert!(settle(&mut f, &ctx).is_empty());
        assert_eq!(f.ask, Some(Ask::Owner(sketch.clone(), "SketchSmith")));
        f.ask = None;
        f.import(&ctx, sketch, 1.0, None);
        assert_eq!(settle(&mut f, &ctx), ["message", "import"]);
        assert!(!f.saved, "an import is an unsaved change");
        // Import… of our own file adds its objects; it does not replace.
        f.chosen(&ctx, path.clone(), true);
        assert_eq!(settle(&mut f, &ctx), ["message", "import scene"]);
        // A file naming no unit asks for one before it is read.
        let stl = d.join("box.stl");
        let m = werks_mesh::test_meshes::quad_box(20.0);
        werks_io::write_atomic(&stl, &werks_io::stl::write_stl(&m, 1.0)).unwrap();
        f.chosen(&ctx, stl.clone(), true);
        assert_eq!(f.ask_unit, Some(stl.clone()));
        assert!(!f.busy, "nothing read until the unit is chosen");
        f.ask_unit = None;
        f.import(&ctx, stl, 1.0, None);
        assert_eq!(settle(&mut f, &ctx), ["message", "import"]);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_list_entry_decides_the_export_format() {
        let listed = export_order(Format::Obj);
        assert_eq!(listed.len(), Format::ALL.len());
        assert_eq!(listed[0], Format::Obj);
        let ox = Path::new("ox.stl");
        for (i, f) in listed.iter().enumerate() {
            assert_eq!(export_format(&listed, Some(i), ox), Some(*f));
        }
        assert_eq!(export_format(&listed, None, ox), Some(Format::Stl));
        assert_eq!(export_format(&listed, None, Path::new("ox")), None);
        assert_eq!(
            with_extension(PathBuf::from("a/ox.stl"), Format::Glb),
            PathBuf::from("a/ox.glb")
        );
        assert_eq!(
            with_extension(PathBuf::from("a/ox."), Format::Blend),
            PathBuf::from("a/ox.blend")
        );
        assert_eq!(
            with_extension(PathBuf::from("a/ox.3mf"), Format::ThreeMf),
            PathBuf::from("a/ox.3mf")
        );
    }

    #[test]
    fn export_writes_the_shown_objects_or_the_active_one() {
        let mut scene = one_object();
        scene.add(werks_mesh::test_meshes::quad_box(2.0));
        scene.set_visible(0, false);
        let shown = export_mesh(&scene, false, "ox").unwrap();
        assert_eq!((shown.name.as_str(), shown.face_count()), ("ox", 6));
        scene.set_visible(0, true);
        assert_eq!(export_mesh(&scene, false, "ox").unwrap().face_count(), 12);
        let active = scene.active().unwrap().mesh.name.clone();
        let one = export_mesh(&scene, true, "ox").unwrap();
        assert_eq!((one.name.clone(), one.face_count()), (active, 6));
        assert!(export_mesh(&Scene::default(), false, "ox").is_none());
    }

    #[test]
    fn export_takes_the_chosen_format_and_asks_a_unit_where_none_is_named() {
        let ctx = egui::Context::default();
        let d = std::env::temp_dir().join(format!("sculptwerks-export-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let scene = one_object();
        let mut f = Files::new();
        let settle = |f: &mut Files| {
            let mut events = Vec::new();
            for _ in 0..500 {
                events.extend(drain_with(f, &ctx, &scene));
                if !f.busy {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            events
        };
        // GLB chosen in the list over a name typed `.stl`: `ox.glb`, no
        // unit asked.
        let glb = export_order(Format::Stl)
            .iter()
            .position(|&x| x == Format::Glb);
        f.busy = true;
        f.send
            .send(Done::Picked(
                Purpose::Export,
                Ok(Some(Picked {
                    path: d.join("ox.stl"),
                    filter: glb,
                })),
            ))
            .unwrap();
        assert_eq!(settle(&mut f), ["exported", "message"]);
        assert!(d.join("ox.glb").exists() && !d.join("ox.stl").exists());
        assert_eq!(f.export_first, Format::Glb);
        // STL names no unit: asked first, nothing written yet.
        f.busy = true;
        f.send
            .send(Done::Picked(
                Purpose::Export,
                Ok(Some(Picked {
                    path: d.join("ox.stl"),
                    filter: None,
                })),
            ))
            .unwrap();
        assert_eq!(settle(&mut f), ["exported"]);
        let (path, format, mesh) = f.ask_export.take().unwrap();
        assert_eq!((path.clone(), format), (d.join("ox.stl"), Format::Stl));
        assert!(!path.exists());
        f.export(
            &ctx,
            path.clone(),
            format,
            1000.0,
            *mesh,
            ExportLayers {
                targets: Vec::new(),
                skipped: false,
            },
        );
        assert_eq!(settle(&mut f), ["message"]);
        let back = werks_io::open(&path, 1000.0, None).unwrap().mesh;
        let (lo, hi) = back.bounds().unwrap();
        assert!((hi[0] - lo[0] - 1.0).abs() < 1e-4, "metres there and back");
        assert!(f.saved, "exporting is not an unsaved change");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn save_completion_only_covers_the_submitted_edit() {
        let ctx = egui::Context::default();
        let mut f = Files::new();
        let mut scene = one_object();
        let path =
            std::env::temp_dir().join(format!("sculptwerks-delayed-{}.glb", std::process::id()));
        f.changed();
        f.write(&ctx, path.clone(), &scene);
        f.quit(&ctx, &scene);
        assert_eq!(f.after_save, Some(Pending::Quit));
        // Hold completion in the channel until a non-geometric edit arrives.
        scene.add_profile("New material");
        f.changed();
        assert_eq!(settle(&mut f, &ctx), ["message", "recent"]);
        assert!(!f.saved);
        assert_eq!(f.asking, Some(Pending::Quit));
        assert_eq!(f.current.as_ref().unwrap().path, path);
        let saved = native::read_native(&std::fs::read(&path).unwrap()).unwrap();
        assert_ne!(saved.scene.profiles, scene.profiles);
        f.answer(&ctx, &scene, Pending::Quit, Answer::Save);
        assert_eq!(settle(&mut f, &ctx), ["message", "recent", "quit"]);
        assert!(f.saved);
        let saved = native::read_native(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.scene.profiles, scene.profiles);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn replaced_document_rejects_save_with_identical_revision() {
        let ctx = egui::Context::default();
        let mut f = Files::new();
        f.changed();
        let old = f.state;
        f.after_save = Some(Pending::Quit);
        f.run(&ctx, Pending::New);
        assert_eq!(drain(&mut f, &ctx), ["scene"]);
        f.changed();
        assert_eq!(old.revision, f.revision());
        f.send
            .send(Done::Written("old.glb".into(), old, Ok(100)))
            .unwrap();
        assert_eq!(drain(&mut f, &ctx), ["message"]);
        assert!(!f.saved && f.current.is_none() && f.asking.is_none());
    }

    #[test]
    fn abandoned_open_keeps_the_original_dirty() {
        let ctx = egui::Context::default();
        let scene = one_object();
        let mut f = Files::new();
        f.current = Some(Current {
            path: "original.glb".into(),
            newer: false,
        });
        f.changed();
        let state = f.state;
        let missing = std::env::temp_dir().join(format!(
            "sculptwerks-missing-{}/absent.glb",
            std::process::id()
        ));
        f.answer(&ctx, &scene, Pending::Recent(missing), Answer::DontSave);
        assert!(!f.saved);
        assert_eq!(settle(&mut f, &ctx), ["message"]);
        assert!(!f.saved);
        f.send.send(Done::Picked(Purpose::Open, Ok(None))).unwrap();
        assert!(drain_with(&mut f, &ctx, &scene).is_empty());
        assert!(!f.saved);
        let other = PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../werks-io/tests/fixtures/sketchsmith_cube_10mm.glb"
        ));
        f.answer(&ctx, &scene, Pending::Recent(other), Answer::DontSave);
        assert!(settle(&mut f, &ctx).is_empty());
        assert!(matches!(f.ask.take(), Some(Ask::Owner(..))));
        assert_eq!(f.state, state);
        assert_eq!(
            f.current.as_ref().unwrap().path,
            PathBuf::from("original.glb")
        );
        f.quit(&ctx, &scene);
        assert_eq!(f.asking, Some(Pending::Quit));
    }
}
