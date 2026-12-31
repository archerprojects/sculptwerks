//! SculptWerks — the Material Profiles window | v0.0.27 | Tuesday 24 November 2026
//!
//! Edit → Material Profiles… (production notes §4.7; SD-SW-007, SD-SW-017):
//! a window over the canvas editing the scene's material profiles, the
//! default profile and the active object's own.
//!
//! * The list of profiles: + adds a blank one, − deletes the chosen one
//!   (asking first when a part uses it); the chosen one's name.
//! * Its numbers, typed, each in the suite's unit (`SUITE_FORMAT.md` §2):
//!   empty is blank, shown "—"; a value that is not a number is marked and
//!   holds Apply back. Profiles ship blank; nothing is filled in for the
//!   user (production notes §2 item 12).
//! * The default profile, and the active object's: Default (none of its
//!   own) or a profile.
//!
//! The window edits a draft; **Apply** hands it to the shell as one undo
//! step ([`werks_mesh::scene::ProfileState`]) and marks the file unsaved.
//! Closing the window drops what was not applied.

use egui::{Color32, Ui};
use werks_mesh::profile::{FIELDS, Profile};
use werks_mesh::scene::{ProfileState, Scene};

/// The window's draft.
struct Draft {
    state: ProfileState,
    /// Each profile's numbers as typed.
    text: Vec<[String; 7]>,
    /// The chosen profile in the list.
    chosen: Option<usize>,
    /// The active object, by place, and its name.
    active: Option<(usize, String)>,
    /// A profile waiting on the question before it is deleted, and how many
    /// parts use it.
    asking: Option<(usize, usize)>,
}

/// The Material Profiles window.
#[derive(Default)]
pub struct ProfilesWindow {
    draft: Option<Draft>,
}

/// A number as typed: blank when empty.
fn shown(v: Option<f64>) -> String {
    v.map_or_else(String::new, |x| format!("{x}"))
}

/// A typed number: `Ok(None)` when empty, `Err` when not a number.
pub fn parsed(text: &str) -> Result<Option<f64>, ()> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && *x >= 0.0)
        .map(Some)
        .ok_or(())
}

impl ProfilesWindow {
    /// Opens the window on `scene`'s profiles.
    pub fn open(&mut self, scene: &Scene) {
        let state = scene.profile_state();
        let text = state.profiles.iter().map(texts).collect();
        let chosen = (!state.profiles.is_empty()).then_some(0);
        self.draft = Some(Draft {
            state,
            text,
            chosen,
            active: scene
                .active
                .map(|i| (i, scene.objects[i].mesh.name.clone())),
            asking: None,
        });
    }

    /// Draws the window; returns the profiles to apply when Apply is
    /// clicked.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<ProfileState> {
        let draft = self.draft.as_mut()?;
        let mut open = true;
        let mut apply = None;
        egui::Window::new("Material Profiles")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| apply = draft.ui(ui));
        if let Some((k, users)) = draft.asking {
            let mut answer = None;
            egui::Window::new("Delete Profile?")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label(format!(
                        "{} Is Used By {users} {}. Delete It? They Will Use The Default.",
                        draft.state.profiles[k].name,
                        if users == 1 { "Part" } else { "Parts" }
                    ));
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
                    draft.remove(k);
                    draft.asking = None;
                }
                Some(false) => draft.asking = None,
                None => {}
            }
        }
        if !open {
            self.draft = None;
        }
        apply
    }
}

/// A profile's numbers as text.
fn texts(p: &Profile) -> [String; 7] {
    std::array::from_fn(|i| shown((FIELDS[i].get)(p)))
}

impl Draft {
    /// Removes profile `k` from the draft, as [`Scene::remove_profile`].
    fn remove(&mut self, k: usize) {
        let mut scene = Scene {
            profiles: std::mem::take(&mut self.state.profiles),
            default_profile: self.state.default_profile,
            ..Scene::default()
        };
        // Objects stand in only for their profiles.
        scene.objects = self
            .state
            .own
            .iter()
            .map(|&p| {
                let mut o = werks_mesh::scene::SceneObject::new(werks_mesh::raw::RawMesh::new(""));
                o.profile = p;
                o
            })
            .collect();
        scene.remove_profile(k);
        self.state = scene.profile_state();
        self.text.remove(k);
        self.chosen =
            (!self.state.profiles.is_empty()).then(|| k.min(self.state.profiles.len() - 1));
    }

    fn users(&self, k: usize) -> usize {
        self.state.own.iter().filter(|&&p| p == Some(k)).count()
    }

    fn name_of(&self, k: Option<usize>, none: &str) -> String {
        k.and_then(|k| self.state.profiles.get(k))
            .map_or_else(|| none.to_owned(), |p| p.name.clone())
    }

    /// The window's contents; the profiles to apply when Apply is clicked.
    fn ui(&mut self, ui: &mut Ui) -> Option<ProfileState> {
        let mut bad = false;
        ui.horizontal(|ui| {
            // The list.
            ui.vertical(|ui| {
                ui.set_width(170.0);
                ui.label("Profiles");
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(160.0, 180.0));
                    if self.state.profiles.is_empty() {
                        ui.weak("None Yet: Add One With +");
                    }
                    for k in 0..self.state.profiles.len() {
                        let name = self.state.profiles[k].name.clone();
                        if ui.selectable_label(self.chosen == Some(k), name).clicked() {
                            self.chosen = Some(k);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .button("+")
                        .on_hover_text("Add A Blank Profile")
                        .clicked()
                    {
                        let mut scene = Scene {
                            profiles: std::mem::take(&mut self.state.profiles),
                            ..Scene::default()
                        };
                        let k = scene.add_profile("Profile");
                        self.state.profiles = scene.profiles;
                        self.text.push(texts(&self.state.profiles[k]));
                        self.chosen = Some(k);
                    }
                    if ui
                        .add_enabled(self.chosen.is_some(), egui::Button::new("−"))
                        .on_hover_text("Delete The Chosen Profile")
                        .clicked()
                        && let Some(k) = self.chosen
                    {
                        match self.users(k) {
                            0 => self.remove(k),
                            n => self.asking = Some((k, n)),
                        }
                    }
                });
            });
            ui.separator();
            // The chosen profile.
            ui.vertical(|ui| {
                let Some(k) = self.chosen else {
                    ui.weak("Choose Or Add A Profile");
                    return;
                };
                egui::Grid::new("profile_fields")
                    .num_columns(3)
                    .show(ui, |ui| {
                        ui.label("Name");
                        ui.add_sized(
                            [130.0, 20.0],
                            egui::TextEdit::singleline(&mut self.state.profiles[k].name),
                        );
                        ui.end_row();
                        for (i, f) in FIELDS.iter().enumerate() {
                            ui.label(f.label);
                            let ok = parsed(&self.text[k][i]).is_ok();
                            bad |= !ok;
                            let mut edit =
                                egui::TextEdit::singleline(&mut self.text[k][i]).hint_text("—");
                            if !ok {
                                edit = edit.text_color(Color32::from_rgb(220, 60, 60));
                            }
                            ui.add_sized([130.0, 20.0], edit)
                                .on_hover_text("Empty Is Blank: No Limit");
                            ui.weak(f.unit);
                            ui.end_row();
                        }
                    });
            });
        });
        ui.separator();
        let names: Vec<String> = self.state.profiles.iter().map(|p| p.name.clone()).collect();
        ui.horizontal(|ui| {
            ui.label("Default Profile");
            egui::ComboBox::from_id_salt("default_profile")
                .selected_text(self.name_of(self.state.default_profile, "None"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.state.default_profile, None, "None");
                    for (k, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.state.default_profile, Some(k), n);
                    }
                });
        });
        if let Some((place, name)) = self.active.clone()
            && place < self.state.own.len()
        {
            ui.horizontal(|ui| {
                ui.label(format!("{name}'s Profile"));
                let own = &mut self.state.own[place];
                let shown = own
                    .and_then(|k| names.get(k).cloned())
                    .unwrap_or_else(|| "Default".to_owned());
                egui::ComboBox::from_id_salt("active_profile")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(own, None, "Default");
                        for (k, n) in names.iter().enumerate() {
                            ui.selectable_value(own, Some(k), n);
                        }
                    });
            });
        }
        if bad {
            ui.colored_label(
                Color32::from_rgb(220, 60, 60),
                "A Number Is Not Right: Type A Number, Or Leave It Empty",
            );
        }
        let mut out = None;
        if ui.add_enabled(!bad, egui::Button::new("Apply")).clicked() {
            let mut state = self.state.clone();
            for (p, t) in state.profiles.iter_mut().zip(&self.text) {
                for (i, f) in FIELDS.iter().enumerate() {
                    (f.set)(p, parsed(&t[i]).unwrap_or(None));
                }
            }
            out = Some(state);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_typed_or_blank() {
        assert_eq!(parsed(""), Ok(None));
        assert_eq!(parsed("  "), Ok(None));
        assert_eq!(parsed("4.5"), Ok(Some(4.5)));
        assert_eq!(parsed("2,5"), Err(()));
        assert_eq!(parsed("-1"), Err(()));
        assert_eq!(shown(None), "");
        assert_eq!(shown(Some(23.5)), "23.5");
    }

    #[test]
    fn a_deleted_profile_leaves_its_parts_on_the_default() {
        let mut w = ProfilesWindow::default();
        let mut scene = Scene::default();
        scene.add(werks_mesh::raw::RawMesh::new("A"));
        scene.add_profile("One");
        scene.add_profile("Two");
        scene.objects[0].profile = Some(1);
        scene.default_profile = Some(1);
        w.open(&scene);
        let d = w.draft.as_mut().unwrap();
        assert_eq!(d.users(1), 1);
        d.remove(0);
        assert_eq!(d.state.own, vec![Some(0)]);
        assert_eq!(d.state.default_profile, Some(0));
        assert_eq!(d.text.len(), 1);
        d.remove(0);
        assert_eq!(d.state.own, vec![None]);
        assert_eq!((d.state.default_profile, d.chosen), (None, None));
    }
}
