//! SculptWerks — user settings | v0.0.67 | Wednesday 23 December 2026
//!
//! Persistent user settings, stored as `settings.toml` in the config folder.
//! A missing or unreadable file falls back to defaults; saving never panics.
//! A setting missing from an older file takes its default.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use werks_input::calibration::Calibration;
use werks_input::curve::PressureCurve;
use werks_input::stabilizer::StabilizerSettings;

use werks_brush::settings::{BrushKind, BrushSettings, DetailSettings, WrapSettings};

use crate::panel_layout::PanelLayout;

/// File name inside the config folder.
const FILE: &str = "settings.toml";

/// Which side of the window the Operations Bar (its tabs, with
/// Operation Inputs below their panels) sits on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelSide {
    /// Right side (default).
    #[default]
    Right,
    /// Left side.
    Left,
}

/// How the canvas draws meshes (the display switch on the top bar).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayMode {
    /// Edges only.
    Wireframe,
    /// Shaded faces, no edges (default: a sculpt reads by its form).
    #[default]
    Solid,
    /// Shaded faces with their edges.
    SolidEdges,
}

/// How solid faces are shaded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shading {
    /// One shade per face.
    Flat,
    /// Shades blended across faces.
    Smooth,
    /// A clay lit-sphere material (default, production notes §4.8).
    #[default]
    Matcap,
}

/// A length unit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Units {
    /// Millimetres (default).
    #[default]
    Mm,
    /// Centimetres.
    Cm,
    /// Metres.
    M,
    /// Inches.
    In,
}

impl Units {
    /// Every unit, in the order offered.
    pub const ALL: [Units; 4] = [Units::Mm, Units::Cm, Units::M, Units::In];

    /// The unit's symbol.
    pub fn symbol(self) -> &'static str {
        match self {
            Units::Mm => "mm",
            Units::Cm => "cm",
            Units::M => "m",
            Units::In => "in",
        }
    }

    /// Millimetres in one of this unit.
    pub fn mm(self) -> f64 {
        match self {
            Units::Mm => 1.0,
            Units::Cm => 10.0,
            Units::M => 1000.0,
            Units::In => 25.4,
        }
    }
}

/// The unit of a file that names none (STL, OBJ, PLY, `.blend`), chosen on
/// importing; the last choice is kept (production notes §4.11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileUnits {
    /// Metres, as Blender works in.
    Blender,
    /// Millimetres, as printers work in (default).
    #[default]
    Print,
    /// A chosen unit.
    Custom(Units),
}

impl FileUnits {
    /// Millimetres per file unit.
    pub fn mm_per_unit(self) -> f64 {
        match self {
            FileUnits::Blender => 1000.0,
            FileUnits::Print => 1.0,
            FileUnits::Custom(u) => u.mm(),
        }
    }
}

fn yes() -> bool {
    true
}

/// Edit → Pen…: the pen's settings (production notes §4.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PenSettings {
    /// The pressure curve.
    pub curve: PressureCurve,
    /// The stabilizer.
    pub stabilizer: StabilizerSettings,
    /// The hover-jitter filter's threshold, in points.
    pub hover_jitter: f32,
    /// Dab spacing, as a percentage of the dab size.
    pub spacing: f32,
    /// Each device's calibration, by its name.
    pub calibrations: BTreeMap<String, Calibration>,
}

impl Default for PenSettings {
    fn default() -> Self {
        Self {
            curve: PressureCurve::default(),
            stabilizer: StabilizerSettings::default(),
            hover_jitter: 1.0,
            spacing: 10.0,
            calibrations: BTreeMap::new(),
        }
    }
}

/// How a select tool's finds join the selection, as saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SelectMode {
    /// A new selection.
    #[default]
    Set,
    /// Added (+).
    Extend,
    /// Taken away (−).
    Subtract,
    /// Flipped.
    Difference,
    /// Only the overlap kept.
    Intersect,
}

impl SelectMode {
    /// As the selection takes it.
    pub fn mode(self) -> werks_mesh::selection::Mode {
        use werks_mesh::selection::Mode;
        match self {
            Self::Set => Mode::Set,
            Self::Extend => Mode::Extend,
            Self::Subtract => Mode::Subtract,
            Self::Difference => Mode::Difference,
            Self::Intersect => Mode::Intersect,
        }
    }

    /// From the selection's mode.
    pub fn from_mode(mode: werks_mesh::selection::Mode) -> Self {
        use werks_mesh::selection::Mode;
        match mode {
            Mode::Set => Self::Set,
            Mode::Extend => Self::Extend,
            Mode::Subtract => Self::Subtract,
            Mode::Difference => Self::Difference,
            Mode::Intersect => Self::Intersect,
        }
    }
}

/// The select tools' values, typed in Operation Inputs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SelectValues {
    /// Select Box's mode.
    pub box_mode: SelectMode,
    /// Select Lasso's mode.
    pub lasso_mode: SelectMode,
    /// Select Circle's mode: Set, Extend or Subtract.
    pub circle_mode: SelectMode,
    /// Select Circle's diameter, in screen pixels: Blender's default radius
    /// is 25.
    pub circle_diameter: f32,
}

impl Default for SelectValues {
    fn default() -> Self {
        Self {
            box_mode: SelectMode::Set,
            lasso_mode: SelectMode::Set,
            circle_mode: SelectMode::Set,
            circle_diameter: 50.0,
        }
    }
}

/// Default autosave interval in minutes (0.0.31, SD-SW-006).
pub const DEFAULT_AUTOSAVE_MINUTES: u32 = 5;

fn default_autosave() -> u32 {
    DEFAULT_AUTOSAVE_MINUTES
}

fn smooth_angle() -> f32 {
    werks_render::renderer::DEFAULT_SMOOTH_ANGLE
}

/// User settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Adapter choice and resource estimates, automatic in older settings.
    #[serde(default)]
    pub performance: crate::performance::Preferences,
    /// Operations Bar side.
    #[serde(default)]
    pub panel_side: PanelSide,
    /// The Operations Bar tab last open, by its place in `commands::TABS`.
    #[serde(default)]
    pub panel_tab: u8,
    /// Whether that tab's panel is open.
    #[serde(default)]
    pub panel_open: bool,
    /// Each panel arrangement, once customised: the Select group's under
    /// "Select", each tab's own groups under the tab's name. Arrangements
    /// under names no longer used are ignored.
    #[serde(default)]
    pub panel_layouts: BTreeMap<String, PanelLayout>,
    /// View → Show Axes.
    #[serde(default = "yes")]
    pub show_axes: bool,
    /// The Pivot Point (0.0.30, SD-SW-010): Median Point by default.
    #[serde(default)]
    pub pivot_point: crate::pivot::PivotPoint,
    /// View → Show Objects List.
    #[serde(default = "yes")]
    pub show_objects: bool,
    /// The display switch's mode.
    #[serde(default)]
    pub display: DisplayMode,
    /// The display switch's shading.
    #[serde(default)]
    pub shading: Shading,
    /// X-Ray on the display switch.
    #[serde(default)]
    pub xray: bool,
    /// The unit last chosen for files that name none.
    #[serde(default)]
    pub file_units: FileUnits,
    /// View → Show Statistics: the overlay in the canvas's corner.
    #[serde(default = "yes")]
    pub show_statistics: bool,
    /// View → Smooth Angle, degrees (0–180): smooth shading blends faces
    /// within it; edges sharper than it shade sharp.
    #[serde(default = "smooth_angle")]
    pub smooth_angle: f32,
    /// The format last exported, by its extension; empty before the first
    /// export (production notes §4.11).
    #[serde(default)]
    pub export_format: String,
    /// File → Active Object Only: Export writes the active object alone.
    #[serde(default)]
    pub export_active_only: bool,
    /// Edit → Pen….
    #[serde(default)]
    pub pen: PenSettings,
    /// Each brush's settings, by its name, once changed.
    #[serde(default)]
    pub brushes: BTreeMap<String, BrushSettings>,
    /// Dynamic topology, for every brush.
    #[serde(default)]
    pub dyntopo: DetailSettings,
    /// Symmetry, for every brush.
    #[serde(default)]
    pub symmetry: werks_brush::symmetry::SymmetrySettings,
    /// Shrinkwrap Mode, for every surface brush (0.0.44); its target is
    /// the session's.
    #[serde(default)]
    pub wrap: WrapSettings,
    /// The Trim tools' mode and depth (0.0.45).
    #[serde(default)]
    pub trim: crate::trim::TrimValues,
    /// Insert Mesh's part, scale, turn and offset (0.0.46).
    #[serde(default)]
    pub insert: crate::insert::InsertValues,
    /// Curve Insert's kind, sizes, offset and closing (0.0.47).
    #[serde(default)]
    pub curve: crate::curve_insert::CurveValues,
    /// Make VDM's plane width, mm (0.0.48).
    #[serde(default = "default_vdm_size")]
    pub vdm_size: f64,
    /// Graft: the blend radius, mm; held to the field's band (0.0.50).
    #[serde(default = "default_graft_blend")]
    pub graft_blend: f64,
    /// The masks from the surface.
    #[serde(default)]
    pub mask_from: werks_brush::mask::MaskFromSettings,
    /// The select tools' values.
    #[serde(default)]
    pub select: SelectValues,
    /// The Vertex Groups tab's Weight: what Assign gives, 0 to 1.
    #[serde(default = "full_weight")]
    pub group_weight: f32,
    /// View → Vertex Group Weights: the active group's weights drawn.
    #[serde(default)]
    pub show_weights: bool,
    /// View → Zero Weights: which unweighted points show black.
    #[serde(default)]
    pub zero_weights: ZeroWeights,
    /// The Construct tools' values (0.0.18).
    #[serde(default)]
    pub construct: ConstructValues,
    /// Minutes between autosaves of unsaved work; 0 turns autosave off
    /// (0.0.31, SD-SW-006).
    #[serde(default = "default_autosave")]
    pub autosave_minutes: u32,
    /// Export Canvas Image's last choices (SD-SW-008).
    #[serde(default)]
    pub image: ImageValues,
    /// Boolean's choices (0.0.37, M09).
    #[serde(default)]
    pub boolean: BooleanValues,
    /// Each modifier kind's values last typed, a new one's start (0.0.39,
    /// M10).
    #[serde(default)]
    pub modifiers: BTreeMap<String, werks_mesh::modifier::Values>,
    /// The active keymap preset (0.0.67, M13): SculptWerks by default.
    #[serde(default)]
    pub keymap: crate::keymap::Preset,
}

/// Boolean's choices (0.0.37, M09).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BooleanValues {
    /// 0 Union, 1 Difference, 2 Intersect.
    pub operation: u8,
    /// The cutters hidden after Apply.
    pub hide_cutters: bool,
}

impl Default for BooleanValues {
    fn default() -> Self {
        Self {
            operation: 1,
            hide_cutters: true,
        }
    }
}

impl BooleanValues {
    /// The operation as the exact Boolean takes it.
    pub fn operation(self) -> werks_boolean::boolean::Operation {
        use werks_boolean::boolean::Operation;
        match self.operation {
            0 => Operation::Union,
            2 => Operation::Intersect,
            _ => Operation::Difference,
        }
    }

    /// The operation as the volume Boolean takes it.
    pub fn combine(self) -> werks_volume::boolean::Combine {
        use werks_volume::boolean::Combine;
        match self.operation {
            0 => Combine::Union,
            2 => Combine::Intersect,
            _ => Combine::Difference,
        }
    }
}

/// Export Canvas Image's choices (SD-SW-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageValues {
    /// 0 Canvas size, 1 2×, 2 4×, 3 Custom.
    pub size: u8,
    /// Custom width and height, px.
    pub width: u32,
    /// See `width`.
    pub height: u32,
    /// 0 As on canvas, 1 White, 2 Transparent (PNG only).
    pub background: u8,
    /// The selection, hover and sculpt mask drawn (off by default).
    pub overlays: bool,
    /// JPG quality, 1 to 100.
    pub quality: u8,
}

impl Default for ImageValues {
    fn default() -> Self {
        Self {
            size: 0,
            width: 1920,
            height: 1080,
            background: 0,
            overlays: false,
            quality: werks_render::export::DEFAULT_QUALITY,
        }
    }
}

impl ImageValues {
    /// The size as the export takes it.
    pub fn size(self) -> werks_render::export::Size {
        use werks_render::export::Size;
        match self.size {
            1 => Size::Double,
            2 => Size::Quadruple,
            3 => Size::Custom(self.width, self.height),
            _ => Size::Canvas,
        }
    }

    /// The background as the export takes it; Transparent only for PNG.
    pub fn background(self, jpg: bool) -> werks_render::export::Background {
        use werks_render::export::Background;
        match self.background {
            1 => Background::White,
            2 if !jpg => Background::Transparent,
            _ => Background::AsCanvas,
        }
    }
}

/// A lattice, as saved (0.0.25).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LatticeKind {
    /// Schoen's gyroid.
    #[default]
    Gyroid,
    /// Schwarz's primitive surface.
    SchwarzP,
    /// Schwarz's diamond surface.
    Diamond,
}

impl LatticeKind {
    /// Every lattice, in the panel's order.
    pub const ALL: [LatticeKind; 3] = [
        LatticeKind::Gyroid,
        LatticeKind::SchwarzP,
        LatticeKind::Diamond,
    ];

    /// The volume tier's lattice.
    pub fn kind(self) -> werks_volume::lattice::Kind {
        use werks_volume::lattice::Kind;
        match self {
            LatticeKind::Gyroid => Kind::Gyroid,
            LatticeKind::SchwarzP => Kind::SchwarzP,
            LatticeKind::Diamond => Kind::Diamond,
        }
    }
}

/// Lattice Infill's grading axis, as saved (0.0.25).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradeAxis {
    /// No grading: one wall throughout.
    #[default]
    Off,
    /// Along X.
    X,
    /// Along Y.
    Y,
    /// Along Z.
    Z,
}

/// A primitive, as saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrimitiveKind {
    /// A ball.
    #[default]
    Sphere,
    /// A box.
    Box,
    /// A cylinder.
    Cylinder,
    /// A cone.
    Cone,
    /// A ring.
    Torus,
}

impl PrimitiveKind {
    /// Every kind, in the panel's order.
    pub const ALL: [PrimitiveKind; 5] = [
        PrimitiveKind::Sphere,
        PrimitiveKind::Box,
        PrimitiveKind::Cylinder,
        PrimitiveKind::Cone,
        PrimitiveKind::Torus,
    ];

    /// The field's primitive.
    pub fn primitive(self) -> werks_volume::construct::Primitive {
        use werks_volume::construct::Primitive as P;
        match self {
            PrimitiveKind::Sphere => P::Sphere,
            PrimitiveKind::Box => P::Box,
            PrimitiveKind::Cylinder => P::Cylinder,
            PrimitiveKind::Cone => P::Cone,
            PrimitiveKind::Torus => P::Torus,
        }
    }
}

/// Spline Sweep's profile, as saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SweepProfile {
    /// A circle.
    #[default]
    Circle,
    /// A rectangle.
    Rectangle,
}

/// Extract Shell's side, as saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellSide {
    /// Along the surface's normals.
    #[default]
    Out,
    /// Against them.
    In,
}

impl ConstructValues {
    /// With an old Max Grading (mm of wall per 10 mm, 0.0.25–0.0.26) turned
    /// into % of the Wall per mm (0.0.27).
    pub fn converted(mut self) -> Self {
        if let Some(old) = self.max_grading.take()
            && self.lattice_wall > 0.0
        {
            self.max_grading_pct = old / 10.0 / self.lattice_wall * 100.0;
        }
        self
    }
}

/// The Construct tools' values, in Operation Inputs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConstructValues {
    /// Primitives: which.
    pub primitive: PrimitiveKind,
    /// Primitives: the size a new one is placed at, mm.
    pub size: f64,
    /// How far an addition rounds into the field, mm (Primitives, Spline
    /// Sweep, Lathe).
    pub blend: f64,
    /// Take away instead of adding (Ctrl + Enter inverts).
    pub subtract: bool,
    /// Spline Sweep: the profile.
    pub profile: SweepProfile,
    /// Spline Sweep: the circle's radius, mm.
    pub radius: f64,
    /// Spline Sweep: the rectangle's width and height, mm.
    pub width: f64,
    /// Spline Sweep: the rectangle's height, mm.
    pub height: f64,
    /// Extract Shell: the thickness, mm.
    pub thickness: f64,
    /// Extract Shell: the side.
    pub side: ShellSide,
    /// Hollow: the wall's thickness, mm (0.0.24).
    pub wall: f64,
    /// Hollow and Lattice Infill: how far over the part's profile's
    /// maximum wall a section may read, mm; at least half a voxel (0.0.32;
    /// Lattice Infill 0.0.33).
    pub tolerance: f64,
    /// Lattice Infill: which lattice (0.0.25).
    pub lattice: LatticeKind,
    /// Lattice Infill: a cell's size, mm.
    pub cell: f64,
    /// Lattice Infill: the sheet's wall, mm.
    pub lattice_wall: f64,
    /// Lattice Infill: the solid shell, mm; 0 for openwork.
    pub shell: f64,
    /// Lattice Infill: the grading axis.
    pub grade: GradeAxis,
    /// Lattice Infill: the wall at the far end when graded, mm.
    pub end_wall: f64,
    /// Lattice Infill: the steepest grading, % of the thinner wall per
    /// mm (0.0.27), when the part's profile sets none.
    pub max_grading_pct: f64,
    /// 0.0.25–0.0.26's Max Grading, mm of wall per 10 mm: read from old
    /// settings and converted ([`ConstructValues::converted`]), never
    /// written.
    #[serde(skip_serializing)]
    pub max_grading: Option<f64>,
}

impl Default for ConstructValues {
    fn default() -> Self {
        Self {
            primitive: PrimitiveKind::Sphere,
            size: 10.0,
            blend: 1.0,
            subtract: false,
            profile: SweepProfile::Circle,
            radius: 1.5,
            width: 3.0,
            height: 1.5,
            thickness: 2.0,
            side: ShellSide::Out,
            wall: 2.0,
            tolerance: 0.1,
            lattice: LatticeKind::Gyroid,
            cell: 8.0,
            lattice_wall: 1.0,
            shell: 2.0,
            grade: GradeAxis::Off,
            end_wall: 1.5,
            max_grading_pct: 5.0,
            max_grading: None,
        }
    }
}

/// Blender's Zero Weights, as saved.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZeroWeights {
    /// Every point coloured.
    #[default]
    None,
    /// Points with no weight in the active group black.
    Active,
    /// Points with no weight in any group black.
    All,
}

impl From<ZeroWeights> for werks_render::mesh::ZeroWeights {
    fn from(z: ZeroWeights) -> Self {
        match z {
            ZeroWeights::None => Self::None,
            ZeroWeights::Active => Self::Active,
            ZeroWeights::All => Self::All,
        }
    }
}

fn full_weight() -> f32 {
    1.0
}

/// Make VDM's plane width to start, mm.
fn default_vdm_size() -> f64 {
    20.0
}

/// Graft's blend radius to start, mm.
fn default_graft_blend() -> f64 {
    0.5
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            performance: Default::default(),
            panel_side: PanelSide::default(),
            panel_tab: 0,
            panel_open: false,
            panel_layouts: BTreeMap::new(),
            show_axes: true,
            pivot_point: crate::pivot::PivotPoint::MedianPoint,
            show_objects: true,
            display: DisplayMode::default(),
            shading: Shading::default(),
            xray: false,
            file_units: FileUnits::default(),
            show_statistics: true,
            smooth_angle: smooth_angle(),
            export_format: String::new(),
            export_active_only: false,
            pen: PenSettings::default(),
            brushes: BTreeMap::new(),
            dyntopo: DetailSettings::default(),
            symmetry: Default::default(),
            wrap: WrapSettings::default(),
            trim: crate::trim::TrimValues::default(),
            insert: crate::insert::InsertValues::default(),
            curve: crate::curve_insert::CurveValues::default(),
            vdm_size: default_vdm_size(),
            graft_blend: default_graft_blend(),
            mask_from: Default::default(),
            select: SelectValues::default(),
            group_weight: 1.0,
            show_weights: false,
            zero_weights: ZeroWeights::None,
            construct: ConstructValues::default(),
            autosave_minutes: DEFAULT_AUTOSAVE_MINUTES,
            image: ImageValues::default(),
            boolean: BooleanValues::default(),
            modifiers: BTreeMap::new(),
            keymap: crate::keymap::Preset::default(),
        }
    }
}

impl Settings {
    /// Brush `kind`'s settings: as changed, else its own defaults.
    pub fn brush(&self, kind: BrushKind) -> BrushSettings {
        self.brushes
            .get(kind.name())
            .cloned()
            .unwrap_or_else(|| BrushSettings::for_kind(kind))
    }

    /// Modifier `kind`'s values last typed, else its own start.
    pub fn modifier_values(
        &self,
        kind: werks_mesh::modifier::Kind,
    ) -> werks_mesh::modifier::Values {
        self.modifiers
            .get(kind.name())
            .filter(|v| v.kind() == kind)
            .cloned()
            .unwrap_or_else(|| kind.values())
    }

    /// Keeps `values` as their kind's last typed (a bound rest shape is not
    /// kept).
    pub fn set_modifier_values(&mut self, values: &werks_mesh::modifier::Values) {
        let mut v = values.clone();
        if let werks_mesh::modifier::Values::CorrectiveSmooth(c) = &mut v {
            c.bound.clear();
            c.rest = werks_mesh::modifier::Rest::Original;
        }
        // Objects named and a binding belong to the stack, not the settings.
        match &mut v {
            werks_mesh::modifier::Values::SurfaceDeform(d) => {
                d.binding = Default::default();
                d.target.clear();
            }
            werks_mesh::modifier::Values::Shrinkwrap(w) => w.target.clear(),
            werks_mesh::modifier::Values::SurfaceArray(a) => {
                a.source.clear();
                a.group.clear();
            }
            werks_mesh::modifier::Values::Boolean(b) => b.cutters.clear(),
            _ => {}
        }
        self.modifiers.insert(v.kind().name().to_owned(), v);
    }

    /// Keeps brush `kind`'s settings.
    pub fn set_brush(&mut self, kind: BrushKind, settings: BrushSettings) {
        self.brushes.insert(kind.name().to_owned(), settings);
    }

    /// Loads settings from `config_dir`, or defaults if absent or invalid.
    pub fn load(config_dir: &Path) -> Self {
        std::fs::read_to_string(config_dir.join(FILE))
            .ok()
            .and_then(|text| toml::from_str::<Self>(&text).ok())
            .map(|mut s| {
                s.construct = s.construct.converted();
                s
            })
            .unwrap_or_default()
    }

    /// Saves settings to `config_dir`. Failures are logged, not fatal.
    pub fn save(&self, config_dir: &Path) {
        let result = toml::to_string(self)
            .map_err(|e| e.to_string())
            .and_then(|text| {
                std::fs::write(config_dir.join(FILE), text).map_err(|e| e.to_string())
            });
        if let Err(e) = result {
            log::warn!("could not save settings: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "sculptwerks-settings-{name}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_old_max_grading_is_converted() {
        // 0.5 mm per 10 mm on a 1 mm wall is 5% of it per mm.
        let text = "[construct]\nlattice_wall = 1.0\nmax_grading = 0.5\n";
        let dir = scratch("old_grading");
        std::fs::write(dir.join(FILE), text).unwrap();
        let s = Settings::load(&dir);
        assert!((s.construct.max_grading_pct - 5.0).abs() < 1e-9);
        assert_eq!(s.construct.max_grading, None);
        assert!(!toml::to_string(&s).unwrap().contains("max_grading ="));
    }

    #[test]
    fn round_trip_and_defaults() {
        let d = scratch("trip");
        let s = Settings {
            panel_side: PanelSide::Left,
            panel_tab: 2,
            panel_open: true,
            show_axes: false,
            pivot_point: crate::pivot::PivotPoint::ActiveElement,
            display: DisplayMode::Wireframe,
            shading: Shading::Smooth,
            xray: true,
            file_units: FileUnits::Custom(Units::In),
            show_statistics: false,
            smooth_angle: 45.0,
            export_format: "obj".into(),
            export_active_only: true,
            pen: PenSettings {
                spacing: 25.0,
                ..PenSettings::default()
            },
            ..Settings::default()
        };
        let mut s = s;
        s.performance.gpu = "Vulkan/10de:1f91/0000:01:00.0".into();
        s.performance.surface = 7_000_000;
        s.performance.detail = 16_000_000;
        s.performance.volume_edge = 512;
        s.performance.undo_mib = 768;
        let mut clay = BrushSettings::for_kind(BrushKind::Clay);
        clay.radius_px = 80.0;
        clay.falloff = werks_brush::settings::falloff_preset("Sharp");
        s.set_brush(BrushKind::Clay, clay.clone());
        s.dyntopo.on = true;
        s.dyntopo.relative_px = 8.0;
        s.symmetry.mirror[0] = true;
        s.symmetry.radial = true;
        s.symmetry.count = 12;
        s.mask_from.factor = 2.5;
        s.select.lasso_mode = SelectMode::Intersect;
        s.select.circle_diameter = 80.0;
        s.save(&d);
        let back = Settings::load(&d);
        assert_eq!(back, s);
        assert_eq!(back.brush(BrushKind::Clay), clay);
        assert_eq!(
            back.brush(BrushKind::Grab),
            BrushSettings::for_kind(BrushKind::Grab)
        );
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn missing_keys_take_their_defaults() {
        let s: Settings = toml::from_str("panel_side = \"left\"").unwrap();
        assert_eq!(s.panel_side, PanelSide::Left);
        assert!(s.show_axes && s.show_objects);
        assert_eq!(s.shading, Shading::Matcap);
        assert!(s.show_statistics);
        assert_eq!(s.smooth_angle, 30.0);
        assert_eq!(s.pen, PenSettings::default());
        assert_eq!(s.file_units.mm_per_unit(), 1.0);
        assert_eq!(FileUnits::Blender.mm_per_unit(), 1000.0);
        assert_eq!(FileUnits::Custom(Units::In).mm_per_unit(), 25.4);
    }

    #[test]
    fn boolean_choices() {
        use werks_boolean::boolean::Operation;
        let mut v = BooleanValues::default();
        assert_eq!(
            (v.operation(), v.hide_cutters),
            (Operation::Difference, true)
        );
        v.operation = 0;
        assert_eq!(v.operation(), Operation::Union);
        assert_eq!(v.combine(), werks_volume::boolean::Combine::Union);
        let back: Settings = toml::from_str("[boolean]\noperation = 2\n").unwrap();
        assert_eq!(back.boolean.operation(), Operation::Intersect);
        assert!(back.boolean.hide_cutters, "a missing key takes its default");
    }

    #[test]
    fn image_choices() {
        use werks_render::export::{Background, Size};
        let mut v = ImageValues::default();
        assert_eq!((v.size(), v.overlays, v.quality), (Size::Canvas, false, 92));
        v.size = 3;
        assert_eq!(v.size(), Size::Custom(1920, 1080));
        v.background = 2;
        assert_eq!(v.background(false), Background::Transparent);
        assert_eq!(v.background(true), Background::AsCanvas, "JPG has no alpha");
    }

    #[test]
    fn an_unreadable_file_gives_defaults() {
        let d = scratch("bad");
        std::fs::write(d.join(FILE), "not = [toml").unwrap();
        assert_eq!(Settings::load(&d), Settings::default());
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn modifier_values_keep_through_the_settings_file() {
        use werks_mesh::modifier::{Kind, Values};
        let mut s = Settings::default();
        let mut v = Kind::Displace.values();
        if let Values::Displace(d) = &mut v {
            d.strength = 3.5;
            d.refine_to = 0.25;
        }
        s.set_modifier_values(&v);
        s.set_modifier_values(&Kind::Array.values());
        let text = toml::to_string(&s).unwrap();
        let back: Settings = toml::from_str(&text).unwrap();
        assert_eq!(back.modifier_values(Kind::Displace), v);
        assert_eq!(back.modifier_values(Kind::Cast), Kind::Cast.values());
    }

    #[test]
    fn trim_values_round_trip_and_default_for_older_files() {
        let mut s = Settings::default();
        s.trim.mode = crate::trim::TrimMode::Extrude;
        s.trim.depth = 2.5;
        let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.trim, s.trim);
        let old: Settings = toml::from_str("panel_side = \"left\"").unwrap();
        assert_eq!(old.trim, crate::trim::TrimValues::default());
    }

    #[test]
    fn insert_values_round_trip_and_default_for_older_files() {
        let mut s = Settings::default();
        s.insert.part = "Bead.glb".into();
        s.insert.scale = 0.5;
        s.insert.turn = 45.0;
        s.insert.offset = -0.25;
        let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.insert, s.insert);
        let old: Settings = toml::from_str("panel_side = \"left\"").unwrap();
        assert_eq!(old.insert, crate::insert::InsertValues::default());
    }

    #[test]
    fn the_vdm_size_round_trips_and_defaults_for_older_files() {
        let s = Settings {
            vdm_size: 12.5,
            ..Default::default()
        };
        let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.vdm_size, 12.5);
        let old: Settings = toml::from_str("panel_side = \"left\"").unwrap();
        assert_eq!(old.vdm_size, 20.0);
    }

    #[test]
    fn curve_values_round_trip_and_default_for_older_files() {
        let mut s = Settings::default();
        s.curve.kind = crate::curve_insert::CurveKind::Links;
        s.curve.spacing = -0.5;
        s.curve.closed = true;
        let back: Settings = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.curve, s.curve);
        let old: Settings = toml::from_str("panel_side = \"left\"").unwrap();
        assert_eq!(old.curve, crate::curve_insert::CurveValues::default());
    }
}
