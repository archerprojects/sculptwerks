//! SculptWerks — the Modifiers tab | v0.0.55 | Sunday 20 December 2026
//!
//! The active object's modifier stack (production notes §4.4, M10;
//! Overwatch, Tuesday 1 December 2026):
//!
//! * **The stack window** ([`StackPanel`]), at the top of the Modifiers
//!   tab as the Vertex Groups tab's list: a framed inset list, rows 20 px,
//!   striped, the picked row in the selection colour; each row the name
//!   (a double-click renames) and its canvas, export and edit cage
//!   toggles. A row dragged up or down moves the modifier (▲ ▼ too).
//!   Below: Apply (the picked modifier), Apply All, Copy To… and −. The
//!   tab's buttons below add modifiers; those not built yet stay greyed.
//! * **Operation Inputs** hold the picked modifier's values, typed
//!   ([`inputs`]), its limit (a vertex group or the sculpt mask, Invert)
//!   included. A centre takes From 3D Cursor and From Origin.
//! * **The evaluator** ([`Evaluator`]) works each object's stack out on a
//!   worker whenever the object or its stack changes, and while it is
//!   sculpted, the newest result kept; a new result is handed to the
//!   canvas as it arrives. With the edit cage on, the active object's cage
//!   comes with it. A Boolean's result depends on its cutters too: a
//!   change to a cutter, or a stroke on one, works the stack out again,
//!   the stroke's cutter live (0.0.40). So do Shrinkwrap's and Surface
//!   Deform's targets and Surface Array's source (0.0.41).
//! * **Handles** (0.0.42): Curve's points, Lattice's cage and Hook's two
//!   points show on the canvas while the modifier is picked; the picked
//!   handle's place is typed here too, or taken from the 3D cursor.
//! * **Cutters** are other objects, checked in the Boolean's Operation
//!   Inputs by name (Overwatch, Wednesday 2 December 2026); the canvas
//!   draws them as wire ([`cutter_names`]).

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use egui::{Button, Color32, Rect, Sense, Ui, pos2, vec2};
use werks_mesh::modifier::{
    Axis, BooleanOperation, CastShape, DeformMode, Direction, Falloff, LatticeBlend, Limit,
    Mapping, Modifier, NormalEditMode, Placement, Rest, SmoothMethod, Texture, Values, WeightBy,
    WrapMode,
};
use werks_mesh::raw::RawMesh;
use werks_mesh::scene::Scene;
use werks_modifier::stack::{self, Purpose};

use crate::canvas::Canvas;

/// A row of the stack window.
const ROW: f32 = 20.0;
/// The picked row's fill (the vertex group list's).
const SELECTION: Color32 = Color32::from_rgb(52, 112, 222);

/// Which of a modifier's toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    /// Shown on the canvas.
    Canvas,
    /// Taken by Export.
    Export,
    /// Shown while editing.
    Cage,
}

/// A change the stack window asks for.
#[derive(Debug, Clone, PartialEq)]
pub enum StackChange {
    /// Renamed.
    Rename(usize, String),
    /// A toggle flipped.
    Toggle(usize, Toggle),
    /// Moved from one place to another.
    Move(usize, usize),
    /// Removed.
    Remove(usize),
    /// Applied into the object's mesh.
    Apply(usize),
    /// Every modifier applied.
    ApplyAll,
    /// Copy To… opened.
    CopyTo,
}

/// The stack window's own state.
#[derive(Debug, Default)]
pub struct StackPanel {
    /// The picked modifier, by place in the stack.
    pub picked: Option<usize>,
    /// The modifier being renamed, the name typed, and whether focus was
    /// taken.
    renaming: Option<(usize, String, bool)>,
    /// A row being dragged, from its place.
    dragging: Option<usize>,
    /// Copy To…'s window is open, and the objects checked.
    pub copy_open: bool,
    /// The objects checked in Copy To…, by place.
    pub copy_to: BTreeSet<usize>,
}

impl StackPanel {
    /// Forgets the pick (another object became active).
    pub fn reset(&mut self) {
        self.picked = None;
        self.renaming = None;
        self.dragging = None;
        self.copy_open = false;
        self.copy_to.clear();
    }

    /// Keeps the pick within a stack of `len`.
    pub fn fit(&mut self, len: usize) {
        if self.picked.is_some_and(|p| p >= len) {
            self.picked = len.checked_sub(1);
        }
    }

    /// The hint for the bottom line.
    pub fn hint(&self, len: usize) -> &'static str {
        match (len, self.picked) {
            (0, _) => "Add A Modifier From The Buttons Below",
            (_, None) => "Click A Modifier To Set Its Values",
            _ => "Drag A Modifier To Reorder; Its Values Are In Operation Inputs",
        }
    }

    /// The window for `stack`; returns a change asked for.
    pub fn show(&mut self, ui: &mut Ui, stack: &[Modifier]) -> Option<StackChange> {
        self.fit(stack.len());
        let mut out = None;
        let rows = (stack.len() as f32 + 1.0).clamp(4.0, 10.0);
        let panel = ui.visuals().panel_fill;
        let shade = |c: u8| (f32::from(c) * 0.88) as u8;
        let inset = Color32::from_rgb(shade(panel.r()), shade(panel.g()), shade(panel.b()));
        let width = ui.available_width();
        egui::Frame::new()
            .fill(inset)
            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.set_width(width - 4.0);
                egui::ScrollArea::vertical()
                    .id_salt("modifier_stack")
                    .min_scrolled_height(ROW * rows)
                    .max_height(ROW * rows)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let stripe = if ui.visuals().dark_mode {
                            Color32::from_white_alpha(28)
                        } else {
                            Color32::from_black_alpha(16)
                        };
                        let mut rects = Vec::new();
                        for (k, m) in stack.iter().enumerate() {
                            let rect = self.row(ui, k, m, stripe, &mut out);
                            rects.push(rect);
                        }
                        for k in stack.len()..rows.floor() as usize {
                            let w = ui.available_width();
                            let (rect, _) = ui.allocate_exact_size(vec2(w, ROW), Sense::hover());
                            if k % 2 == 1 {
                                ui.painter().rect_filled(rect, 0.0, stripe);
                            }
                        }
                        // A dragged row: a line where it would go; dropped,
                        // it moves there.
                        if let Some(from) = self.dragging {
                            let y = ui.input(|i| i.pointer.interact_pos()).map(|p| p.y);
                            let to = y.map(|y| {
                                rects
                                    .iter()
                                    .position(|r| y < r.center().y)
                                    .unwrap_or(rects.len())
                            });
                            if let Some(to) = to
                                && let Some(r) = rects.get(to.min(rects.len().saturating_sub(1)))
                            {
                                let line_y = if to < rects.len() {
                                    r.top()
                                } else {
                                    r.bottom()
                                };
                                ui.painter().hline(
                                    r.x_range(),
                                    line_y,
                                    egui::Stroke::new(2.0, SELECTION),
                                );
                            }
                            if ui.input(|i| i.pointer.any_released()) {
                                self.dragging = None;
                                if let Some(to) = to {
                                    let to = if to > from { to - 1 } else { to };
                                    if to != from {
                                        out = Some(StackChange::Move(from, to));
                                        self.picked = Some(to);
                                    }
                                }
                            }
                        }
                    });
            });
        let picked = self.picked;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if ui
                .add_enabled(picked.is_some(), Button::new("Apply"))
                .on_hover_text("Applies The Picked Modifier Into The Object's Mesh")
                .clicked()
                && let Some(k) = picked
            {
                out = Some(StackChange::Apply(k));
            }
            if ui
                .add_enabled(!stack.is_empty(), Button::new("Apply All"))
                .on_hover_text("Applies The Stack Into The Object's Mesh")
                .clicked()
            {
                out = Some(StackChange::ApplyAll);
            }
            if ui
                .add_enabled(picked.is_some(), Button::new("Copy To…"))
                .on_hover_text("Copies The Picked Modifier To Other Objects")
                .clicked()
            {
                out = Some(StackChange::CopyTo);
            }
            let up = picked.is_some_and(|k| k > 0);
            let down = picked.is_some_and(|k| k + 1 < stack.len());
            if arrow_button(ui, up, true, "Move Up")
                && let Some(k) = picked
            {
                out = Some(StackChange::Move(k, k - 1));
                self.picked = Some(k - 1);
            }
            if arrow_button(ui, down, false, "Move Down")
                && let Some(k) = picked
            {
                out = Some(StackChange::Move(k, k + 1));
                self.picked = Some(k + 1);
            }
            if ui
                .add_enabled(picked.is_some(), Button::new("−").min_size(vec2(ROW, ROW)))
                .on_hover_text("Remove The Picked Modifier")
                .clicked()
                && let Some(k) = picked
            {
                out = Some(StackChange::Remove(k));
            }
        });
        out
    }

    /// One row: the name, then the canvas, export and cage toggles.
    fn row(
        &mut self,
        ui: &mut Ui,
        k: usize,
        m: &Modifier,
        stripe: Color32,
        out: &mut Option<StackChange>,
    ) -> Rect {
        let (rect, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click_and_drag());
        let picked = self.picked == Some(k);
        if picked {
            ui.painter().rect_filled(rect, 2.0, SELECTION);
        } else if k % 2 == 1 {
            ui.painter().rect_filled(rect, 0.0, stripe);
        }
        let text = if picked {
            Color32::WHITE
        } else {
            ui.visuals().text_color()
        };
        let toggles = [
            (Toggle::Canvas, m.canvas, "Shown On The Canvas"),
            (Toggle::Export, m.export, "Taken By Export"),
            (
                Toggle::Cage,
                m.cage,
                "Shown While Editing (Select Tools, Weights), Where It Only Moves Points",
            ),
        ];
        let mut right = rect.right() - 2.0;
        for (i, (which, on, tip)) in toggles.iter().enumerate().rev() {
            let r = Rect::from_center_size(pos2(right - 9.0, rect.center().y), vec2(16.0, 16.0));
            right -= 19.0;
            let t = ui
                .interact(r, egui::Id::new(("modifier_toggle", k, i)), Sense::click())
                .on_hover_text(*tip);
            let colour = if *on { text } else { text.gamma_multiply(0.3) };
            paint_toggle(ui.painter(), r, *which, colour);
            if t.clicked() {
                *out = Some(StackChange::Toggle(k, *which));
            }
        }
        let name_rect = Rect::from_min_max(
            pos2(rect.left() + 6.0, rect.top()),
            pos2(right - 2.0, rect.bottom()),
        );
        if let Some((at, typed, focused)) = &mut self.renaming
            && *at == k
        {
            let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
            let edit = ui.put(name_rect, egui::TextEdit::singleline(typed));
            if !*focused {
                edit.request_focus();
                *focused = true;
            }
            if escaped {
                self.renaming = None;
            } else if edit.lost_focus() {
                let new = typed.trim().to_owned();
                if !new.is_empty() && new != m.name {
                    *out = Some(StackChange::Rename(k, new));
                }
                self.renaming = None;
            }
        } else {
            let colour = if m.canvas {
                text
            } else {
                text.gamma_multiply(0.55)
            };
            ui.painter().with_clip_rect(name_rect).text(
                name_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                &m.name,
                egui::FontId::proportional(13.0),
                colour,
            );
        }
        if resp.double_clicked() {
            self.renaming = Some((k, m.name.clone(), false));
        } else if resp.clicked() {
            self.picked = Some(k);
        }
        if resp.drag_started() {
            self.dragging = Some(k);
            self.picked = Some(k);
        }
        rect
    }
}

/// A button a row high with a painted triangle, up or down; returns
/// whether it was clicked.
fn arrow_button(ui: &mut Ui, enabled: bool, up: bool, tip: &str) -> bool {
    let r = ui
        .add_enabled(enabled, Button::new("").min_size(vec2(ROW, ROW)))
        .on_hover_text(tip);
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
    let c = r.rect.center();
    let (h, w) = (3.5, 4.5);
    let points = if up {
        vec![
            pos2(c.x, c.y - h),
            pos2(c.x + w, c.y + h),
            pos2(c.x - w, c.y + h),
        ]
    } else {
        vec![
            pos2(c.x - w, c.y - h),
            pos2(c.x + w, c.y - h),
            pos2(c.x, c.y + h),
        ]
    };
    ui.painter().add(egui::Shape::convex_polygon(
        points,
        colour,
        egui::Stroke::NONE,
    ));
    r.clicked()
}

/// Paints a toggle's icon in `rect`: a screen (canvas), an arrow out of a
/// tray (export), a triangle of points (edit cage).
fn paint_toggle(p: &egui::Painter, rect: Rect, which: Toggle, colour: Color32) {
    let s = egui::Stroke::new(1.4, colour);
    let r = rect.shrink(2.0);
    match which {
        Toggle::Canvas => {
            let screen = Rect::from_min_max(r.min, pos2(r.max.x, r.max.y - 3.0));
            p.rect_stroke(screen, 1.0, s, egui::StrokeKind::Inside);
            p.line_segment(
                [
                    pos2(r.center().x - 3.0, r.max.y),
                    pos2(r.center().x + 3.0, r.max.y),
                ],
                s,
            );
        }
        Toggle::Export => {
            p.line_segment(
                [pos2(r.min.x, r.center().y + 2.0), pos2(r.min.x, r.max.y)],
                s,
            );
            p.line_segment([pos2(r.min.x, r.max.y), pos2(r.max.x, r.max.y)], s);
            p.line_segment(
                [pos2(r.max.x, r.max.y), pos2(r.max.x, r.center().y + 2.0)],
                s,
            );
            let c = r.center().x;
            p.line_segment([pos2(c, r.max.y - 3.0), pos2(c, r.min.y)], s);
            p.line_segment([pos2(c - 3.0, r.min.y + 3.0), pos2(c, r.min.y)], s);
            p.line_segment([pos2(c + 3.0, r.min.y + 3.0), pos2(c, r.min.y)], s);
        }
        Toggle::Cage => {
            let a = pos2(r.center().x, r.min.y + 1.0);
            let b = pos2(r.min.x + 1.0, r.max.y - 1.0);
            let c = pos2(r.max.x - 1.0, r.max.y - 1.0);
            p.line_segment([a, b], s);
            p.line_segment([b, c], s);
            p.line_segment([c, a], s);
            for q in [a, b, c] {
                p.circle_filled(q, 1.8, colour);
            }
        }
    }
}

/// What a modifier's inputs know besides the modifier.
pub struct InputsContext<'a> {
    /// The 3D cursor, mm.
    pub cursor: [f64; 3],
    /// The object's origin, mm.
    pub origin: [f64; 3],
    /// The object's vertex groups' names.
    pub groups: &'a [String],
    /// The other objects' names, for a Boolean's cutters (0.0.40).
    pub others: &'a [String],
    /// The handle picked on the canvas (0.0.42).
    pub handle: Option<usize>,
    /// The object's box, mm, for Fit and Reset (0.0.42).
    pub bounds: Option<([f64; 3], [f64; 3])>,
}

/// What the inputs asked for besides changed values.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct InputsOutcome {
    /// A value changed.
    pub changed: bool,
    /// Corrective Smooth's Bind was pressed.
    pub bind: bool,
    /// Displace's Choose… was pressed.
    pub choose_image: bool,
}

/// A typed millimetre value.
fn mm(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    tip: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(v)
                .range(range)
                .speed(0.05)
                .max_decimals(4)
                .suffix(" mm"),
        )
        .on_hover_text(tip)
        .changed()
    })
    .inner
}

/// A typed plain value.
fn number(
    ui: &mut Ui,
    label: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    suffix: &str,
    tip: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(v)
                .range(range)
                .speed(0.01)
                .max_decimals(4)
                .suffix(suffix),
        )
        .on_hover_text(tip)
        .changed()
    })
    .inner
}

/// A typed count.
fn count(
    ui: &mut Ui,
    label: &str,
    v: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    tip: &str,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(v).range(range).speed(0.1))
            .on_hover_text(tip)
            .changed()
    })
    .inner
}

/// Three typed values, X Y Z; the unit is in the label, to keep the row
/// within the box.
fn xyz(ui: &mut Ui, label: &str, v: &mut [f64; 3], tip: &str) -> bool {
    let mut changed = false;
    ui.label(label);
    ui.horizontal(|ui| {
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            ui.label(*name);
            changed |= ui
                .add(egui::DragValue::new(&mut v[k]).speed(0.05).max_decimals(4))
                .on_hover_text(tip)
                .changed();
        }
    });
    changed
}

/// Three switches, X Y Z.
fn axes(ui: &mut Ui, label: &str, v: &mut [bool; 3]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
            changed |= ui.toggle_value(&mut v[k], *name).changed();
        }
    });
    changed
}

/// One axis.
fn axis(ui: &mut Ui, label: &str, v: &mut Axis) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        for a in Axis::ALL {
            changed |= ui.selectable_value(v, a, a.name()).changed();
        }
    });
    changed
}

/// A centre, typed, From 3D Cursor or From Origin.
fn centre(ui: &mut Ui, label: &str, v: &mut [f64; 3], ctx: &InputsContext) -> bool {
    let mut changed = xyz(ui, &format!("{label} (mm)"), v, "Typed, mm");
    ui.horizontal(|ui| {
        if ui.button("From 3D Cursor").clicked() {
            *v = ctx.cursor;
            changed = true;
        }
        if ui.button("From Origin").clicked() {
            *v = ctx.origin;
            changed = true;
        }
    });
    changed
}

/// A choice among named values.
fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    label: &str,
    id: &str,
    v: &mut T,
    all: &[T],
    name: impl Fn(T) -> &'static str,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id)
            .selected_text(name(*v))
            .show_ui(ui, |ui| {
                for &x in all {
                    changed |= ui.selectable_value(v, x, name(x)).changed();
                }
            });
    });
    changed
}

/// One other object picked by name, for a target or a source; a name not
/// in the scene is shown so.
fn object_choice(ui: &mut Ui, label: &str, id: &str, v: &mut String, others: &[String]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let shown = if v.is_empty() {
            "None".to_owned()
        } else if others.contains(v) {
            v.clone()
        } else {
            format!("{v} (Not In The Scene)")
        };
        egui::ComboBox::from_id_salt(id)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui.selectable_label(v.is_empty(), "None").clicked() {
                    v.clear();
                    changed = true;
                }
                for name in others {
                    if ui.selectable_label(v == name, name.as_str()).clicked() {
                        *v = name.clone();
                        changed = true;
                    }
                }
            });
    });
    changed
}

/// The picked modifier's values in Operation Inputs.
pub fn inputs(ui: &mut Ui, m: &mut Modifier, ctx: &InputsContext) -> InputsOutcome {
    let mut out = InputsOutcome::default();
    ui.separator();
    ui.strong(&m.name);
    let c = &mut out.changed;
    match &mut m.values {
        Values::Mirror(v) => {
            *c |= axes(ui, "Axis", &mut v.axes);
            *c |= axes(ui, "Bisect", &mut v.bisect);
            *c |= axes(ui, "Flip", &mut v.flip);
            *c |= ui
                .checkbox(&mut v.merge, "Merge")
                .on_hover_text("Points Of The Halves Within The Distance Join")
                .changed();
            if v.merge {
                *c |= mm(
                    ui,
                    "Distance",
                    &mut v.merge_distance,
                    0.0..=100.0,
                    "The Merge Distance",
                );
            }
            ui.weak("Mirrored About The Object's Origin");
        }
        Values::Array(v) => {
            *c |= count(
                ui,
                "Count",
                &mut v.count,
                1..=10_000,
                "Copies, The Original Included",
            );
            *c |= ui.checkbox(&mut v.relative, "Relative Offset").changed();
            if v.relative {
                *c |= xyz(
                    ui,
                    "Share Of The Size",
                    &mut v.relative_offset,
                    "Each Copy Moved By This Share Of The Mesh's Size",
                );
            }
            *c |= ui.checkbox(&mut v.constant, "Constant Offset").changed();
            if v.constant {
                *c |= xyz(
                    ui,
                    "Distance (mm)",
                    &mut v.constant_offset,
                    "Each Copy Moved By This, mm",
                );
            }
            *c |= ui.checkbox(&mut v.radial, "Radial").changed();
            if v.radial {
                *c |= axis(ui, "Axis", &mut v.radial_axis);
                *c |= number(
                    ui,
                    "Angle",
                    &mut v.radial_angle,
                    -3600.0..=3600.0,
                    "°",
                    "The Angle The Copies Span; 360 Spaces Them Evenly Round",
                );
                *c |= centre(ui, "Centre", &mut v.centre, ctx);
            }
            *c |= ui.checkbox(&mut v.merge, "Merge").changed();
            if v.merge {
                *c |= mm(
                    ui,
                    "Distance",
                    &mut v.merge_distance,
                    0.0..=100.0,
                    "The Merge Distance",
                );
            }
        }
        Values::Screw(v) => {
            *c |= number(
                ui,
                "Angle",
                &mut v.angle,
                -3600.0..=3600.0,
                "°",
                "The Turn Of One Iteration",
            );
            *c |= mm(
                ui,
                "Screw",
                &mut v.screw,
                -10_000.0..=10_000.0,
                "The Rise Along The Axis In One Iteration",
            );
            *c |= axis(ui, "Axis", &mut v.axis);
            *c |= count(
                ui,
                "Steps",
                &mut v.steps,
                1..=1024,
                "Steps In One Iteration",
            );
            *c |= count(ui, "Iterations", &mut v.iterations, 1..=1000, "Iterations");
            *c |= centre(ui, "Centre", &mut v.centre, ctx);
            ui.weak("Sweeps The Mesh's Open Edges");
        }
        Values::SimpleDeform(v) => {
            *c |= choice(
                ui,
                "Mode",
                "deform_mode",
                &mut v.mode,
                &DeformMode::ALL,
                DeformMode::name,
            );
            if v.mode.takes_angle() {
                *c |= number(
                    ui,
                    "Angle",
                    &mut v.angle,
                    -3600.0..=3600.0,
                    "°",
                    "Over The Limits",
                );
            } else {
                *c |= number(
                    ui,
                    "Factor",
                    &mut v.factor,
                    -10.0..=10.0,
                    "",
                    "Over The Limits",
                );
            }
            *c |= axis(ui, "Axis", &mut v.axis);
            ui.horizontal(|ui| {
                ui.label("Limits");
                *c |= ui
                    .add(
                        egui::DragValue::new(&mut v.limits[0])
                            .range(0.0..=1.0)
                            .speed(0.005),
                    )
                    .changed();
                *c |= ui
                    .add(
                        egui::DragValue::new(&mut v.limits[1])
                            .range(0.0..=1.0)
                            .speed(0.005),
                    )
                    .changed();
            });
            *c |= centre(ui, "Centre", &mut v.centre, ctx);
        }
        Values::Displace(v) => {
            *c |= choice(
                ui,
                "Texture",
                "displace_texture",
                &mut v.texture,
                &Texture::ALL,
                Texture::name,
            );
            if v.texture == Texture::Image {
                ui.horizontal(|ui| {
                    ui.label("Image");
                    *c |= ui
                        .add(egui::TextEdit::singleline(&mut v.image).desired_width(120.0))
                        .on_hover_text("A Greyscale PNG")
                        .lost_focus();
                    if ui.button("Choose…").clicked() {
                        out.choose_image = true;
                    }
                });
            }
            if matches!(v.texture, Texture::Image | Texture::Rings) {
                *c |= choice(
                    ui,
                    "Mapping",
                    "displace_mapping",
                    &mut v.mapping,
                    &Mapping::ALL,
                    Mapping::name,
                );
            }
            *c |= mm(
                ui,
                "Size",
                &mut v.size,
                0.001..=100_000.0,
                "One Tile Of The Image, Or The Texture's Scale",
            );
            *c |= xyz(
                ui,
                "Offset (mm)",
                &mut v.offset,
                "The Texture Moved By This",
            );
            *c |= mm(
                ui,
                "Strength",
                &mut v.strength,
                -1000.0..=1000.0,
                "The Push At A Texture Value Of 1",
            );
            *c |= number(
                ui,
                "Midlevel",
                &mut v.midlevel,
                0.0..=1.0,
                "",
                "The Texture Value That Does Not Move A Point",
            );
            *c |= choice(
                ui,
                "Direction",
                "displace_direction",
                &mut v.direction,
                &Direction::ALL,
                Direction::name,
            );
            if v.direction == Direction::Custom {
                *c |= xyz(ui, "Along", &mut v.custom, "The Direction");
            }
            *c |= mm(
                ui,
                "Refine To",
                &mut v.refine_to,
                0.0..=1000.0,
                "Edges Longer Than This Are Split First, So The Texture Has Points To Move; 0 Off",
            );
        }
        Values::Cast(v) => {
            *c |= choice(
                ui,
                "Shape",
                "cast_shape",
                &mut v.shape,
                &CastShape::ALL,
                CastShape::name,
            );
            *c |= number(
                ui,
                "Factor",
                &mut v.factor,
                -10.0..=10.0,
                "",
                "0 Leaves It, 1 Lies On The Shape",
            );
            if v.shape == CastShape::Cuboid {
                *c |= mm(
                    ui,
                    "Size",
                    &mut v.size,
                    0.0..=100_000.0,
                    "The Cube's Half Size; 0 The Points' Mean Distance",
                );
            } else {
                *c |= mm(
                    ui,
                    "Radius",
                    &mut v.radius,
                    0.0..=100_000.0,
                    "0 The Points' Mean Distance",
                );
            }
            *c |= axes(ui, "Axes", &mut v.axes);
            *c |= centre(ui, "Centre", &mut v.centre, ctx);
        }
        Values::Warp(v) => {
            *c |= centre(ui, "From", &mut v.from, ctx);
            *c |= centre(ui, "To", &mut v.to, ctx);
            *c |= mm(
                ui,
                "Radius",
                &mut v.radius,
                0.0..=100_000.0,
                "How Far Round From The Pull Reaches",
            );
            *c |= choice(
                ui,
                "Falloff",
                "warp_falloff",
                &mut v.falloff,
                &Falloff::ALL,
                Falloff::name,
            );
            *c |= number(
                ui,
                "Strength",
                &mut v.strength,
                -10.0..=10.0,
                "",
                "The Pull's Strength",
            );
        }
        Values::Smooth(v) => {
            *c |= choice(
                ui,
                "Method",
                "smooth_method",
                &mut v.method,
                &SmoothMethod::ALL,
                SmoothMethod::name,
            );
            *c |= number(
                ui,
                "Factor",
                &mut v.factor,
                0.0..=1.0,
                "",
                "How Much Of The Smoothed Move Is Taken",
            );
            let steps = if v.method == SmoothMethod::Denoise {
                "Rounds"
            } else {
                "Steps"
            };
            *c |= count(ui, steps, &mut v.steps, 0..=1000, "");
            match v.method {
                SmoothMethod::Taubin => {
                    *c |= number(ui, "λ", &mut v.lambda, 0.0..=1.0, "", "The Forward Factor");
                    *c |= number(
                        ui,
                        "μ",
                        &mut v.mu,
                        -1.0..=0.0,
                        "",
                        "The Backward Factor, Below −λ",
                    );
                }
                SmoothMethod::Hc => {
                    *c |= number(ui, "β", &mut v.beta, 0.0..=1.0, "", "The Push Back's Share");
                }
                SmoothMethod::Denoise => {
                    *c |= number(
                        ui,
                        "Feature Angle",
                        &mut v.feature_angle,
                        0.0..=180.0,
                        "°",
                        "Faces Further Apart Keep Their Edge",
                    );
                }
                SmoothMethod::Laplacian => {}
            }
            *c |= ui.checkbox(&mut v.keep_boundary, "Keep Boundary").changed();
        }
        Values::LaplacianSmooth(v) => {
            *c |= count(ui, "Steps", &mut v.steps, 0..=1000, "");
            *c |= number(ui, "λ", &mut v.lambda, 0.0..=1.0, "", "The Forward Factor");
            *c |= number(
                ui,
                "μ",
                &mut v.mu,
                -1.0..=0.0,
                "",
                "The Backward Factor, Below −λ",
            );
            *c |= number(
                ui,
                "Factor",
                &mut v.factor,
                0.0..=1.0,
                "",
                "How Much Of The Smoothed Move Is Taken",
            );
            *c |= ui.checkbox(&mut v.keep_boundary, "Keep Boundary").changed();
        }
        Values::Boolean(v) => {
            ui.horizontal(|ui| {
                for o in BooleanOperation::ALL {
                    *c |= ui.selectable_value(&mut v.operation, o, o.name()).changed();
                }
            });
            ui.label("Cutters");
            if ctx.others.is_empty() {
                ui.weak("No Other Object To Cut With");
            }
            for name in ctx.others {
                let mut on = v.cutters.contains(name);
                if ui.checkbox(&mut on, name.as_str()).changed() {
                    if on {
                        v.cutters.push(name.clone());
                    } else {
                        v.cutters.retain(|x| x != name);
                    }
                    *c = true;
                }
            }
            // A cutter named but gone (combined into another object).
            for name in v.cutters.clone() {
                if !ctx.others.contains(&name) {
                    ui.horizontal(|ui| {
                        ui.weak(format!("{name}: Not In The Scene"));
                        if ui.small_button("Drop").clicked() {
                            v.cutters.retain(|x| x != &name);
                            *c = true;
                        }
                    });
                }
            }
            ui.weak("Cutters Are Drawn As Wire; Each Cuts With Its Own Mesh");
        }
        Values::Shrinkwrap(v) => {
            *c |= object_choice(ui, "Target", "wrap_target", &mut v.target, ctx.others);
            *c |= choice(
                ui,
                "Mode",
                "wrap_mode",
                &mut v.mode,
                &WrapMode::ALL,
                WrapMode::name,
            );
            *c |= mm(
                ui,
                "Max Distance",
                &mut v.max_distance,
                0.0..=100_000.0,
                "Points Further Than This Stay Put; 0 No Limit",
            );
            *c |= mm(
                ui,
                "Offset",
                &mut v.offset,
                -1000.0..=1000.0,
                "Left This Far Off The Target, Along Its Normal",
            );
            ui.weak("Pulls The Object Onto The Target's Own Mesh");
        }
        Values::SurfaceDeform(v) => {
            *c |= object_choice(ui, "Target", "deform_target", &mut v.target, ctx.others);
            *c |= number(
                ui,
                "Strength",
                &mut v.strength,
                0.0..=1.0,
                "",
                "How Much Of The Target's Change Is Taken",
            );
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!v.target.is_empty(), egui::Button::new("Bind"))
                    .on_hover_text("Ties Each Point To The Target As They Stand Now")
                    .clicked()
                {
                    out.bind = true;
                }
                if v.binding.is_empty() {
                    ui.weak("Not Bound");
                } else {
                    ui.weak(format!("Bound: {} Points", v.binding.triangle.len()));
                }
            });
        }
        Values::SurfaceArray(v) => {
            *c |= object_choice(ui, "Source", "array_source", &mut v.source, ctx.others);
            *c |= choice(
                ui,
                "Placement",
                "array_placement",
                &mut v.placement,
                &Placement::ALL,
                Placement::name,
            );
            match v.placement {
                Placement::Scatter => {
                    *c |= mm(
                        ui,
                        "Spacing",
                        &mut v.spacing,
                        0.001..=100_000.0,
                        "No Two Copies Closer Than This",
                    );
                    *c |= count(
                        ui,
                        "Seed",
                        &mut v.seed,
                        0..=u32::MAX,
                        "Another Seed, Another Spread",
                    );
                }
                Placement::GroupPoints => {
                    *c |= object_choice(ui, "Group", "array_group", &mut v.group, ctx.groups);
                }
            }
            *c |= ui
                .checkbox(&mut v.align, "Align To Normal")
                .on_hover_text("Each Copy's Z Turned To The Surface's Normal")
                .changed();
            *c |= mm(
                ui,
                "Offset",
                &mut v.offset,
                -1000.0..=1000.0,
                "Along The Normal",
            );
            *c |= number(
                ui,
                "Turn",
                &mut v.turn,
                -360.0..=360.0,
                "°",
                "About The Normal",
            );
            *c |= number(
                ui,
                "Random Turn",
                &mut v.random_turn,
                0.0..=180.0,
                "°",
                "Up To This Either Way, At Random",
            );
            ui.horizontal(|ui| {
                ui.label("Scale");
                *c |= ui
                    .add(
                        egui::DragValue::new(&mut v.scale[0])
                            .range(0.001..=1000.0)
                            .speed(0.01),
                    )
                    .changed();
                ui.label("To");
                *c |= ui
                    .add(
                        egui::DragValue::new(&mut v.scale[1])
                            .range(0.001..=1000.0)
                            .speed(0.01),
                    )
                    .changed();
            });
            ui.weak("Copies Are Separate Shells, Not Joined To The Surface");
        }
        Values::RingBend(v) => {
            *c |= number(
                ui,
                "Size",
                &mut v.size,
                1.0..=1000.0,
                "",
                "ISO 8653: The Ring's Inner Circumference, mm",
            );
            ui.weak(format!(
                "ISO 8653 · Inner Diameter {:.2} mm",
                werks_modifier::ring_bend::inner_diameter(v.size)
            ));
            *c |= axis(ui, "Length Along", &mut v.length_axis);
            *c |= axis(ui, "Thickness Along", &mut v.thickness_axis);
            ui.weak("The Lowest Face Across The Thickness Becomes The Inside");
        }
        Values::Curve(v) => {
            *c |= axis(ui, "Along", &mut v.axis);
            ui.weak(format!(
                "{} Points · Click One On The Canvas To Move It",
                v.points.len()
            ));
            ui.horizontal(|ui| {
                if ui
                    .button("Add Point")
                    .on_hover_text("A Point At The 3D Cursor, At The End")
                    .clicked()
                {
                    v.points.push(ctx.cursor);
                    *c = true;
                }
                let removable =
                    v.points.len() > 2 && ctx.handle.is_some_and(|h| h < v.points.len());
                if ui
                    .add_enabled(removable, egui::Button::new("Remove Point"))
                    .on_hover_text("Removes The Picked Point")
                    .clicked()
                    && let Some(h) = ctx.handle
                {
                    v.points.remove(h);
                    *c = true;
                }
                if ui
                    .add_enabled(ctx.bounds.is_some(), egui::Button::new("Reset"))
                    .on_hover_text("A Straight Curve Along The Axis Through The Object")
                    .clicked()
                    && let Some((lo, hi)) = ctx.bounds
                {
                    let mut whole = Values::Curve(v.clone());
                    whole.fit_to(lo, hi);
                    if let Values::Curve(fitted) = whole {
                        *v = fitted;
                    }
                    *c = true;
                }
            });
        }
        Values::Lattice(v) => {
            let mut res = v.resolution;
            ui.horizontal(|ui| {
                ui.label("Points");
                for (k, name) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.label(*name);
                    ui.add(egui::DragValue::new(&mut res[k]).range(2..=16).speed(0.05));
                }
            });
            if res != v.resolution {
                *v = werks_modifier::lattice::resample(v, res);
                *c = true;
            }
            *c |= choice(
                ui,
                "Blend",
                "lattice_blend",
                &mut v.blend,
                &LatticeBlend::ALL,
                LatticeBlend::name,
            );
            if ui
                .add_enabled(ctx.bounds.is_some(), egui::Button::new("Fit"))
                .on_hover_text("The Cage Round The Object, Its Points At Rest")
                .clicked()
                && let Some((lo, hi)) = ctx.bounds
            {
                let mut whole = Values::Lattice(v.clone());
                whole.fit_to(lo, hi);
                if let Values::Lattice(fitted) = whole {
                    *v = fitted;
                }
                *c = true;
            }
            ui.weak("Click A Cage Point On The Canvas To Move It");
        }
        Values::Hook(v) => {
            *c |= mm(
                ui,
                "Radius",
                &mut v.radius,
                0.0..=100_000.0,
                "How Far Round The Hook It Pulls; 0 Every Point (Limit It To A Group)",
            );
            if v.radius > 0.0 {
                *c |= choice(
                    ui,
                    "Falloff",
                    "hook_falloff",
                    &mut v.falloff,
                    &Falloff::ALL,
                    Falloff::name,
                );
            }
            *c |= number(
                ui,
                "Strength",
                &mut v.strength,
                -10.0..=10.0,
                "",
                "The Pull's Strength",
            );
            ui.horizontal(|ui| {
                if ui
                    .button("Hook At 3D Cursor")
                    .on_hover_text("The Hook And Its Pull Both At The Cursor")
                    .clicked()
                {
                    v.centre = ctx.cursor;
                    v.moved = ctx.cursor;
                    *c = true;
                }
                if ui
                    .button("Reset Pull")
                    .on_hover_text("The Pull Back To The Hook")
                    .clicked()
                {
                    v.moved = v.centre;
                    *c = true;
                }
            });
            ui.weak("Handles: 1 The Hook, 2 Where It Pulls To");
        }
        Values::SmoothByAngle(v) => {
            *c |= number(
                ui,
                "Angle",
                &mut v.angle,
                0.0..=180.0,
                "°",
                "Edges Whose Faces Meet At More Than This Shade Sharp",
            );
            *c |= ui
                .checkbox(&mut v.keep_sharp, "Keep Sharp")
                .on_hover_text("Edges Already Marked Sharp Stay Sharp")
                .changed();
        }
        Values::WeightedNormal(v) => {
            *c |= choice(
                ui,
                "Weigh By",
                "weighted_by",
                &mut v.weigh_by,
                &WeightBy::ALL,
                WeightBy::name,
            );
            *c |= number(
                ui,
                "Weight",
                &mut v.weight,
                1.0..=100.0,
                "",
                "50 As It Is; Higher, Larger Faces Lead More; Lower, Even",
            );
            *c |= ui
                .checkbox(&mut v.keep_sharp, "Keep Sharp")
                .on_hover_text("The Averaging Stops At Sharp Edges")
                .changed();
        }
        Values::NormalEdit(v) => {
            *c |= choice(
                ui,
                "Mode",
                "normal_edit_mode",
                &mut v.mode,
                &NormalEditMode::ALL,
                NormalEditMode::name,
            );
            let label = match v.mode {
                NormalEditMode::Radial => "Centre",
                NormalEditMode::Directional => "Target",
            };
            *c |= centre(ui, label, &mut v.centre, ctx);
            *c |= number(
                ui,
                "Mix",
                &mut v.mix,
                0.0..=1.0,
                "",
                "How Much Of The New Normals Is Taken",
            );
        }
        Values::CorrectiveSmooth(v) => {
            *c |= number(
                ui,
                "Factor",
                &mut v.factor,
                0.0..=1.0,
                "",
                "How Much Of The Correction Is Taken",
            );
            *c |= count(ui, "Steps", &mut v.steps, 0..=1000, "");
            ui.horizontal(|ui| {
                ui.label("Rest");
                *c |= ui
                    .selectable_value(&mut v.rest, Rest::Original, "Original")
                    .changed();
                let bound = !v.bound.is_empty();
                if ui
                    .add_enabled(
                        bound,
                        egui::Button::selectable(v.rest == Rest::Bound, "Bound"),
                    )
                    .clicked()
                {
                    v.rest = Rest::Bound;
                    *c = true;
                }
                if ui
                    .button("Bind")
                    .on_hover_text("Takes The Points As They Reach This Modifier As Its Rest Shape")
                    .clicked()
                {
                    out.bind = true;
                }
            });
        }
    }
    // The picked handle's place, typed or from the 3D cursor (0.0.42).
    if let (Some(h), Some((points, _))) = (ctx.handle, m.values.handles())
        && let Some(&at) = points.get(h)
    {
        let mut at = at;
        let mut changed = xyz(ui, &format!("Handle {} (mm)", h + 1), &mut at, "Typed, mm");
        if ui.button("Handle To 3D Cursor").clicked() {
            at = ctx.cursor;
            changed = true;
        }
        if changed && m.values.set_handle(h, at) {
            out.changed = true;
        }
    }
    // The limit, for the modifiers that move points.
    if !m.values.kind().generates() {
        ui.horizontal(|ui| {
            ui.label("Limit");
            let name = match &m.limit {
                Limit::None => "None".to_owned(),
                Limit::Group { name } => name.clone(),
                Limit::Mask => "Sculpt Mask".to_owned(),
            };
            egui::ComboBox::from_id_salt("modifier_limit")
                .selected_text(name)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(m.limit == Limit::None, "None")
                        .clicked()
                    {
                        m.limit = Limit::None;
                        out.changed = true;
                    }
                    if ui
                        .selectable_label(m.limit == Limit::Mask, "Sculpt Mask")
                        .clicked()
                    {
                        m.limit = Limit::Mask;
                        out.changed = true;
                    }
                    for g in ctx.groups {
                        let on = matches!(&m.limit, Limit::Group { name } if name == g);
                        if ui.selectable_label(on, g).clicked() {
                            m.limit = Limit::Group { name: g.clone() };
                            out.changed = true;
                        }
                    }
                });
            out.changed |= ui.checkbox(&mut m.invert, "Invert").changed();
        });
    }
    out
}

/// A stack's work on a worker.
struct Running {
    receive: Receiver<Done>,
}

/// A stack's result from the worker.
struct Done {
    mesh: RawMesh,
    cage: Option<RawMesh>,
    notes: Vec<String>,
}

/// One object's stack as the evaluator knows it.
struct Slot {
    /// The mesh, origin, stack and all referenced inputs.
    fingerprint: Option<u64>,
    /// The stack must be worked out again.
    dirty: bool,
    /// Its worker, if one is at work.
    running: Option<Running>,
    /// The notes said last.
    notes: Vec<String>,
}

/// Works each object's stack out on a worker (see the module notes).
#[derive(Default)]
pub struct Evaluator {
    slots: HashMap<usize, Slot>,
    /// The scene revision last looked at.
    revision: Option<(u64, u64)>,
    /// Look at every object again, whatever the revision (a stroke or an
    /// edit that does not change the revision).
    poked: bool,
    /// A stroke was under way last frame.
    was_stroking: bool,
}

/// A fingerprint of what object `place`'s stack result depends on: the
/// object and the same references read by stack::context.
fn fingerprint_in(scene: &Scene, place: usize) -> u64 {
    let Some(o) = scene.objects.get(place) else {
        return 0;
    };
    let mut h = fingerprint(o, scene.active == Some(place));
    let mut names: Vec<&String> = o
        .modifiers
        .iter()
        .flat_map(|m| m.values.objects())
        .filter(|name| **name != o.mesh.name)
        .collect();
    names.sort();
    names.dedup();
    for name in names {
        let found = scene.objects.iter().find(|c| &c.mesh.name == name);
        let c = found.map_or(0, |c| fingerprint(c, false));
        h = (h ^ c).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(11);
    }
    h
}

/// A fingerprint of what an object's stack result depends on.
fn fingerprint(o: &werks_mesh::scene::SceneObject, active: bool) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |x: u64| {
        h ^= x;
        h = h.wrapping_mul(0x0000_0100_0000_01B3).rotate_left(5);
    };
    let m = &o.mesh;
    for b in m.name.bytes() {
        eat(u64::from(b));
    }
    eat(m.vertex_count() as u64);
    eat(m.face_count() as u64);
    eat(m.live_face_count() as u64);
    for p in m.positions() {
        eat(u64::from(p[0].to_bits()) | (u64::from(p[1].to_bits()) << 32));
        eat(u64::from(p[2].to_bits()));
    }
    let normals = m.has_custom_normals();
    for f in 0..m.face_count() {
        let face = m.face(f);
        eat(face.len() as u64);
        eat(u64::from(m.is_live(f)));
        for (k, &v) in face.iter().enumerate() {
            eat(u64::from(v));
            if normals {
                if let Some(n) = m.custom_normal(f, k) {
                    for x in n {
                        eat(u64::from(x.to_bits()));
                    }
                } else {
                    eat(u64::MAX);
                }
            }
        }
    }
    let mut sharp: Vec<_> = m.sharp_edges().iter().copied().collect();
    sharp.sort_unstable();
    for [a, b] in sharp {
        eat(u64::from(a) | (u64::from(b) << 32));
    }
    eat(m.vertex_groups().len() as u64);
    for g in m.vertex_groups() {
        eat(g.name.len() as u64);
        for b in g.name.bytes() {
            eat(u64::from(b));
        }
        eat(u64::from(g.locked));
        for w in &g.weights {
            eat(u64::from(w.to_bits()));
        }
    }
    if m.has_mask() {
        for p in 0..m.vertex_count() {
            eat(u64::from(m.mask(p).to_bits()));
        }
    }
    for k in o.origin {
        eat(k.to_bits());
    }
    let text = format!("{:?}", o.modifiers);
    for b in text.bytes() {
        eat(u64::from(b));
    }
    eat(u64::from(active));
    h
}

impl Evaluator {
    /// Looks at every object again on the next tick.
    pub fn poke(&mut self) {
        self.poked = true;
    }

    /// Whether object `place`'s stack is being worked out.
    pub fn busy(&self, place: usize) -> bool {
        self.slots
            .get(&place)
            .is_some_and(|s| s.running.is_some() || s.dirty)
    }

    /// Hands results that have arrived to `canvas`, marks stacks to work
    /// out again, and starts workers. Returns notes for the bottom line.
    pub fn tick(&mut self, canvas: &mut Canvas, edit: u64, ctx: &egui::Context) -> Option<String> {
        let mut message = None;
        let stroking = canvas.stroking();
        let revision = (canvas.revision(), edit);
        let look = std::mem::take(&mut self.poked)
            || self.revision != Some(revision)
            || (self.was_stroking && !stroking);
        self.was_stroking = stroking;
        if look {
            self.revision = Some(revision);
            let n = canvas.scene().objects.len();
            canvas.drop_results_from(n);
            let scene = canvas.scene();
            let mut clear = Vec::new();
            self.slots.retain(|&p, _| p < n);
            for (p, o) in scene.objects.iter().enumerate() {
                let wanted = o.visible && stack::changes(&o.modifiers, Purpose::Canvas);
                if !wanted {
                    if self.slots.remove(&p).is_some() || canvas.has_result(p) {
                        clear.push(p);
                    }
                    continue;
                }
                let fp = fingerprint_in(scene, p);
                match self.slots.get_mut(&p) {
                    Some(s) if s.fingerprint == Some(fp) => {}
                    Some(s) => {
                        clear.push(p);
                        s.notes.clear();
                        s.fingerprint = Some(fp);
                        s.dirty = true;
                    }
                    None => {
                        clear.push(p);
                        self.slots.insert(
                            p,
                            Slot {
                                fingerprint: Some(fp),
                                dirty: true,
                                running: None,
                                notes: Vec::new(),
                            },
                        );
                    }
                }
            }
            for p in clear {
                canvas.set_result(p, None);
                if canvas.scene().active == Some(p) || !self.slots.contains_key(&p) {
                    canvas.set_cage(None);
                }
            }
            for p in 0..canvas.scene().objects.len() {
                if !self.slots.contains_key(&p) && canvas.has_result(p) {
                    canvas.set_result(p, None);
                }
            }
        }
        let active = canvas.scene().active;
        for (&p, s) in &mut self.slots {
            if let Some(r) = &s.running {
                let done = match r.receive.try_recv() {
                    Ok(done) => done,
                    Err(std::sync::mpsc::TryRecvError::Empty) => continue,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        s.running = None;
                        s.fingerprint = None;
                        message = Some("Modifier Worker Stopped · Edit To Retry".into());
                        continue;
                    }
                };
                s.running = None;
                if s.dirty {
                    continue;
                }
                canvas.set_result(p, Some(Arc::new(done.mesh)));
                if active == Some(p) {
                    canvas.set_cage(done.cage.map(|c| (p, Arc::new(c))));
                }
                if done.notes != s.notes {
                    if !done.notes.is_empty() {
                        message = Some(done.notes.join(" · "));
                    }
                    s.notes = done.notes;
                }
            }
        }
        // Mid-stroke, the object sculpted follows live, and so does every
        // object cutting with it.
        if stroking && let Some(q) = canvas.sculpt_object() {
            let scene = canvas.scene();
            let name = scene.objects.get(q).map(|o| o.mesh.name.clone());
            for (&p, s) in &mut self.slots {
                let cuts = scene.objects.get(p).is_some_and(|o| {
                    o.modifiers.iter().any(|m| {
                        m.values
                            .objects()
                            .into_iter()
                            .any(|c| Some(c) == name.as_ref())
                    })
                });
                if (p == q || cuts) && s.running.is_none() {
                    s.dirty = true;
                }
            }
        }
        // The stroke's mesh, taken once, for whichever stacks start now.
        let live = (stroking && self.slots.values().any(|s| s.dirty && s.running.is_none()))
            .then(|| canvas.live_mesh())
            .flatten();
        for (&p, s) in &mut self.slots {
            if !s.dirty || s.running.is_some() {
                continue;
            }
            let scene: &Scene = canvas.scene();
            let Some(o) = scene.objects.get(p) else {
                continue;
            };
            let own_live = live
                .as_ref()
                .filter(|(q, _)| *q == p)
                .map(|(_, m)| m.clone());
            let want_cage = active == Some(p)
                && own_live.is_none()
                && o.modifiers.iter().any(|m| m.cage && m.canvas);
            let base = own_live.unwrap_or_else(|| o.mesh.clone());
            let modifiers = o.modifiers.clone();
            let mut context = stack::context(scene, p);
            // A cutter being sculpted cuts as the stroke has it.
            if let Some((q, m)) = &live
                && let Some(c) = scene.objects.get(*q)
                && context.objects.contains_key(&c.mesh.name)
            {
                context
                    .objects
                    .insert(c.mesh.name.clone(), Arc::new(m.clone()));
            }
            let (send, receive) = channel();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let ev = stack::evaluate(&base, &modifiers, &context, Purpose::Canvas);
                let cage = want_cage
                    .then(|| stack::cage(&base, &modifiers, &context))
                    .flatten()
                    .map(|points| {
                        let mut m = base.clone();
                        for (v, &q) in points.iter().enumerate() {
                            m.set_position(v, q);
                        }
                        m
                    });
                let _ = send.send(Done {
                    mesh: ev.mesh,
                    cage,
                    notes: ev.notes,
                });
                repaint.request_repaint();
            });
            s.running = Some(Running { receive });
            s.dirty = false;
        }
        if self.slots.values().any(|s| s.running.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        message
    }
}

/// The scene with each object's mesh through its stack for Export, the
/// stacks taken away; and the notes the modifiers left.
pub fn exported(scene: &Scene) -> (Scene, Vec<String>) {
    let mut out = scene.clone();
    let mut notes = Vec::new();
    for (p, o) in out.objects.iter_mut().enumerate() {
        if stack::changes(&o.modifiers, Purpose::Export) {
            let ev = stack::evaluate(
                &o.mesh,
                &o.modifiers,
                &stack::context(scene, p),
                Purpose::Export,
            );
            o.mesh = ev.mesh;
            notes.extend(ev.notes);
        }
        o.modifiers.clear();
    }
    notes.sort();
    notes.dedup();
    (out, notes)
}

/// The names of the objects shown objects' Booleans cut with (on the
/// canvas), drawn as wire.
pub fn cutter_names(scene: &Scene) -> std::collections::BTreeSet<String> {
    scene
        .objects
        .iter()
        .filter(|o| o.visible)
        .flat_map(|o| o.modifiers.iter().filter(|m| m.canvas))
        .flat_map(|m| m.values.cutters().iter().cloned())
        .collect()
}

/// The Modifiers tab's place on the Operations Bar.
pub fn modifiers_tab() -> u8 {
    crate::commands::TABS
        .iter()
        .position(|t| t.name == "Modifiers")
        .unwrap_or(0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use werks_mesh::modifier::{Kind, Modifier};
    use werks_mesh::scene::SceneObject;

    #[test]
    fn export_takes_the_export_toggles_and_drops_the_stacks() {
        let mut scene = Scene::default();
        let mut o = SceneObject::new(werks_mesh::test_meshes::quad_box(10.0));
        o.modifiers.push(Modifier::new(Kind::Array));
        let mut off = Modifier::new(Kind::Mirror);
        off.export = false;
        o.modifiers.push(off);
        scene.objects.push(o);
        scene.active = Some(0);
        let (out, notes) = exported(&scene);
        assert!(notes.is_empty());
        assert_eq!(out.objects[0].mesh.face_count(), 12);
        assert!(out.objects[0].modifiers.is_empty());
    }

    #[test]
    fn the_fingerprint_follows_the_mesh_and_the_stack() {
        let mut o = SceneObject::new(werks_mesh::test_meshes::quad_box(10.0));
        o.modifiers.push(Modifier::new(Kind::Cast));
        let a = fingerprint(&o, true);
        assert_eq!(a, fingerprint(&o, true));
        o.mesh.set_position(0, [1.0, 2.0, 3.0]);
        let b = fingerprint(&o, true);
        assert_ne!(a, b);
        if let Values::Cast(c) = &mut o.modifiers[0].values {
            c.factor = 0.9;
        }
        assert_ne!(b, fingerprint(&o, true));
    }

    #[test]
    fn referenced_mesh_changes_invalidate_every_targeted_stack() {
        for kind in [Kind::Shrinkwrap, Kind::SurfaceDeform, Kind::SurfaceArray] {
            let mut scene = Scene::default();
            let base = scene.add(werks_mesh::test_meshes::quad_box(8.0));
            let target = scene.add(werks_mesh::test_meshes::quad_box(10.0));
            let name = scene.objects[target].mesh.name.clone();
            let mut modifier = Modifier::new(kind);
            match &mut modifier.values {
                Values::Shrinkwrap(v) => v.target = name.clone(),
                Values::SurfaceDeform(v) => v.target = name.clone(),
                Values::SurfaceArray(v) => v.source = name.clone(),
                _ => unreachable!(),
            }
            scene.objects[base].modifiers.push(modifier);
            let old = fingerprint_in(&scene, base);
            scene.objects[target].mesh = werks_mesh::test_meshes::quad_box(14.0);
            scene.objects[target].mesh.name = name;
            assert_ne!(old, fingerprint_in(&scene, base));
        }
    }

    #[test]
    fn preview_matches_fresh_shrinkwrap_after_target_only_change() {
        let mut scene = Scene::default();
        let base = scene.add(werks_mesh::test_meshes::quad_box(20.0));
        let target = scene.add(werks_mesh::test_meshes::quad_box(10.0));
        let mut modifier = Modifier::new(Kind::Shrinkwrap);
        if let Values::Shrinkwrap(v) = &mut modifier.values {
            v.target = scene.objects[target].mesh.name.clone();
        }
        scene.objects[base].modifiers.push(modifier);
        let mut canvas = Canvas::new(None);
        canvas.set_scene(scene);
        let ctx = egui::Context::default();
        let mut ev = Evaluator::default();
        let mut previous = None;
        for size in [10.0, 14.0] {
            canvas.edit_scene(|s| {
                let name = s.objects[target].mesh.name.clone();
                s.objects[target].mesh = werks_mesh::test_meshes::quad_box(size);
                s.objects[target].mesh.name = name;
                true
            });
            let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                ev.tick(&mut canvas, 0, &ctx);
                if !ev.busy(base) {
                    break;
                }
                assert!(std::time::Instant::now() < end);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let scene = canvas.scene();
            let o = &scene.objects[base];
            let fresh = stack::evaluate(
                &o.mesh,
                &o.modifiers,
                &stack::context(scene, base),
                Purpose::Canvas,
            );
            assert!(canvas.has_result(base));
            let drawn = canvas.drawn_mesh(base).unwrap().positions();
            assert_eq!(drawn, fresh.mesh.positions());
            assert_ne!(previous.as_deref(), Some(drawn));
            previous = Some(drawn.to_vec());
        }
    }

    #[test]
    fn topology_and_group_names_change_the_key() {
        let mut mesh = RawMesh::new("square");
        for p in [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]] {
            mesh.add_vertex(p);
        }
        mesh.add_face(&[0, 1, 2]);
        mesh.add_face(&[0, 2, 3]);
        let mut o = SceneObject::new(mesh);
        let old = fingerprint(&o, true);
        o.mesh.truncate_faces(0);
        o.mesh.add_face(&[0, 1, 3]);
        o.mesh.add_face(&[1, 2, 3]);
        assert_ne!(old, fingerprint(&o, true));
        let k = o.mesh.insert_vertex_group(0, "Rim".into());
        let old = fingerprint(&o, true);
        o.mesh.rename_vertex_group(k, "Lip".into());
        assert_ne!(old, fingerprint(&o, true));
    }

    #[test]
    fn delayed_preview_cannot_publish_after_an_edit() {
        let mut canvas = Canvas::new(None);
        let mut scene = Scene::default();
        let p = scene.add(werks_mesh::test_meshes::quad_box(10.0));
        scene.objects[p].modifiers.push(Modifier::new(Kind::Cast));
        let old = fingerprint_in(&scene, p);
        canvas.set_scene(scene);
        let ctx = egui::Context::default();
        let mut ev = Evaluator::default();
        let (send, receive) = channel();
        ev.slots.insert(
            p,
            Slot {
                fingerprint: Some(old),
                dirty: false,
                running: Some(Running { receive }),
                notes: vec![],
            },
        );
        send.send(Done {
            mesh: RawMesh::new("obsolete"),
            cage: None,
            notes: vec!["obsolete".into()],
        })
        .unwrap();
        canvas.edit_scene(|s| {
            s.objects[p].mesh.set_position(0, [3., 1., 2.]);
            true
        });
        assert!(ev.tick(&mut canvas, 1, &ctx).is_none());
        assert!(!canvas.has_result(p));
        assert!(ev.busy(p));
    }

    #[test]
    fn the_tools_name_their_kinds() {
        assert_eq!(Kind::of_tool("Smooth Modifier"), Some(Kind::Smooth));
        assert_eq!(Kind::of_tool("Boolean"), Some(Kind::Boolean));
        assert_eq!(Kind::of_tool("Ring Bend"), Some(Kind::RingBend));
        assert_eq!(Kind::of_tool("Curve"), Some(Kind::Curve));
        assert_eq!(Kind::of_tool("Weighted Normal"), Some(Kind::WeightedNormal));
        // Every Modifiers tab tool is built now (M10).
        for g in crate::commands::TABS[modifiers_tab() as usize].groups {
            for t in g.tools {
                assert!(crate::commands::command(t.name).is_some(), "{}", t.name);
            }
        }
        assert!(matches!(
            crate::commands::command("Displace"),
            Some(crate::commands::Command::AddModifier(Kind::Displace))
        ));
        assert!(matches!(
            crate::commands::command("Smooth"),
            Some(crate::commands::Command::Brush(_))
        ));
        assert!(crate::commands::TABS[modifiers_tab() as usize].name == "Modifiers");
    }
}
