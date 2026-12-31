//! SculptWerks — keymaps | v1.0.0 | Wednesday 23 December 2026
//!
//! The remappable key bindings (production notes §4.9, M13). A **preset** is
//! a whole table of bindings: [`Preset::SculptWerks`] (the default),
//! [`Preset::Blender`] and [`Preset::ZBrush`] are built in — TOML files in
//! `assets/keymaps/`, compiled into the binary so the app always starts with a
//! working keymap; they never change. [`Preset::Custom`] is the user's own
//! table, `keymap-custom.toml` in the config folder: changing a key while a
//! preset is chosen copies that preset into Custom, switches to it and changes
//! it there (Preferences → Keys).
//!
//! **Bindings.** An [`Action`] has a key ([`Chord`]: a key plus modifiers),
//! a [tap](TapKey) (a right-hand modifier pressed and released alone), a pen
//! [barrel button](PenButton), or none of these. Taps are read from the
//! window's own key events ([`TapDetector`]), since the toolkit does not tell
//! left from right modifiers. The view pie and the panel are taps in the
//! SculptWerks preset, and its two pen barrel buttons open them too (0.0.69).
//!
//! **Matching order.** egui matches a chord while ignoring extra Shift and
//! Alt, so `Z` would also fire on `Shift+Z`. [`Keymap::chord_action`] tries
//! chords with more modifiers first, so the most specific binding wins; Ctrl
//! and Cmd are equivalent.
//!
//! The brush's invert (Hold Ctrl) and smooth (Hold Shift) and the 3D cursor's
//! placement (Shift + right-click) are pointer modifiers, not key chords:
//! they are shown ([`FIXED`]) but not rebindable.

use crate::keys::TapKey;
use egui::{Key, Modifiers};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Built-in presets, compiled in.
const SCULPTWERKS_TOML: &str = include_str!("../assets/keymaps/sculptwerks.toml");
const BLENDER_TOML: &str = include_str!("../assets/keymaps/blender.toml");
const ZBRUSH_TOML: &str = include_str!("../assets/keymaps/zbrush.toml");

/// The Custom table's file in the config folder.
pub const CUSTOM_FILE: &str = "keymap-custom.toml";

/// Which keymap is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    /// SculptWerks' own keys (the default).
    #[default]
    SculptWerks,
    /// Blender-style keys.
    Blender,
    /// ZBrush-style keys.
    ZBrush,
    /// The user's own table.
    Custom,
}

impl Preset {
    /// Every preset, in the order lists show them.
    pub const ALL: [Preset; 4] = [
        Preset::SculptWerks,
        Preset::Blender,
        Preset::ZBrush,
        Preset::Custom,
    ];

    /// Its file-name stem (and its name in keymap files).
    pub fn stem(self) -> &'static str {
        match self {
            Preset::SculptWerks => "sculptwerks",
            Preset::Blender => "blender",
            Preset::ZBrush => "zbrush",
            Preset::Custom => "custom",
        }
    }

    /// Its name on screen.
    pub fn label(self) -> &'static str {
        match self {
            Preset::SculptWerks => "SculptWerks",
            Preset::Blender => "Blender",
            Preset::ZBrush => "ZBrush",
            Preset::Custom => "Custom",
        }
    }

    /// The built-in table, for the presets (none for Custom).
    fn builtin(self) -> Option<&'static str> {
        match self {
            Preset::SculptWerks => Some(SCULPTWERKS_TOML),
            Preset::Blender => Some(BLENDER_TOML),
            Preset::ZBrush => Some(ZBRUSH_TOML),
            Preset::Custom => None,
        }
    }
}

/// Every bindable action (grows as tools are built).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Action {
    /// Open the last panel, or hide the open one.
    Panel,
    /// Open the view pie at the cursor, or close it.
    ViewPie,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Set the brush's radius (drag).
    BrushRadius,
    /// Set the brush's strength (drag).
    BrushStrength,
    /// Open the Pivot Point pie.
    PivotPie,
    /// Open the 3D cursor's snap pie.
    SnapPie,
}

/// Every action, its file-name stem and its name on screen, in list order.
pub const ACTIONS: &[(Action, &str, &str)] = &[
    (Action::Panel, "panel", "Open / Hide Panel"),
    (Action::ViewPie, "view_pie", "View Pie"),
    (Action::Undo, "undo", "Undo"),
    (Action::Redo, "redo", "Redo"),
    (Action::BrushRadius, "brush_radius", "Brush Radius"),
    (Action::BrushStrength, "brush_strength", "Brush Strength"),
    (Action::PivotPie, "pivot_pie", "Pivot Point Pie"),
    (Action::SnapPie, "snap_pie", "3D Cursor Snap Pie"),
];

impl Action {
    /// The action whose stem is `name`, if any.
    pub fn from_name(name: &str) -> Option<Self> {
        ACTIONS
            .iter()
            .find(|(_, stem, _)| *stem == name.trim())
            .map(|(a, _, _)| *a)
    }

    /// Its name on screen.
    pub fn label(self) -> &'static str {
        ACTIONS
            .iter()
            .find(|(a, _, _)| *a == self)
            .map(|(_, _, l)| *l)
            .unwrap_or("")
    }
}

/// A pen barrel button, bindable to an [`Action`] (0.0.69, M13). The tip is
/// bit 0 of a sample's button mask (the drawing contact, never remapped); the
/// barrel buttons are the next two bits, as the drivers number them. Which
/// physical button is Lower and which Upper is driver-dependent and confirmed
/// on a tablet; both are rebindable, so the default assignment is only a
/// starting point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PenButton {
    /// The first barrel button (sample button bit 1).
    Lower,
    /// The second barrel button (sample button bit 2).
    Upper,
}

impl PenButton {
    /// Both barrel buttons, in list order.
    pub const ALL: [PenButton; 2] = [PenButton::Lower, PenButton::Upper];

    /// Its bit in a pen sample's button mask.
    pub fn mask(self) -> u32 {
        match self {
            PenButton::Lower => 0b010,
            PenButton::Upper => 0b100,
        }
    }

    /// Its name on screen and in keymap files.
    pub fn label(self) -> &'static str {
        match self {
            PenButton::Lower => "Lower",
            PenButton::Upper => "Upper",
        }
    }

    /// The barrel button named `text` (case-insensitive), if any.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "lower" => Some(PenButton::Lower),
            "upper" => Some(PenButton::Upper),
            _ => None,
        }
    }
}

/// Pointer and hold modifiers: shown in Preferences but not rebindable.
pub const FIXED: &[(&str, &str)] = &[
    ("Invert The Brush", "Hold Ctrl"),
    ("Smooth", "Hold Shift"),
    ("Place The 3D Cursor", "Shift + Right-Click"),
];

/// A key plus its modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chord {
    /// Required modifiers (Ctrl and Cmd are treated as one; see [`Self::new`]).
    pub modifiers: Modifiers,
    /// The key.
    pub key: Key,
}

impl Chord {
    /// A chord, with its Ctrl bit stored on egui's cross-platform `command`
    /// flag (so Ctrl and Cmd are one), matched with egui's `consume_key` as
    /// the rest of the suite does.
    pub fn new(modifiers: Modifiers, key: Key) -> Self {
        let modifiers = Modifiers {
            command: modifiers.command || modifiers.ctrl,
            ctrl: false,
            mac_cmd: false,
            shift: modifiers.shift,
            alt: modifiers.alt,
        };
        Self { modifiers, key }
    }

    /// Parses `"Ctrl+Shift+Z"`, `"Home"`, `"5"`, `"`"`, `"."` and similar.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let key_name = parts.pop()?;
        let key = Key::from_name(key_name)?;
        let mut modifiers = Modifiers::NONE;
        for m in parts {
            modifiers |= match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" | "cmd" | "command" => Modifiers::COMMAND,
                "shift" => Modifiers::SHIFT,
                "alt" | "option" => Modifiers::ALT,
                _ => return None,
            };
        }
        Some(Self::new(modifiers, key))
    }

    /// Its name on screen and in files: `Ctrl+Shift+Z`, `` ` ``.
    pub fn label(self) -> String {
        let mut s = String::new();
        if self.modifiers.command || self.modifiers.ctrl {
            s.push_str("Ctrl+");
        }
        if self.modifiers.shift {
            s.push_str("Shift+");
        }
        if self.modifiers.alt {
            s.push_str("Alt+");
        }
        s.push_str(self.key.symbol_or_name());
        s
    }

    /// How many modifiers it carries (for matching the most specific first).
    fn weight(self) -> u8 {
        u8::from(self.modifiers.command || self.modifiers.ctrl)
            + u8::from(self.modifiers.shift)
            + u8::from(self.modifiers.alt)
    }
}

/// A key file on disk or built in.
#[derive(Debug, Deserialize)]
struct KeymapFile {
    #[serde(default)]
    name: Option<String>,
    /// The preset a Custom table was copied from.
    #[serde(default)]
    based_on: Option<Preset>,
    #[serde(default)]
    keys: BTreeMap<String, String>,
    #[serde(default)]
    taps: BTreeMap<String, String>,
    #[serde(default)]
    pens: BTreeMap<String, String>,
}

/// What a key or tap is already doing, found before it is given to another
/// action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binding {
    /// A chord.
    Key(Chord),
    /// A lone tap.
    Tap(TapKey),
    /// A pen barrel button.
    Pen(PenButton),
}

/// A resolved keymap: action → chord, action → tap.
#[derive(Debug, Clone, Default)]
pub struct Keymap {
    /// Display name of the preset.
    pub name: String,
    /// Key bindings, in action order.
    pub bindings: BTreeMap<Action, Chord>,
    /// Taps, in action order.
    pub taps: BTreeMap<Action, TapKey>,
    /// Pen barrel buttons, in action order.
    pub pens: BTreeMap<Action, PenButton>,
    /// For Custom: the preset it was copied from (what Reset goes back to).
    pub based_on: Preset,
    /// Problems found while loading (unknown actions, unparsable keys).
    pub warnings: Vec<String>,
}

impl Keymap {
    /// Loads a keymap: a preset's built-in table, or Custom from `config_dir`
    /// (a copy of the SculptWerks preset's when there is none yet). Problems
    /// are collected as warnings, never fatal.
    pub fn load(preset: Preset, config_dir: &Path) -> Self {
        if let Some(builtin) = preset.builtin() {
            let mut map = Self {
                based_on: preset,
                ..Self::default()
            };
            map.merge(builtin, "built-in");
            return map;
        }
        let path = config_dir.join(CUSTOM_FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let mut map = Self::default();
                map.merge(&text, &path.display().to_string());
                map.name = Preset::Custom.label().into();
                map
            }
            Err(_) => Self::load(Preset::SculptWerks, config_dir).into_custom(),
        }
    }

    /// This keymap as a Custom table copied from it.
    pub fn into_custom(mut self) -> Self {
        self.name = Preset::Custom.label().into();
        self
    }

    fn merge(&mut self, text: &str, source: &str) {
        let file: KeymapFile = match toml::from_str(text) {
            Ok(f) => f,
            Err(e) => {
                self.warnings.push(format!("{source}: {e}"));
                return;
            }
        };
        if let Some(name) = file.name {
            self.name = name;
        }
        if let Some(base) = file.based_on.filter(|b| *b != Preset::Custom) {
            self.based_on = base;
        }
        for (action_name, tap_text) in file.taps {
            let Some(action) = Action::from_name(&action_name) else {
                self.warnings
                    .push(format!("{source}: unknown action `{action_name}`"));
                continue;
            };
            if tap_text.trim().is_empty() {
                self.taps.remove(&action);
                continue;
            }
            match TapKey::parse(&tap_text) {
                Some(t) => {
                    self.taps.insert(action, t);
                }
                None => self
                    .warnings
                    .push(format!("{source}: cannot parse tap `{tap_text}`")),
            }
        }
        for (action_name, pen_text) in file.pens {
            let Some(action) = Action::from_name(&action_name) else {
                self.warnings
                    .push(format!("{source}: unknown action `{action_name}`"));
                continue;
            };
            if pen_text.trim().is_empty() {
                self.pens.remove(&action);
                continue;
            }
            match PenButton::parse(&pen_text) {
                Some(p) => {
                    self.pens.insert(action, p);
                }
                None => self
                    .warnings
                    .push(format!("{source}: cannot parse pen button `{pen_text}`")),
            }
        }
        for (action_name, key_text) in file.keys {
            let Some(action) = Action::from_name(&action_name) else {
                self.warnings
                    .push(format!("{source}: unknown action `{action_name}`"));
                continue;
            };
            if key_text.trim().is_empty() {
                self.bindings.remove(&action);
                continue;
            }
            match Chord::parse(&key_text) {
                Some(chord) => {
                    self.bindings.insert(action, chord);
                }
                None => self
                    .warnings
                    .push(format!("{source}: cannot parse key `{key_text}`")),
            }
        }
    }

    /// Writes this keymap as the Custom table in `config_dir`: every bound
    /// action listed.
    ///
    /// # Errors
    /// When the file cannot be written.
    pub fn save_custom(&self, config_dir: &Path) -> std::io::Result<()> {
        let mut out = format!(
            "# SculptWerks — Custom keymap (written by Preferences \u{2192} Keys)\n\nname = \"Custom\"\nbased_on = \"{}\"\n\n[keys]\n",
            self.based_on.stem()
        );
        for (action, name, _) in ACTIONS {
            let key = self
                .bindings
                .get(action)
                .map(|c| c.label())
                .unwrap_or_default();
            out.push_str(&format!("{name} = \"{key}\"\n"));
        }
        out.push_str("\n[taps]\n");
        for (action, name, _) in ACTIONS {
            if let Some(t) = self.taps.get(action) {
                out.push_str(&format!("{name} = \"{}\"\n", t.file_name()));
            }
        }
        out.push_str("\n[pens]\n");
        for (action, name, _) in ACTIONS {
            if let Some(p) = self.pens.get(action) {
                out.push_str(&format!("{name} = \"{}\"\n", p.label()));
            }
        }
        std::fs::create_dir_all(config_dir)?;
        std::fs::write(config_dir.join(CUSTOM_FILE), out)
    }

    /// The action `binding` is given to, if any.
    pub fn holder(&self, binding: Binding) -> Option<Action> {
        match binding {
            Binding::Key(c) => self
                .bindings
                .iter()
                .find(|(_, x)| **x == c)
                .map(|(a, _)| *a),
            Binding::Tap(t) => self.taps.iter().find(|(_, x)| **x == t).map(|(a, _)| *a),
            Binding::Pen(p) => self.pens.iter().find(|(_, x)| **x == p).map(|(a, _)| *a),
        }
    }

    /// Gives `action` the key or tap `binding`. Any other action holding it
    /// gets what `action` had instead (a swap: nothing is left with two
    /// actions).
    pub fn assign(&mut self, action: Action, binding: Binding) {
        match binding {
            Binding::Key(c) => {
                let mine = self.bindings.get(&action).copied();
                if let Some(other) = self.holder(binding).filter(|o| *o != action) {
                    match mine {
                        Some(m) => self.bindings.insert(other, m),
                        None => self.bindings.remove(&other),
                    };
                }
                self.bindings.insert(action, c);
            }
            Binding::Tap(t) => {
                let mine = self.taps.get(&action).copied();
                if let Some(other) = self.holder(binding).filter(|o| *o != action) {
                    match mine {
                        Some(m) => self.taps.insert(other, m),
                        None => self.taps.remove(&other),
                    };
                }
                self.taps.insert(action, t);
            }
            Binding::Pen(p) => {
                let mine = self.pens.get(&action).copied();
                if let Some(other) = self.holder(binding).filter(|o| *o != action) {
                    match mine {
                        Some(m) => self.pens.insert(other, m),
                        None => self.pens.remove(&other),
                    };
                }
                self.pens.insert(action, p);
            }
        }
    }

    /// Takes `action`'s key (`tap`: its tap) away.
    pub fn clear(&mut self, action: Action, tap: bool) {
        if tap {
            self.taps.remove(&action);
        } else {
            self.bindings.remove(&action);
        }
    }

    /// Puts `action`'s key and tap back as in the preset this was copied from
    /// (taking them from any action that has them now).
    pub fn reset(&mut self, action: Action) {
        let base = Self::load(self.based_on, Path::new(""));
        self.clear(action, false);
        self.clear(action, true);
        self.pens.remove(&action);
        if let Some(c) = base.bindings.get(&action) {
            self.assign(action, Binding::Key(*c));
        }
        if let Some(t) = base.taps.get(&action) {
            self.assign(action, Binding::Tap(*t));
        }
        if let Some(p) = base.pens.get(&action) {
            self.assign(action, Binding::Pen(*p));
        }
    }

    /// The action tapping `key` runs, if any.
    pub fn tap_action(&self, key: TapKey) -> Option<Action> {
        self.holder(Binding::Tap(key))
    }

    /// The action pressing pen barrel button `button` runs, if any.
    pub fn pen_action(&self, button: PenButton) -> Option<Action> {
        self.holder(Binding::Pen(button))
    }

    /// Bindings ordered for matching: chords with more modifiers first, so
    /// `Ctrl+Shift+Z` is tried before `Ctrl+Z` and `Shift+F` before `F`.
    /// egui's `consume_key` matches a chord while ignoring extra Shift and
    /// Alt, so the most specific binding has to be consumed first.
    pub fn ordered(&self) -> Vec<(Action, Chord)> {
        let mut list: Vec<(Action, Chord)> = self.bindings.iter().map(|(a, c)| (*a, *c)).collect();
        list.sort_by_key(|(a, c)| (std::cmp::Reverse(c.weight()), *a));
        list
    }

    /// The chord bound to an action, for menus and tooltips.
    pub fn label(&self, action: Action) -> Option<String> {
        self.bindings.get(&action).map(|c| c.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_loads_cleanly_without_duplicate_chords() {
        for preset in [Preset::SculptWerks, Preset::Blender, Preset::ZBrush] {
            let map = Keymap::load(preset, Path::new("/nonexistent"));
            assert!(map.warnings.is_empty(), "{preset:?}: {:?}", map.warnings);
            assert!(!map.bindings.is_empty());
            let chords: Vec<_> = map.bindings.values().collect();
            for (i, a) in chords.iter().enumerate() {
                assert!(
                    !chords[i + 1..].contains(a),
                    "{preset:?}: duplicate chord {a:?}"
                );
            }
        }
    }

    #[test]
    fn sculptwerks_preset_has_its_taps_and_blender_has_none() {
        let sw = Keymap::load(Preset::SculptWerks, Path::new("/nonexistent"));
        assert_eq!(sw.tap_action(TapKey::RightAlt), Some(Action::ViewPie));
        assert_eq!(sw.tap_action(TapKey::RightCtrl), Some(Action::Panel));
        let bl = Keymap::load(Preset::Blender, Path::new("/nonexistent"));
        assert!(bl.taps.is_empty());
        assert_eq!(
            bl.bindings.get(&Action::Panel),
            Some(&Chord::parse("N").unwrap())
        );
    }

    #[test]
    fn chord_parsing_round_trips() {
        let c = Chord::parse("Ctrl+Shift+Z").unwrap();
        assert_eq!(c.key, Key::Z);
        // Ctrl is stored on egui's cross-platform `command` flag.
        assert!(c.modifiers.command && c.modifiers.shift && !c.modifiers.alt);
        assert_eq!(c.label(), "Ctrl+Shift+Z");
        // Cmd parses to the same chord as Ctrl.
        assert_eq!(Chord::parse("Cmd+Z"), Chord::parse("Ctrl+Z"));
        assert_eq!(Chord::parse("`").unwrap().label(), "`");
        assert_eq!(Chord::parse(".").unwrap().key, Key::Period);
        assert!(Chord::parse("Hyper+Z").is_none());
    }

    #[test]
    fn ordered_puts_the_most_specific_chord_first() {
        let map = Keymap::load(Preset::SculptWerks, Path::new("/nonexistent"));
        let order = map.ordered();
        let undo = order.iter().position(|(a, _)| *a == Action::Undo).unwrap();
        let redo = order.iter().position(|(a, _)| *a == Action::Redo).unwrap();
        // Ctrl+Shift+Z (Redo) must come before Ctrl+Z (Undo), or egui's
        // extra-modifier match would fire Undo on Ctrl+Shift+Z.
        assert!(redo < undo, "Redo must be matched before Undo");
    }

    #[test]
    fn assign_swaps_so_nothing_keeps_two_actions() {
        let mut map = Keymap::load(Preset::SculptWerks, Path::new("/nonexistent"));
        let radius = map.bindings[&Action::BrushRadius];
        let strength = map.bindings[&Action::BrushStrength];
        // Give BrushRadius what BrushStrength has: they swap.
        map.assign(Action::BrushRadius, Binding::Key(strength));
        assert_eq!(map.bindings[&Action::BrushRadius], strength);
        assert_eq!(map.bindings[&Action::BrushStrength], radius);
    }

    #[test]
    fn custom_starts_as_sculptwerks_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("sculptwerks-keymap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // No Custom file yet: a copy of the SculptWerks preset, the default.
        let custom = Keymap::load(Preset::Custom, &dir);
        let sw = Keymap::load(Preset::SculptWerks, &dir);
        assert_eq!(custom.bindings, sw.bindings);
        assert_eq!(custom.taps, sw.taps);
        assert_eq!(custom.based_on, Preset::SculptWerks);
        // Rebind a key and a pen button, save, reload: both survive.
        let mut edited = custom;
        edited.assign(Action::Undo, Binding::Key(Chord::parse("Alt+U").unwrap()));
        edited.assign(Action::Undo, Binding::Pen(PenButton::Upper));
        edited.save_custom(&dir).unwrap();
        let back = Keymap::load(Preset::Custom, &dir);
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        assert_eq!(back.bindings[&Action::Undo], Chord::parse("Alt+U").unwrap());
        assert_eq!(back.pen_action(PenButton::Upper), Some(Action::Undo));
        assert_eq!(back.based_on, Preset::SculptWerks);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pen_buttons_bind_the_view_pie_and_panel_by_default() {
        for preset in [Preset::SculptWerks, Preset::Blender, Preset::ZBrush] {
            let map = Keymap::load(preset, Path::new("/nonexistent"));
            assert_eq!(
                map.pen_action(PenButton::Lower),
                Some(Action::ViewPie),
                "{preset:?}"
            );
            assert_eq!(
                map.pen_action(PenButton::Upper),
                Some(Action::Panel),
                "{preset:?}"
            );
        }
        assert_eq!(PenButton::parse("lower"), Some(PenButton::Lower));
        assert!(PenButton::parse("tip").is_none());
    }

    #[test]
    fn reset_restores_the_preset_binding() {
        let mut map = Keymap::load(Preset::SculptWerks, Path::new("/nonexistent")).into_custom();
        map.assign(Action::Undo, Binding::Key(Chord::parse("Alt+U").unwrap()));
        map.reset(Action::Undo);
        assert_eq!(map.bindings[&Action::Undo], Chord::parse("Ctrl+Z").unwrap());
    }

    #[test]
    fn zbrush_preset_uses_zbrushs_default_keys() {
        let zb = Keymap::load(Preset::ZBrush, Path::new("/nonexistent"));
        assert!(zb.warnings.is_empty(), "{:?}", zb.warnings);
        assert_eq!(
            zb.bindings[&Action::BrushRadius],
            Chord::parse("S").unwrap()
        );
        assert_eq!(
            zb.bindings[&Action::BrushStrength],
            Chord::parse("U").unwrap()
        );
        assert_eq!(zb.bindings[&Action::Undo], Chord::parse("Ctrl+Z").unwrap());
        assert_eq!(
            zb.bindings[&Action::Redo],
            Chord::parse("Ctrl+Shift+Z").unwrap()
        );
        assert_eq!(
            zb.bindings[&Action::ViewPie],
            Chord::parse("Space").unwrap()
        );
        assert_eq!(zb.bindings[&Action::Panel], Chord::parse("Tab").unwrap());
        // No ZBrush analogue: the two pies keep SculptWerks' defaults.
        assert_eq!(zb.bindings[&Action::PivotPie], Chord::parse(".").unwrap());
        assert_eq!(
            zb.bindings[&Action::SnapPie],
            Chord::parse("Shift+S").unwrap()
        );
        // ZBrush has no right-hand taps.
        assert!(zb.taps.is_empty());
    }

    #[test]
    fn every_action_label_is_unique() {
        let mut names: Vec<_> = ACTIONS.iter().map(|(_, _, l)| *l).collect();
        let len = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), len);
    }
}
