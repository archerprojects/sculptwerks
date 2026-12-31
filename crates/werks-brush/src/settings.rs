//! SculptWerks — brush settings | v0.0.48 | Monday 14 December 2026
//!
//! What every brush is set by (production notes §4.2, the brush engine):
//! its radius, on the screen in pixels or in the scene in millimetres; its
//! strength; its falloff, an editable curve from the brush's edge to its
//! centre; dab spacing; Accumulate; Front Faces Only; the normal-sampling
//! radius; the plane offset and trim; and whether pressure sets the size,
//! the strength, or both (§4.3). Each brush keeps its own, as Blender's do.
//!
//! **Dynamic topology** ([`DetailSettings`], one set for every brush, as
//! Blender's): on or off, and the detail size, the longest edge a brush
//! leaves under it: in pixels on the screen (Relative, Blender's default
//! of 12), in millimetres (Constant), or a part of the brush's radius
//! (Brush); and the topology rake.
//!
//! **Stroke modes** ([`StrokeMode`], 0.0.12): Space, Dots, Drag Dot, Drag
//! Rect, Line and Curve, as Blender's; and the **tip**: an alpha or a
//! vector displacement map (`alpha.rs`), turned by an angle, with the
//! stroke, or tiled.
//!
//! **Auto-masking** (per brush, production notes §4.2): Connected leaves
//! alone what is not joined to the surface under the brush within its
//! radius; Cavity holds the hollows (or, inverted, only them); Normal leaves
//! alone points turned more than a limit from the surface's direction where
//! the stroke began; Vertex Group (0.0.14) holds each point by one less its
//! weight in the named group, a point not in it held fully.
//!
//! **Volume brushes** (0.0.16, M06): Build, Muddy, Voxel Clay, Volume Fill,
//! Extrude, Spikes and Snake work on a volume object's field
//! ([`BrushKind::is_volume`], `volume.rs`); they take the radius, strength,
//! falloff, spacing and pressure as the others, and the blend radius their
//! additions are rounded in by ([`BrushSettings::blend`]).
//!
//! **Scene Project** (0.0.44, M11) moves the points under it toward the
//! other objects' surfaces by the Project's mode, Max Distance and Offset
//! (`project.rs`); **Shrinkwrap Mode** ([`WrapSettings`], one set for every
//! surface brush, as dynamic topology) puts every point a brush moves on a
//! target object.
//!
//! **Accumulate.** Off, the brush finds its direction (the area normal) and
//! its plane on the surface as it was when the stroke began, so going over
//! a place again in one stroke does not tip it further; on, on the surface
//! as it is under each dab.

use serde::{Deserialize, Serialize};
use werks_input::curve::PressureCurve;
use werks_mesh::modifier::WrapMode;

/// The brushes built so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BrushKind {
    /// Raises the surface along its normal (Ctrl lowers it).
    Draw,
    /// Fills toward a plane above the surface before building up (Ctrl
    /// cuts into it).
    Clay,
    /// Evens out the surface.
    Smooth,
    /// Moves the part of the surface under the brush with the pointer.
    Grab,
    /// Paints the sculpt mask (Ctrl clears it).
    Mask,
    /// Clay with a square tip, building up wherever it passes.
    ClayBuildup,
    /// Clay with a square tip turned along the stroke, trimmed to the plane.
    ClayStrips,
    /// Clay with a round tip, trimmed both ways to the plane: laid tubes.
    ClayTubes,
    /// Presses the surface toward a plane tilted along the stroke, as a
    /// thumb in clay.
    ClayThumb,
    /// Raises to a set height and no further (Ctrl lowers).
    Layer,
    /// Each point along its own normal (Ctrl deflates).
    Inflate,
    /// Raises and swells outward from the centre (Ctrl sinks).
    Blob,
    /// Cuts a groove and pinches toward it (Ctrl raises a ridge).
    Crease,
    /// Draw measured on the surface as the stroke began, with a sharp
    /// falloff, so its edge stays crisp.
    DrawSharp,
    /// Carves a groove with a hard pinch (Ctrl raises).
    DamStandard,
    /// Toward the area's plane from both sides (Ctrl: away from it).
    Flatten,
    /// Raises what is below the plane to it (Ctrl: deepens).
    Fill,
    /// Lowers what is above the plane to it (Ctrl: raises peaks).
    Scrape,
    /// Flattens while holding edges and creases.
    Polish,
    /// Scrapes to two planes meeting at an angle along the stroke: a bevel
    /// (Ctrl: a valley).
    MultiplaneScrape,
    /// Grab by regularized Kelvinlets: an elastic pull, or scale or twist.
    ElasticGrab,
    /// Pulls the surface out along the pointer, adding triangles with
    /// dynamic topology on.
    SnakeHook,
    /// Bends a limb about joints found along the surface from the brush.
    Pose,
    /// Bends, expands, inflates, grabs, twists or smooths an open edge.
    Boundary,
    /// Pushes the surface along the stroke.
    Nudge,
    /// Turns the part under the brush about its normal with the pointer.
    Rotate,
    /// Pushes along the stroke while flattening, as a thumb drawn across.
    Thumb,
    /// Evens the triangles without changing the form (Relax), or slides
    /// them along the stroke (Slide).
    Relax,
    /// Smooths and keeps the volume (HC Laplacian).
    SurfaceSmooth,
    /// Volume: adds rounded volume along the stroke (Ctrl removes).
    Build,
    /// Volume: Build with rough, flattened daubs lying on the surface (Ctrl
    /// removes).
    Muddy,
    /// Volume: fills toward the area's plane, a slab within the brush.
    VoxelClay,
    /// Volume: fills only what lies below the area's plane.
    VolumeFill,
    /// Volume: pushes the field outward along the area normal.
    Extrude,
    /// Volume: cones along the normal (Ctrl cuts them in).
    Spikes,
    /// Volume: a tube pulled out along the pointer's move (Ctrl cuts a
    /// channel).
    Snake,
    /// Moves the surface toward the other objects' surfaces (0.0.44).
    SceneProject,
    /// Draw stamping its alpha's shape, placed by a drag (0.0.48).
    Stamp,
    /// Draw stamping a vector displacement map, placed by a drag (0.0.48).
    VectorDisplacement,
}

/// Elastic Grab's deformations (regularized Kelvinlets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ElasticMode {
    /// An elastic pull.
    #[default]
    Grab,
    /// A pull that falls off faster (two scales).
    BiScale,
    /// A pull that falls off faster still (three scales).
    TriScale,
    /// Swells or shrinks about the centre.
    Scale,
    /// Twists about the view's axis.
    Twist,
}

/// How a stroke lays its dabs (production notes §4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StrokeMode {
    /// Dabs at the spacing along the stroke.
    #[default]
    Space,
    /// A dab at every sample.
    Dots,
    /// One dab, moved with the pointer until let go.
    DragDot,
    /// One dab where the stroke starts, sized and turned by the pointer.
    DragRect,
    /// Dabs along a straight line from the start to the pointer.
    Line,
    /// Dabs along a curve through points clicked on the canvas.
    Curve,
}

impl StrokeMode {
    /// Every mode, in the order shown.
    pub const ALL: [StrokeMode; 6] = [
        Self::Space,
        Self::Dots,
        Self::DragDot,
        Self::DragRect,
        Self::Line,
        Self::Curve,
    ];

    /// The mode's name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Space => "Space",
            Self::Dots => "Dots",
            Self::DragDot => "Drag Dot",
            Self::DragRect => "Drag Rect",
            Self::Line => "Line",
            Self::Curve => "Curve",
        }
    }

    /// Whether the stroke is laid again from the start at each move, so
    /// dynamic topology stays off.
    pub fn replaces(self) -> bool {
        matches!(self, Self::DragDot | Self::DragRect | Self::Line)
    }
}

/// The Boundary brush's deformations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BoundaryMode {
    /// Rolls the edge about a line inside it.
    #[default]
    Bend,
    /// Pushes the edge outward across the surface.
    Expand,
    /// Along the normals.
    Inflate,
    /// With the pointer.
    Grab,
    /// About the edge loop's axis.
    Twist,
    /// Smooths near the edge.
    Smooth,
}

impl BrushKind {
    /// Every brush, in the order shown.
    pub const ALL: [BrushKind; 39] = [
        Self::Draw,
        Self::Clay,
        Self::Smooth,
        Self::Grab,
        Self::Mask,
        Self::ClayBuildup,
        Self::ClayStrips,
        Self::ClayTubes,
        Self::ClayThumb,
        Self::Layer,
        Self::Inflate,
        Self::Blob,
        Self::Crease,
        Self::DrawSharp,
        Self::DamStandard,
        Self::Flatten,
        Self::Fill,
        Self::Scrape,
        Self::Polish,
        Self::MultiplaneScrape,
        Self::ElasticGrab,
        Self::SnakeHook,
        Self::Pose,
        Self::Boundary,
        Self::Nudge,
        Self::Rotate,
        Self::Thumb,
        Self::Relax,
        Self::SurfaceSmooth,
        Self::Build,
        Self::Muddy,
        Self::VoxelClay,
        Self::VolumeFill,
        Self::Extrude,
        Self::Spikes,
        Self::Snake,
        Self::SceneProject,
        Self::Stamp,
        Self::VectorDisplacement,
    ];

    /// The brush's name, as the production notes give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Draw => "Draw",
            Self::Clay => "Clay",
            Self::Smooth => "Smooth",
            Self::Grab => "Grab",
            Self::Mask => "Mask",
            Self::ClayBuildup => "Clay Buildup",
            Self::ClayStrips => "Clay Strips",
            Self::ClayTubes => "Clay Tubes",
            Self::ClayThumb => "Clay Thumb",
            Self::Layer => "Layer",
            Self::Inflate => "Inflate",
            Self::Blob => "Blob",
            Self::Crease => "Crease",
            Self::DrawSharp => "Draw Sharp",
            Self::DamStandard => "Dam Standard",
            Self::Flatten => "Flatten",
            Self::Fill => "Fill",
            Self::Scrape => "Scrape",
            Self::Polish => "Polish",
            Self::MultiplaneScrape => "Multiplane Scrape",
            Self::ElasticGrab => "Elastic Grab",
            Self::SnakeHook => "Snake Hook",
            Self::Pose => "Pose",
            Self::Boundary => "Boundary",
            Self::Nudge => "Nudge",
            Self::Rotate => "Rotate",
            Self::Thumb => "Thumb",
            Self::Relax => "Relax",
            Self::SurfaceSmooth => "Surface Smooth",
            Self::Build => "Build",
            Self::Muddy => "Muddy",
            Self::VoxelClay => "Voxel Clay",
            Self::VolumeFill => "Volume Fill",
            Self::Extrude => "Extrude",
            Self::Spikes => "Spikes",
            Self::Snake => "Snake",
            Self::SceneProject => "Scene Project",
            Self::Stamp => "Stamp",
            Self::VectorDisplacement => "Vector Displacement",
        }
    }

    /// The brush of a tool name.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }

    /// Whether dynamic topology adds and removes triangles under it (Grab
    /// moves what is there, as Blender's does).
    pub fn changes_topology(self) -> bool {
        !self.captures() && self != Self::Mask && !self.is_volume()
    }

    /// Whether the brush works on a volume object's field (`volume.rs`).
    pub fn is_volume(self) -> bool {
        matches!(
            self,
            Self::Build
                | Self::Muddy
                | Self::VoxelClay
                | Self::VolumeFill
                | Self::Extrude
                | Self::Spikes
                | Self::Snake
        )
    }

    /// Whether the brush takes the points where the stroke starts and moves
    /// them with the pointer, rather than dab by dab.
    pub fn captures(self) -> bool {
        matches!(
            self,
            Self::Grab | Self::ElasticGrab | Self::Pose | Self::Boundary | Self::Rotate
        )
    }

    /// Whether the brush paints the mask rather than moving points.
    pub fn paints_mask(self) -> bool {
        self == Self::Mask
    }
}

/// How the radius is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RadiusUnit {
    /// Pixels on the screen: the brush covers less of a model seen close.
    #[default]
    Screen,
    /// Millimetres in the scene, wherever it is seen from.
    Scene,
}

/// The falloff presets: curves from the brush's edge (x = 0) to its
/// centre (x = 1).
pub const FALLOFFS: [(&str, &[[f32; 2]]); 6] = [
    (
        "Smooth",
        &[
            [0.0, 0.0],
            [0.25, 0.156],
            [0.5, 0.5],
            [0.75, 0.844],
            [1.0, 1.0],
        ],
    ),
    (
        "Sphere",
        &[
            [0.0, 0.0],
            [0.1, 0.436],
            [0.25, 0.661],
            [0.5, 0.866],
            [0.75, 0.968],
            [1.0, 1.0],
        ],
    ),
    (
        "Root",
        &[
            [0.0, 0.0],
            [0.1, 0.316],
            [0.25, 0.5],
            [0.5, 0.707],
            [1.0, 1.0],
        ],
    ),
    (
        "Sharp",
        &[
            [0.0, 0.0],
            [0.25, 0.0625],
            [0.5, 0.25],
            [0.75, 0.5625],
            [1.0, 1.0],
        ],
    ),
    ("Linear", &[[0.0, 0.0], [1.0, 1.0]]),
    ("Constant", &[[0.0, 1.0], [1.0, 1.0]]),
];

/// A falloff preset's curve.
pub fn falloff_preset(name: &str) -> PressureCurve {
    FALLOFFS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or_else(PressureCurve::default, |(_, p)| PressureCurve {
            points: p.to_vec(),
        })
}

/// One brush's settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrushSettings {
    /// Radius on the screen, pixels.
    pub radius_px: f32,
    /// Radius in the scene, mm.
    pub radius_mm: f32,
    /// Which radius is used.
    pub unit: RadiusUnit,
    /// Strength, 0 to 1.
    pub strength: f32,
    /// The falloff, from the edge (x = 0) to the centre (x = 1).
    pub falloff: PressureCurve,
    /// Distance between dabs, % of the radius.
    pub spacing: f32,
    /// The direction and plane follow the surface as it changes (see the
    /// module notes).
    pub accumulate: bool,
    /// Only points facing the camera move.
    pub front_faces_only: bool,
    /// How far round the centre the surface's direction is sampled, as a
    /// part of the radius.
    pub normal_radius: f32,
    /// Where the plane sits (Clay): −1 to 1, a part of the radius above
    /// the surface's own offset.
    pub plane_offset: f32,
    /// Points farther from the plane than this part of the radius are left
    /// alone (Clay), when on.
    pub plane_trim: f32,
    /// Whether the plane trim is on.
    pub use_plane_trim: bool,
    /// Pressure sets the size.
    pub pressure_size: bool,
    /// Pressure sets the strength.
    pub pressure_strength: bool,
    /// Auto-masking: only the surface joined to the point under the brush.
    pub auto_connected: bool,
    /// Auto-masking: hollows held.
    pub auto_cavity: bool,
    /// How strongly hollows are held.
    pub cavity_factor: f32,
    /// Only hollows move, the rest held.
    pub cavity_invert: bool,
    /// Auto-masking: points turned from the stroke's starting direction
    /// held.
    pub auto_normal: bool,
    /// The turn within which points move freely, degrees.
    pub normal_limit: f32,
    /// The turn over which they are held fully, degrees.
    pub normal_falloff: f32,
    /// Auto-masking by vertex group: the group's name; empty for none.
    pub auto_group: String,
    /// A square tip, turned along the stroke.
    pub square: bool,
    /// Layer: the height it raises to, as a part of the radius.
    pub height: f32,
    /// Crease, Dam Standard, Blob: how strongly points pinch toward the
    /// stroke (Blob: swell from it), 0–1.
    pub pinch: f32,
    /// Multiplane Scrape: the angle between its two planes, degrees.
    pub plane_angle: f32,
    /// Polish: how strongly edges and creases are held, 0–1.
    pub edge_hold: f32,
    /// Elastic Grab's deformation.
    pub elastic: ElasticMode,
    /// Elastic Grab: how much volume is kept, 0–0.5 (Poisson's ratio).
    pub volume: f32,
    /// Pose: how many joints along the limb.
    pub segments: u32,
    /// Pose: the joints set farther in, as a part of the radius.
    pub pose_offset: f32,
    /// Boundary's deformation.
    pub boundary: BoundaryMode,
    /// Relax: slide the triangles along the stroke instead.
    pub slide: bool,
    /// Surface Smooth: how much each pass pulls back toward the start, 0–1
    /// (HC's alpha).
    pub hc_alpha: f32,
    /// Surface Smooth: how much each pass pushes back its neighbours'
    /// shrinking, 0–1 (HC's beta).
    pub hc_beta: f32,
    /// Surface Smooth: passes per dab.
    pub passes: u32,
    /// How the stroke lays its dabs.
    pub stroke: StrokeMode,
    /// The tip image by name (a made alpha or a file in the library's
    /// alphas folder); empty for none.
    pub alpha: String,
    /// Volume brushes: the radius their additions are rounded into the
    /// surface over, % of the brush radius.
    pub blend: f32,
    /// The tip turned, degrees.
    pub alpha_angle: f32,
    /// The tip turns with the stroke.
    pub alpha_follow: bool,
    /// The tip repeats across the surface, a tile two radii wide, fixed to
    /// the scene rather than the dab.
    pub alpha_tiled: bool,
    /// Scene Project: how a point finds its place on the targets.
    pub project_mode: WrapMode,
    /// Scene Project: points further than this from their place stay put,
    /// mm; 0 for no limit.
    pub project_max_distance: f32,
    /// Scene Project: left this far off the targets along their normal, mm.
    pub project_offset: f32,
}

impl Default for BrushSettings {
    fn default() -> Self {
        Self {
            radius_px: 50.0,
            radius_mm: 10.0,
            unit: RadiusUnit::Screen,
            strength: 0.5,
            falloff: falloff_preset("Smooth"),
            spacing: 10.0,
            accumulate: false,
            front_faces_only: false,
            normal_radius: 0.5,
            plane_offset: 0.0,
            plane_trim: 0.5,
            use_plane_trim: false,
            pressure_size: false,
            pressure_strength: true,
            auto_connected: false,
            auto_cavity: false,
            cavity_factor: 1.0,
            cavity_invert: false,
            auto_normal: false,
            normal_limit: 20.0,
            normal_falloff: 25.0,
            auto_group: String::new(),
            square: false,
            height: 0.3,
            pinch: 0.5,
            plane_angle: 60.0,
            edge_hold: 1.0,
            elastic: ElasticMode::Grab,
            volume: 0.4,
            segments: 1,
            pose_offset: 0.0,
            boundary: BoundaryMode::Bend,
            slide: false,
            hc_alpha: 0.5,
            hc_beta: 0.5,
            passes: 4,
            stroke: StrokeMode::Space,
            alpha: String::new(),
            blend: 25.0,
            alpha_angle: 0.0,
            alpha_follow: false,
            alpha_tiled: false,
            project_mode: WrapMode::Nearest,
            project_max_distance: 0.0,
            project_offset: 0.0,
        }
    }
}

impl BrushSettings {
    /// The settings a brush starts with.
    pub fn for_kind(kind: BrushKind) -> Self {
        let base = Self::default();
        match kind {
            BrushKind::Draw | BrushKind::Clay => base,
            BrushKind::Smooth => Self {
                strength: 0.5,
                ..base
            },
            BrushKind::Grab => Self {
                strength: 1.0,
                pressure_strength: false,
                ..base
            },
            BrushKind::Mask => Self {
                strength: 1.0,
                ..base
            },
            BrushKind::ClayBuildup => Self {
                square: true,
                accumulate: true,
                ..base
            },
            BrushKind::ClayStrips => Self {
                square: true,
                use_plane_trim: true,
                ..base
            },
            BrushKind::ClayTubes => Self {
                use_plane_trim: true,
                falloff: falloff_preset("Sphere"),
                ..base
            },
            BrushKind::ClayThumb | BrushKind::Layer | BrushKind::Inflate | BrushKind::Blob => base,
            BrushKind::Crease => Self {
                falloff: falloff_preset("Sharp"),
                ..base
            },
            BrushKind::DrawSharp => Self {
                falloff: falloff_preset("Sharp"),
                ..base
            },
            BrushKind::DamStandard => Self {
                falloff: falloff_preset("Sharp"),
                pinch: 1.0,
                ..base
            },
            BrushKind::Flatten | BrushKind::Fill | BrushKind::Scrape | BrushKind::Polish => base,
            BrushKind::MultiplaneScrape => Self {
                square: true,
                ..base
            },
            BrushKind::ElasticGrab
            | BrushKind::Pose
            | BrushKind::Boundary
            | BrushKind::Rotate
            | BrushKind::SnakeHook => Self {
                strength: 1.0,
                pressure_strength: false,
                pinch: 0.0,
                ..base
            },
            BrushKind::Nudge | BrushKind::Thumb | BrushKind::Relax | BrushKind::SurfaceSmooth => {
                base
            }
            BrushKind::Build
            | BrushKind::Muddy
            | BrushKind::VoxelClay
            | BrushKind::VolumeFill
            | BrushKind::Extrude => base,
            BrushKind::Spikes => Self {
                spacing: 100.0,
                ..base
            },
            BrushKind::Snake => Self {
                pressure_strength: false,
                blend: 15.0,
                ..base
            },
            BrushKind::SceneProject => base,
            // One tip placed by a drag, its image alone giving the shape.
            BrushKind::Stamp => Self {
                stroke: StrokeMode::DragRect,
                falloff: falloff_preset("Constant"),
                strength: 1.0,
                alpha: "Rings".into(),
                ..base
            },
            BrushKind::VectorDisplacement => Self {
                stroke: StrokeMode::DragRect,
                falloff: falloff_preset("Constant"),
                strength: 1.0,
                alpha: "Horn".into(),
                ..base
            },
        }
    }

    /// The falloff at a distance `d` from the centre, as a part of the
    /// radius: 1 at the centre, 0 at and past the edge.
    pub fn fade(&self, d: f64) -> f64 {
        if d >= 1.0 {
            return 0.0;
        }
        f64::from(self.falloff.eval((1.0 - d.max(0.0)) as f32))
    }
}

/// How the detail size is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DetailMode {
    /// Pixels on the screen: finer where the model is seen close.
    #[default]
    Relative,
    /// Millimetres, wherever it is seen from.
    Constant,
    /// A part of the brush's radius.
    Brush,
}

/// Dynamic topology's settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DetailSettings {
    /// Dynamic topology is on.
    pub on: bool,
    /// How the detail size is measured.
    pub mode: DetailMode,
    /// Relative: the longest edge, screen pixels.
    pub relative_px: f32,
    /// Constant: the longest edge, mm.
    pub constant_mm: f32,
    /// Brush: the longest edge, % of the radius.
    pub brush_percent: f32,
    /// Topology rake, 0 to 1.
    pub rake: f32,
}

impl Default for DetailSettings {
    fn default() -> Self {
        Self {
            on: false,
            mode: DetailMode::Relative,
            relative_px: 12.0,
            constant_mm: 0.5,
            brush_percent: 25.0,
            rake: 0.0,
        }
    }
}

impl DetailSettings {
    /// The longest edge, mm, for a brush of `radius` mm where a pixel is
    /// `mm_per_pixel`.
    pub fn edge(&self, radius: f64, mm_per_pixel: f64) -> f64 {
        match self.mode {
            DetailMode::Relative => f64::from(self.relative_px.max(0.5)) * mm_per_pixel,
            DetailMode::Constant => f64::from(self.constant_mm.max(1e-4)),
            DetailMode::Brush => radius * f64::from(self.brush_percent.clamp(1.0, 100.0)) / 100.0,
        }
    }
}

/// Shrinkwrap Mode's settings (0.0.44): one set for every surface brush.
/// The target is the session's, by object name, kept by the app.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WrapSettings {
    /// Shrinkwrap Mode is on.
    pub on: bool,
    /// How a point finds its place on the target.
    pub mode: WrapMode,
    /// Points further than this from their place stay put, mm; 0 for no
    /// limit.
    pub max_distance: f32,
    /// Left this far off the target along its normal, mm.
    pub offset: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falloffs_run_from_full_at_the_centre_to_none_at_the_edge() {
        let b = BrushSettings::default();
        assert!((b.fade(0.0) - 1.0).abs() < 1e-6);
        assert!((b.fade(0.5) - 0.5).abs() < 1e-3);
        assert_eq!(b.fade(1.0), 0.0);
        let mut last = 1.0;
        for i in 0..=20 {
            let f = b.fade(f64::from(i) / 20.0);
            assert!(f <= last + 1e-9, "never rises outward");
            last = f;
        }
        for (name, _) in FALLOFFS {
            let c = falloff_preset(name);
            assert!((c.eval(1.0) - 1.0).abs() < 1e-6, "{name}");
        }
        assert_eq!(falloff_preset("Constant").eval(0.0), 1.0);
    }

    #[test]
    fn brushes_by_name() {
        for k in BrushKind::ALL {
            assert_eq!(BrushKind::of(k.name()), Some(k));
        }
        assert!(!BrushKind::Grab.changes_topology());
        assert!(BrushKind::Build.is_volume() && !BrushKind::Build.changes_topology());
        assert!(!BrushKind::Draw.is_volume());
        assert_eq!(BrushKind::of("Voxel Clay"), Some(BrushKind::VoxelClay));
        assert_eq!(BrushKind::of("Clay Strips"), Some(BrushKind::ClayStrips));
        assert_eq!(BrushKind::of("Pose"), Some(BrushKind::Pose));
        assert_eq!(BrushKind::of("Trim Box"), None);
        let sp = BrushKind::of("Scene Project").expect("built");
        assert!(sp.changes_topology() && !sp.is_volume() && !sp.captures());
    }

    #[test]
    fn detail_sizes() {
        let mut d = DetailSettings::default();
        assert!((d.edge(10.0, 0.1) - 1.2).abs() < 1e-9);
        d.mode = DetailMode::Constant;
        assert!((d.edge(10.0, 0.1) - 0.5).abs() < 1e-6);
        d.mode = DetailMode::Brush;
        assert!((d.edge(10.0, 0.1) - 2.5).abs() < 1e-9);
    }
}
