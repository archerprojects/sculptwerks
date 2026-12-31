//! SculptWerks — the Vertex Groups tab | v0.0.21 | Monday 23 November 2026
//!
//! The **Vertex Groups** tab's panel, last on the Operations Bar, as
//! Blender 4.0.2's vertex group window (the suite's UI standard §1). It
//! reads the active object's [`RawMesh`] and hands back an [`Edit`],
//! selection flips or a message for the shell to apply; nothing of it goes
//! in Operation Inputs.
//!
//! * **The window:** the list in a framed inset box, a shade darker than
//!   the panel, rows one UI unit high (20 px), every other one a shade
//!   lighter and empty rows filling the box; the active group's row filled
//!   with the selection colour. Each row: the vertex group icon, the name,
//!   the padlock. One active group; a click makes a group active; a
//!   double-click renames it (Enter keeps, Esc cancels).
//! * **Beside the list:** + (an empty group, "Group", "Group.001"), −
//!   (deletes the active group, the one above becoming active), ▾ (the
//!   specials menu), ▲ ▼ (move the active group; shown while one is
//!   active), drawn as icons a row high.
//! * **The list's foot:** the ▸ triangle opening the filter (name, Invert,
//!   A–Z, Reverse; display only) and the grip dragged to show more or
//!   fewer rows. The list shows 3 rows, or 5 while a group is active.
//! * **Below,** while groups exist: Assign · Remove and Select · Deselect as
//!   two joined pairs, and the Weight, a full-width slider ([`weight_slider`]):
//!   a drag or a click sets it, a double-click types it, 0 to 1.
//! * **The padlock** (Blender's `lock_weight`): while the active group is
//!   locked, Assign, Remove, Clear Active Group and Remove from All Groups
//!   refuse, "The Active Vertex Group Is Locked".
//! * **The bottom line** gives the procedure while the tab is open
//!   ([`VGroupPanel::hint`]).

use egui::{Button, Color32, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use werks_mesh::groups::{self, LockAll};
use werks_mesh::history::Edit;
use werks_mesh::raw::RawMesh;
use werks_mesh::selection;

/// A row's height and the icon buttons' size: one UI unit.
const ROW: f32 = 20.0;

/// The selection colour of the active row and the slider's fill.
const SELECTION: Color32 = Color32::from_rgb(52, 112, 222);

/// The bottom-line message while the active group is locked.
pub const LOCKED: &str = "The Active Vertex Group Is Locked";

/// The panel's own state: the active group, renaming, and the list's view.
#[derive(Debug, Default)]
pub struct VGroupPanel {
    /// The active group: every button below the list acts on it alone.
    pub active: Option<usize>,
    /// The group being renamed, the name typed so far, and whether the
    /// field has taken focus (taken once, so Enter's loss of focus applies).
    renaming: Option<(usize, String, bool)>,
    filter_open: bool,
    filter: String,
    invert: bool,
    sort_az: bool,
    reverse: bool,
    /// Rows added (or taken, below 0) by the grip.
    extra_rows: f32,
}

/// What a frame of the panel asks the shell to do.
#[derive(Default)]
pub struct Outcome {
    /// A change to the groups, one undo step.
    pub edit: Option<Edit>,
    /// A selection change (Select, Deselect).
    pub flips: Option<selection::Flips>,
    /// A message for the bottom line.
    pub message: Option<String>,
}

/// An item of the specials menu (▾), in Blender's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Special {
    SortByName,
    Copy,
    Mirror,
    RemoveFromAll,
    ClearActive,
    DeleteUnlocked,
    DeleteAll,
    Lock(LockAll),
}

/// The icons of the buttons beside the list and at its foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Icon {
    Plus,
    Minus,
    Specials,
    Up,
    Down,
    FilterClosed,
    FilterOpen,
}

impl VGroupPanel {
    /// Forgets the active group (another object became active).
    pub fn reset(&mut self) {
        self.active = None;
        self.renaming = None;
    }

    /// Keeps the active group and the rename within the list.
    pub fn fit(&mut self, mesh: &RawMesh) {
        let n = mesh.vertex_groups().len();
        if self.active.is_some_and(|g| g >= n) {
            self.active = None;
        }
        if self.renaming.as_ref().is_some_and(|(g, _, _)| *g >= n) {
            self.renaming = None;
        }
    }

    /// The procedure, for the bottom line while the tab is open.
    pub fn hint(&self, mesh: &RawMesh) -> &'static str {
        let groups = mesh.vertex_groups();
        match self.active.and_then(|g| groups.get(g)) {
            None if groups.is_empty() => "Add a Group With +",
            None => "Click a Group to Make It Active",
            Some(g) if g.locked => LOCKED,
            Some(_) if groups::selected_points(mesh).is_empty() => "Select Points, Then Assign",
            Some(_) => "Assign at the Weight, or Remove",
        }
    }

    /// Draws the panel for `mesh`; `weight` is the Weight Assign gives.
    pub fn show(&mut self, ui: &mut Ui, mesh: &RawMesh, weight: &mut f32) -> Outcome {
        self.fit(mesh);
        let mut out = Outcome::default();
        let names: Vec<(usize, String, bool)> = mesh
            .vertex_groups()
            .iter()
            .enumerate()
            .map(|(i, g)| (i, g.name.clone(), g.locked))
            .collect();
        let shown = self.shown(&names);
        let side = ROW + 6.0;
        let mut special = None;
        ui.horizontal_top(|ui| {
            let list_w = (ui.available_width() - side).max(60.0);
            ui.vertical(|ui| {
                ui.set_width(list_w);
                self.list(ui, &names, &shown, list_w, mesh, &mut out);
                self.foot(ui);
            });
            // Beside the list, top to bottom: + − ▾ ▲ ▼.
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if icon_button(
                    ui,
                    Icon::Plus,
                    "Add a New Vertex Group to the Active Object",
                    true,
                ) {
                    out.edit = Some(groups::add(mesh));
                    self.active = Some(names.len());
                }
                if icon_button(
                    ui,
                    Icon::Minus,
                    "Delete the Active Vertex Group",
                    self.active.is_some(),
                ) && let Some(g) = self.active
                {
                    out.edit = Some(groups::delete(mesh, &[g]));
                    // The one above it, or the new first, becomes active.
                    self.active = (names.len() > 1).then(|| g.saturating_sub(1));
                }
                ui.add_space(6.0);
                let menu = ui
                    .add(Button::new("").min_size(Vec2::splat(ROW)))
                    .on_hover_text("Vertex Group Specials");
                paint_icon(
                    ui.painter(),
                    menu.rect,
                    Icon::Specials,
                    ui.visuals().widgets.inactive.fg_stroke.color,
                );
                egui::Popup::menu(&menu).show(|ui| {
                    if let Some(s) = specials(ui, self.active.is_some()) {
                        special = Some(s);
                    }
                });
                if let Some(g) = self.active {
                    ui.add_space(6.0);
                    if icon_button(
                        ui,
                        Icon::Up,
                        "Move the Active Vertex Group Up in the List",
                        true,
                    ) {
                        let e = groups::move_group(mesh, g, true);
                        if !e.is_empty() {
                            out.edit = Some(e);
                            self.active = Some(g - 1);
                        }
                    }
                    if icon_button(
                        ui,
                        Icon::Down,
                        "Move the Active Vertex Group Down in the List",
                        true,
                    ) {
                        let e = groups::move_group(mesh, g, false);
                        if !e.is_empty() {
                            out.edit = Some(e);
                            self.active = Some(g + 1);
                        }
                    }
                }
            });
        });
        if let Some(s) = special {
            self.special(s, mesh, &names, &mut out);
        }
        if names.is_empty() {
            return out;
        }
        ui.add_space(4.0);
        let active = self.active;
        let has = active.is_some();
        let locked = active.is_some_and(|g| names[g].2);
        // Two joined pairs, each half the panel (Blender's aligned rows).
        let gap = 6.0;
        let button_w = (ui.available_width() - gap) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // Tight padding, so the four fit the panel's width.
            ui.spacing_mut().button_padding.x = 1.0;
            let wide = |label: &'static str| Button::new(label).min_size(vec2(button_w, 0.0));
            if ui
                .add_enabled(has, wide("Assign"))
                .on_hover_text("Assign the Selected Vertices to the Active Vertex Group")
                .clicked()
                && let Some(g) = active
            {
                let points = groups::selected_points(mesh).len();
                if locked {
                    out.message = Some(LOCKED.into());
                } else if points == 0 {
                    out.message = Some("Select Points, Then Assign".into());
                } else {
                    out.edit = Some(groups::assign(mesh, g, *weight));
                    out.message = Some(format!(
                        "{} at {}",
                        counted(points, "Vertex", "Vertices"),
                        format_weight(*weight)
                    ));
                }
            }
            if ui
                .add_enabled(has, wide("Remove"))
                .on_hover_text("Remove the Selected Vertices From the Active Vertex Group")
                .clicked()
                && let Some(g) = active
            {
                if locked {
                    out.message = Some(LOCKED.into());
                } else {
                    out.edit = Some(groups::remove(mesh, &[g]));
                }
            }
            ui.add_space(gap);
            if ui
                .add_enabled(has, wide("Select"))
                .on_hover_text("Select All the Vertices Assigned to the Active Vertex Group")
                .clicked()
                && let Some(g) = active
            {
                out.flips = Some(groups::select(mesh, &[g]));
            }
            if ui
                .add_enabled(has, wide("Deselect"))
                .on_hover_text("Deselect All Selected Vertices Assigned to the Active Vertex Group")
                .clicked()
                && let Some(g) = active
            {
                out.flips = Some(groups::deselect(mesh, &[g]));
            }
        });
        ui.add_space(2.0);
        if let Some(w) = weight_slider(ui, *weight) {
            *weight = w;
        }
        out
    }

    /// The groups in the order shown, after the filter options.
    fn shown(&self, names: &[(usize, String, bool)]) -> Vec<usize> {
        let needle = self.filter.trim().to_lowercase();
        let mut v: Vec<usize> = names
            .iter()
            .filter(|(_, n, _)| {
                needle.is_empty() || n.to_lowercase().contains(&needle) != self.invert
            })
            .map(|(i, _, _)| *i)
            .collect();
        if self.sort_az {
            v.sort_by(|&a, &b| names[a].1.cmp(&names[b].1));
        }
        if self.reverse {
            v.reverse();
        }
        v
    }

    /// The rows the box shows.
    fn list_rows(&self) -> f32 {
        let base = if self.active.is_some() { 5.0 } else { 3.0 };
        (base + self.extra_rows).max(1.0)
    }

    /// The framed list.
    fn list(
        &mut self,
        ui: &mut Ui,
        names: &[(usize, String, bool)],
        shown: &[usize],
        width: f32,
        mesh: &RawMesh,
        out: &mut Outcome,
    ) {
        let rows = self.list_rows();
        // The window: an inset box, darker than the panel, a thin outline,
        // rounded corners (Blender's Box style).
        let panel = ui.visuals().panel_fill;
        let shade = |c: u8| (f32::from(c) * 0.88) as u8;
        let inset = Color32::from_rgb(shade(panel.r()), shade(panel.g()), shade(panel.b()));
        egui::Frame::new()
            .fill(inset)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.set_width(width - 4.0);
                egui::ScrollArea::vertical()
                    .id_salt("vertex_group_list")
                    .min_scrolled_height(ROW * rows)
                    .max_height(ROW * rows)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        // Every other row a shade lighter (darker in the
                        // light theme), empty rows filling the box.
                        let stripe = if ui.visuals().dark_mode {
                            Color32::from_white_alpha(28)
                        } else {
                            Color32::from_black_alpha(16)
                        };
                        for (k, &g) in shown.iter().enumerate() {
                            self.row(ui, g, k, &names[g], mesh, out, stripe);
                        }
                        for k in shown.len()..rows.floor() as usize {
                            let w = ui.available_width();
                            let (rect, _) = ui.allocate_exact_size(vec2(w, ROW), Sense::hover());
                            if k % 2 == 1 {
                                ui.painter().rect_filled(rect, 0.0, stripe);
                            }
                        }
                    });
            });
    }

    /// One row: the icon, the name, the padlock.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        g: usize,
        k: usize,
        (_, name, locked): &(usize, String, bool),
        mesh: &RawMesh,
        out: &mut Outcome,
        stripe: Color32,
    ) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
        let active = self.active == Some(g);
        if active {
            ui.painter().rect_filled(rect, 2.0, SELECTION);
        } else if k % 2 == 1 {
            ui.painter().rect_filled(rect, 0.0, stripe);
        }
        let text_colour = if active {
            Color32::WHITE
        } else {
            ui.visuals().text_color()
        };
        let lock_rect = Rect::from_center_size(
            pos2(rect.right() - 11.0, rect.center().y),
            Vec2::splat(16.0),
        );
        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + 12.0, rect.center().y), Vec2::splat(14.0));
        vertex_group_icon(ui.painter(), icon_rect, text_colour);
        let name_rect = Rect::from_min_max(
            pos2(icon_rect.right() + 5.0, rect.top()),
            pos2(lock_rect.left() - 4.0, rect.bottom()),
        );
        if let Some((at, text, focused)) = &mut self.renaming
            && *at == g
        {
            let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let edit = ui.put(name_rect, egui::TextEdit::singleline(text));
            // Focus is taken once, when renaming starts: taken each frame,
            // it would cancel the loss of focus Enter brings.
            if !*focused {
                edit.request_focus();
                *focused = true;
            }
            if escaped {
                self.renaming = None;
            } else if edit.lost_focus() {
                let new = text.trim().to_owned();
                if !new.is_empty() && new != *name {
                    out.edit = Some(groups::rename(mesh, g, new));
                }
                self.renaming = None;
            }
        } else {
            ui.painter().with_clip_rect(name_rect).text(
                name_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(13.0),
                text_colour,
            );
        }
        let lock = ui
            .interact(
                lock_rect,
                egui::Id::new(("vertex_group_lock", g)),
                Sense::click(),
            )
            .on_hover_text("Maintain the Relative Weights for the Group");
        let lock_colour = if active {
            Color32::WHITE
        } else if *locked {
            Color32::from_gray(35)
        } else {
            Color32::from_gray(150)
        };
        padlock_icon(ui.painter(), lock_rect, *locked, lock_colour);
        if lock.clicked() {
            out.edit = Some(groups::set_locked(mesh, g, !locked));
        } else if resp.double_clicked() {
            self.renaming = Some((g, name.clone(), false));
        } else if resp.clicked() {
            self.active = Some(g);
        }
    }

    /// The list's foot: the ▸ filter triangle and the grip, then the
    /// filter's options while open.
    fn foot(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let open = self.filter_open;
            let icon = if open {
                Icon::FilterOpen
            } else {
                Icon::FilterClosed
            };
            if icon_button(ui, icon, "Show Filtering Options", true) {
                self.filter_open = !open;
            }
            let (grip_rect, grip) =
                ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::drag());
            let dots = ui.visuals().text_color().gamma_multiply(0.5);
            for k in -2..=2 {
                ui.painter().circle_filled(
                    pos2(grip_rect.center().x + 4.0 * k as f32, grip_rect.center().y),
                    1.1,
                    dots,
                );
            }
            let grip = grip.on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if grip.dragged() {
                let dy = grip.drag_delta().y / ROW;
                self.extra_rows = (self.extra_rows + dy).clamp(-4.0, 40.0);
            }
        });
        if self.filter_open {
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("Filter by Name")
                    .desired_width(ui.available_width() - 4.0),
            );
            ui.horizontal(|ui| {
                ui.toggle_value(&mut self.invert, "Invert")
                    .on_hover_text("Invert Filtering");
                ui.toggle_value(&mut self.sort_az, "A–Z")
                    .on_hover_text("Sort Items by Their Name");
                ui.toggle_value(&mut self.reverse, "Reverse")
                    .on_hover_text("Reverse the Order of Shown Items");
            });
        }
    }

    /// Runs an item of the specials menu.
    fn special(
        &mut self,
        item: Special,
        mesh: &RawMesh,
        names: &[(usize, String, bool)],
        out: &mut Outcome,
    ) {
        let active = self.active;
        let locked = active.is_some_and(|g| names[g].2);
        match item {
            Special::SortByName => {
                out.edit = Some(groups::sort_by_name(mesh));
                // The active group stays active in its new place.
                self.active = active.map(|g| sorted_place(names, g));
            }
            Special::Copy => {
                if let Some(g) = active {
                    out.edit = Some(groups::copy(mesh, g));
                    self.active = Some(names.len());
                }
            }
            Special::Mirror => {
                if let Some(g) = active {
                    out.edit = Some(groups::mirror(mesh, g));
                }
            }
            Special::RemoveFromAll => {
                if locked {
                    out.message = Some(LOCKED.into());
                } else {
                    out.edit = Some(groups::remove_from_all(mesh));
                }
            }
            Special::ClearActive => {
                if let Some(g) = active {
                    if locked {
                        out.message = Some(LOCKED.into());
                    } else {
                        out.edit = Some(groups::clear(mesh, g));
                    }
                }
            }
            Special::DeleteUnlocked => {
                out.edit = Some(groups::delete_unlocked(mesh));
                // A locked active group stays, among the locked ones.
                self.active = active
                    .filter(|&g| names[g].2)
                    .map(|g| names[..g].iter().filter(|n| n.2).count());
            }
            Special::DeleteAll => {
                let all: Vec<usize> = (0..names.len()).collect();
                out.edit = Some(groups::delete(mesh, &all));
                self.active = None;
            }
            Special::Lock(how) => out.edit = Some(groups::lock_all(mesh, how)),
        }
    }
}

/// Where group `g` lands when the groups are sorted A to Z by name (a
/// stable sort, as [`groups::sort_by_name`]).
fn sorted_place(names: &[(usize, String, bool)], g: usize) -> usize {
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|&a, &b| names[a].1.cmp(&names[b].1));
    order.iter().position(|&x| x == g).unwrap_or(g)
}

/// The specials menu's items in Blender 4.0.2's order, with its
/// separators (Copy Vertex Groups to Selected left out: SculptWerks'
/// groups belong to one object at a time). Returns the one clicked.
fn specials(ui: &mut Ui, active: bool) -> Option<Special> {
    use Special as S;
    let mut picked = None;
    let mut item = |ui: &mut Ui, label: &str, tip: &str, enabled: bool, s: S| {
        if ui
            .add_enabled(enabled, Button::new(label))
            .on_hover_text(tip)
            .clicked()
        {
            picked = Some(s);
            ui.close();
        }
    };
    item(
        ui,
        "Sort by Name",
        "Sort Vertex Groups by Name",
        true,
        S::SortByName,
    );
    ui.separator();
    item(
        ui,
        "Copy Vertex Group",
        "Make a Copy of the Active Vertex Group",
        active,
        S::Copy,
    );
    ui.separator();
    item(
        ui,
        "Mirror Vertex Group",
        "Mirror Vertex Group Weights Across X",
        active,
        S::Mirror,
    );
    ui.add_enabled(false, Button::new("Mirror Vertex Group (Topology)"))
        .on_disabled_hover_text("Not Available Yet");
    ui.separator();
    item(
        ui,
        "Remove from All Groups",
        "Remove the Selected Vertices From All Vertex Groups",
        true,
        S::RemoveFromAll,
    );
    item(
        ui,
        "Clear Active Group",
        "Remove All Vertices From the Active Vertex Group",
        active,
        S::ClearActive,
    );
    item(
        ui,
        "Delete All Unlocked Groups",
        "Delete All Unlocked Vertex Groups",
        true,
        S::DeleteUnlocked,
    );
    item(
        ui,
        "Delete All Groups",
        "Delete All Vertex Groups",
        true,
        S::DeleteAll,
    );
    ui.separator();
    item(
        ui,
        "Lock All",
        "Lock All Vertex Groups",
        true,
        S::Lock(LockAll::Lock),
    );
    item(
        ui,
        "Unlock All",
        "Unlock All Vertex Groups",
        true,
        S::Lock(LockAll::Unlock),
    );
    item(
        ui,
        "Lock Invert All",
        "Invert the Lock of All Vertex Groups",
        true,
        S::Lock(LockAll::Invert),
    );
    picked
}

/// `n` and the noun, singular or plural.
fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A weight as shown: up to three places, no trailing zeros.
fn format_weight(w: f32) -> String {
    let s = format!("{w:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Draws `icon` in `rect` in `colour`.
fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, colour: Color32) {
    let c = rect.center();
    let stroke = Stroke::new(1.6, colour);
    let tri =
        |pts: [egui::Pos2; 3]| egui::Shape::convex_polygon(pts.to_vec(), colour, Stroke::NONE);
    match icon {
        Icon::Plus => {
            painter.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], stroke);
            painter.line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], stroke);
        }
        Icon::Minus => {
            painter.line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], stroke);
        }
        Icon::Specials | Icon::Down | Icon::FilterOpen => {
            let (w, h) = if icon == Icon::FilterOpen {
                (3.5, 3.0)
            } else {
                (4.5, 4.0)
            };
            painter.add(tri([
                pos2(c.x - w, c.y - h / 2.0),
                pos2(c.x + w, c.y - h / 2.0),
                pos2(c.x, c.y + h / 2.0),
            ]));
        }
        Icon::Up => {
            painter.add(tri([
                pos2(c.x - 4.5, c.y + 2.0),
                pos2(c.x + 4.5, c.y + 2.0),
                pos2(c.x, c.y - 2.0),
            ]));
        }
        Icon::FilterClosed => {
            painter.add(tri([
                pos2(c.x - 1.5, c.y - 3.5),
                pos2(c.x - 1.5, c.y + 3.5),
                pos2(c.x + 2.0, c.y),
            ]));
        }
    }
}

/// A framed icon button the height of a list row (the filter triangle
/// unframed). Returns whether it was clicked.
fn icon_button(ui: &mut Ui, icon: Icon, tooltip: &str, enabled: bool) -> bool {
    let frameless = matches!(icon, Icon::FilterClosed | Icon::FilterOpen);
    let r = ui
        .add_enabled(
            enabled,
            Button::new("").min_size(Vec2::splat(ROW)).frame(!frameless),
        )
        .on_hover_text(tooltip);
    let colour = if enabled {
        ui.visuals().widgets.inactive.fg_stroke.color
    } else {
        ui.visuals()
            .widgets
            .noninteractive
            .fg_stroke
            .color
            .gamma_multiply(0.5)
    };
    paint_icon(ui.painter(), r.rect, icon, colour);
    r.clicked()
}

/// Blender's vertex group icon in `rect`: a small triangle of edges with a
/// point at each corner.
fn vertex_group_icon(painter: &egui::Painter, rect: Rect, colour: Color32) {
    let r = rect.shrink(2.0);
    let (a, b, c) = (
        pos2(r.left(), r.bottom()),
        pos2(r.right(), r.bottom()),
        pos2(r.center().x, r.top()),
    );
    let stroke = Stroke::new(1.0, colour.gamma_multiply(0.7));
    painter.line_segment([a, b], stroke);
    painter.line_segment([b, c], stroke);
    painter.line_segment([c, a], stroke);
    for p in [a, b, c] {
        painter.rect_filled(Rect::from_center_size(p, vec2(3.0, 3.0)), 0.0, colour);
    }
}

/// A padlock drawn in `rect`: shut when `locked`, the shackle lifted when
/// not.
fn padlock_icon(painter: &egui::Painter, rect: Rect, locked: bool, colour: Color32) {
    let c = rect.center();
    let body = Rect::from_center_size(pos2(c.x, c.y + 2.5), vec2(9.0, 6.5));
    painter.rect_filled(body, 1.0, colour);
    let lift = if locked { 0.0 } else { 2.5 };
    let shackle: Vec<egui::Pos2> = (0..=12)
        .map(|i| {
            let a = std::f32::consts::PI * i as f32 / 12.0;
            pos2(c.x - 3.0 * a.cos(), body.top() - lift - 3.5 * a.sin())
        })
        .collect();
    let stroke = Stroke::new(1.5, colour);
    painter.add(egui::Shape::line(shackle, stroke));
    let foot = |x: f32| [pos2(x, body.top() - lift), pos2(x, body.top())];
    painter.line_segment(foot(c.x + 3.0), stroke);
    if locked {
        painter.line_segment(foot(c.x - 3.0), stroke);
    }
}

/// A weight from where the pointer is along the slider: 0 to 1 in steps of
/// 0.001, as the value shows.
fn slider_weight(x: f32, rect: Rect) -> f32 {
    let w = ((x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
    (w * 1000.0).round() / 1000.0
}

/// A typed weight: a number (a comma taken as the point), clamped to 0–1;
/// `None` for anything else.
fn typed_weight(text: &str) -> Option<f32> {
    text.trim()
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|w| w.is_finite())
        .map(|w| w.clamp(0.0, 1.0))
}

/// Blender's Weight slider: the full width, "Weight" at the left and the
/// value at the right, filled to the weight. A drag or a click sets the
/// weight by where the pointer is; a double-click types it (Enter applies,
/// Esc cancels). Returns a new weight when one is set.
fn weight_slider(ui: &mut Ui, weight: f32) -> Option<f32> {
    let typing_key = egui::Id::new("vertex_group_weight_typing");
    let size = vec2(ui.available_width(), ROW);
    let typing: Option<String> = ui.data_mut(|d| d.get_temp(typing_key));
    if let Some(mut text) = typing {
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let edit = ui.add_sized(size, egui::TextEdit::singleline(&mut text));
        edit.request_focus();
        if edit.lost_focus() || escaped {
            ui.data_mut(|d| d.remove::<String>(typing_key));
            if !escaped {
                return typed_weight(&text);
            }
        } else {
            ui.data_mut(|d| d.insert_temp(typing_key, text));
        }
        return None;
    }
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let response = response.on_hover_text("Weight to Assign in Vertex Groups");
    let visuals = ui.style().interact(&response);
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, visuals.bg_fill);
    let filled = Rect::from_min_max(
        rect.min,
        pos2(
            rect.left() + rect.width() * weight.clamp(0.0, 1.0),
            rect.bottom(),
        ),
    );
    painter.rect_filled(filled, 4.0, SELECTION.gamma_multiply(0.55));
    painter.rect_stroke(rect, 4.0, visuals.bg_stroke, egui::StrokeKind::Inside);
    let text = ui.visuals().text_color();
    let font = egui::FontId::proportional(13.0);
    painter.text(
        rect.left_center() + vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        "Weight",
        font.clone(),
        text,
    );
    painter.text(
        rect.right_center() - vec2(8.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        format!("{weight:.3}"),
        font,
        text,
    );
    if response.double_clicked() {
        ui.data_mut(|d| d.insert_temp(typing_key, format!("{weight:.3}")));
        return None;
    }
    if (response.dragged() || response.clicked())
        && let Some(p) = response.interact_pointer_pos()
    {
        return Some(slider_weight(p.x, rect));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle() -> RawMesh {
        let mut m = RawMesh::new("tri");
        for p in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            m.add_vertex(p);
        }
        m.add_face(&[0, 1, 2]);
        m
    }

    #[test]
    fn the_hints_follow_the_procedure() {
        let mut m = triangle();
        let mut p = VGroupPanel::default();
        p.fit(&m);
        assert_eq!(p.hint(&m), "Add a Group With +");
        m.insert_vertex_group(0, "Group".into());
        p.fit(&m);
        assert_eq!(p.active, None, "no group is made active by itself");
        assert_eq!(p.hint(&m), "Click a Group to Make It Active");
        p.active = Some(0);
        assert_eq!(p.hint(&m), "Select Points, Then Assign");
        m.set_point_selected(1, true);
        assert_eq!(p.hint(&m), "Assign at the Weight, or Remove");
        m.set_vertex_group_locked(0, true);
        assert_eq!(p.hint(&m), LOCKED);
    }

    #[test]
    fn the_slider_sets_weights_in_thousandths() {
        let r = Rect::from_min_size(pos2(10.0, 0.0), vec2(200.0, ROW));
        assert_eq!(slider_weight(10.0, r), 0.0);
        assert_eq!(slider_weight(210.0, r), 1.0);
        assert_eq!(slider_weight(400.0, r), 1.0);
        assert_eq!(slider_weight(0.0, r), 0.0);
        assert_eq!(slider_weight(10.0 + 200.0 * 0.12345, r), 0.123);
    }

    #[test]
    fn a_typed_weight_is_a_number_from_0_to_1() {
        assert_eq!(typed_weight(" 0.25 "), Some(0.25));
        assert_eq!(typed_weight("0,5"), Some(0.5));
        assert_eq!(typed_weight("3"), Some(1.0));
        assert_eq!(typed_weight("-1"), Some(0.0));
        assert_eq!(typed_weight("half"), None);
        assert_eq!(typed_weight("NaN"), None);
    }

    #[test]
    fn the_filter_options_order_the_list() {
        let names: Vec<(usize, String, bool)> = ["b", "Rim", "a"]
            .iter()
            .enumerate()
            .map(|(i, n)| (i, n.to_string(), false))
            .collect();
        let mut p = VGroupPanel::default();
        assert_eq!(p.shown(&names), [0, 1, 2]);
        p.sort_az = true;
        assert_eq!(p.shown(&names), [1, 2, 0]);
        p.reverse = true;
        assert_eq!(p.shown(&names), [0, 2, 1]);
        p.filter = "r".into();
        p.sort_az = false;
        p.reverse = false;
        assert_eq!(p.shown(&names), [1]);
        p.invert = true;
        assert_eq!(p.shown(&names), [0, 2]);
    }

    #[test]
    fn the_active_group_follows_sort_and_deletes() {
        let mut m = triangle();
        for n in ["c", "a", "b"] {
            m.insert_vertex_group(usize::MAX, n.into());
        }
        m.set_vertex_group_locked(2, true);
        let names: Vec<(usize, String, bool)> = m
            .vertex_groups()
            .iter()
            .enumerate()
            .map(|(i, g)| (i, g.name.clone(), g.locked))
            .collect();
        let mut p = VGroupPanel {
            active: Some(0),
            ..Default::default()
        };
        let mut out = Outcome::default();
        p.special(Special::SortByName, &m, &names, &mut out);
        assert_eq!(p.active, Some(2), "c sorts last and stays active");
        // Delete All Unlocked keeps the locked active group, now first.
        p.active = Some(2);
        p.special(Special::DeleteUnlocked, &m, &names, &mut out);
        assert_eq!(p.active, Some(0));
        p.active = Some(1);
        p.special(Special::DeleteUnlocked, &m, &names, &mut out);
        assert_eq!(p.active, None);
    }

    #[test]
    fn a_locked_active_group_refuses_clear_and_remove_from_all() {
        let mut m = triangle();
        m.insert_vertex_group(0, "Rim".into());
        m.set_vertex_group_locked(0, true);
        let names = vec![(0, "Rim".to_string(), true)];
        let mut p = VGroupPanel {
            active: Some(0),
            ..Default::default()
        };
        for s in [Special::ClearActive, Special::RemoveFromAll] {
            let mut out = Outcome::default();
            p.special(s, &m, &names, &mut out);
            assert!(out.edit.is_none());
            assert_eq!(out.message.as_deref(), Some(LOCKED));
        }
    }

    #[test]
    fn weights_show_as_blender_counts_them() {
        assert_eq!(format_weight(1.0), "1");
        assert_eq!(format_weight(0.5), "0.5");
        assert_eq!(format_weight(0.125), "0.125");
        assert_eq!(counted(1, "Vertex", "Vertices"), "1 Vertex");
        assert_eq!(counted(4, "Vertex", "Vertices"), "4 Vertices");
    }
}
