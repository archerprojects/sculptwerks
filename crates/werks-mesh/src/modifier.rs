//! SculptWerks — the modifier stack as data | v0.0.43 | Monday 7 December 2026
//!
//! Each object carries its modifier stack (production notes §4.4, M10):
//! ordered, non-destructive, each modifier with its own values, its
//! toggles for the canvas, export and the edit cage, and what limits it (a
//! vertex group or the sculpt mask). This file holds the stack as plain
//! data, so the scene, undo, saving and the settings carry it;
//! `werks-modifier` works it out.
//!
//! Every place is in the scene's millimetres. Centres and points a
//! modifier works about are typed into the modifier (or taken from the 3D
//! cursor or the object's origin when asked), so moving the cursor never
//! changes a result.

use serde::{Deserialize, Serialize};

/// An axis of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Axis {
    /// X.
    X,
    /// Y.
    Y,
    /// Z.
    #[default]
    Z,
}

impl Axis {
    /// Every axis, in order.
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    /// The axis's index: X 0, Y 1, Z 2.
    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "X",
            Axis::Y => "Y",
            Axis::Z => "Z",
        }
    }
}

/// What limits a modifier.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "by")]
pub enum Limit {
    /// Nothing: the whole mesh.
    #[default]
    None,
    /// A vertex group: each point by its weight, a point not in it held.
    Group {
        /// The group's name.
        name: String,
    },
    /// The sculpt mask: each point by its free share.
    Mask,
}

/// A falloff from a region's edge (0) to its centre (1), as the brushes'
/// presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Falloff {
    /// Smooth (the default).
    #[default]
    Smooth,
    /// Sphere.
    Sphere,
    /// Root.
    Root,
    /// Sharp.
    Sharp,
    /// Linear.
    Linear,
    /// Constant.
    Constant,
}

impl Falloff {
    /// Every falloff, in order.
    pub const ALL: [Falloff; 6] = [
        Falloff::Smooth,
        Falloff::Sphere,
        Falloff::Root,
        Falloff::Sharp,
        Falloff::Linear,
        Falloff::Constant,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Falloff::Smooth => "Smooth",
            Falloff::Sphere => "Sphere",
            Falloff::Root => "Root",
            Falloff::Sharp => "Sharp",
            Falloff::Linear => "Linear",
            Falloff::Constant => "Constant",
        }
    }

    /// The share at `t`, from the edge (0) to the centre (1).
    pub fn at(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Falloff::Smooth => t * t * (3.0 - 2.0 * t),
            Falloff::Sphere => (1.0 - (1.0 - t) * (1.0 - t)).max(0.0).sqrt(),
            Falloff::Root => t.sqrt(),
            Falloff::Sharp => t * t,
            Falloff::Linear => t,
            Falloff::Constant => {
                if t > 0.0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// Mirror's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MirrorValues {
    /// Mirrored across the plane through the origin square to each axis.
    pub axes: [bool; 3],
    /// The far side cut away first, per axis.
    pub bisect: [bool; 3],
    /// The side cut away is the other one, per axis.
    pub flip: [bool; 3],
    /// Points of the two halves within the merge distance join.
    pub merge: bool,
    /// The merge distance, mm.
    pub merge_distance: f64,
}

impl Default for MirrorValues {
    fn default() -> Self {
        Self {
            axes: [true, false, false],
            bisect: [false; 3],
            flip: [false; 3],
            merge: true,
            merge_distance: 0.001,
        }
    }
}

/// Array's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ArrayValues {
    /// Copies, the original included.
    pub count: u32,
    /// Each copy moved by a share of the mesh's size.
    pub relative: bool,
    /// The share of the size along each axis.
    pub relative_offset: [f64; 3],
    /// Each copy moved by a distance.
    pub constant: bool,
    /// The distance along each axis, mm.
    pub constant_offset: [f64; 3],
    /// Each copy turned about an axis through the centre (a radial array).
    pub radial: bool,
    /// The radial array's axis.
    pub radial_axis: Axis,
    /// The angle the copies span, degrees; 360 spaces them evenly round.
    pub radial_angle: f64,
    /// The radial array's centre, mm.
    pub centre: [f64; 3],
    /// Points of neighbouring copies within the merge distance join.
    pub merge: bool,
    /// The merge distance, mm.
    pub merge_distance: f64,
}

impl Default for ArrayValues {
    fn default() -> Self {
        Self {
            count: 2,
            relative: true,
            relative_offset: [1.0, 0.0, 0.0],
            constant: false,
            constant_offset: [0.0; 3],
            radial: false,
            radial_axis: Axis::Z,
            radial_angle: 360.0,
            centre: [0.0; 3],
            merge: false,
            merge_distance: 0.01,
        }
    }
}

/// Screw's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScrewValues {
    /// The turn of one iteration, degrees.
    pub angle: f64,
    /// The rise along the axis in one iteration, mm.
    pub screw: f64,
    /// The axis, through the centre.
    pub axis: Axis,
    /// Steps in one iteration.
    pub steps: u32,
    /// Iterations.
    pub iterations: u32,
    /// The centre, mm.
    pub centre: [f64; 3],
}

impl Default for ScrewValues {
    fn default() -> Self {
        Self {
            angle: 360.0,
            screw: 0.0,
            axis: Axis::Z,
            steps: 16,
            iterations: 1,
            centre: [0.0; 3],
        }
    }
}

/// Simple Deform's modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DeformMode {
    /// Turned about the axis, more along it.
    #[default]
    Twist,
    /// Curled round the axis.
    Bend,
    /// Scaled across the axis, more along it.
    Taper,
    /// Scaled along the axis, the volume kept.
    Stretch,
}

impl DeformMode {
    /// Every mode, in order.
    pub const ALL: [DeformMode; 4] = [
        DeformMode::Twist,
        DeformMode::Bend,
        DeformMode::Taper,
        DeformMode::Stretch,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            DeformMode::Twist => "Twist",
            DeformMode::Bend => "Bend",
            DeformMode::Taper => "Taper",
            DeformMode::Stretch => "Stretch",
        }
    }

    /// Whether it takes an angle (else a factor).
    pub fn takes_angle(self) -> bool {
        matches!(self, DeformMode::Twist | DeformMode::Bend)
    }
}

/// Simple Deform's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SimpleDeformValues {
    /// The mode.
    pub mode: DeformMode,
    /// Twist and Bend: the angle over the limits, degrees.
    pub angle: f64,
    /// Taper and Stretch: the factor over the limits.
    pub factor: f64,
    /// The axis, through the centre.
    pub axis: Axis,
    /// The part of the mesh's length along the axis worked on, as shares
    /// from its start (0) to its end (1); beyond them it is carried along.
    pub limits: [f64; 2],
    /// The centre, mm.
    pub centre: [f64; 3],
}

impl Default for SimpleDeformValues {
    fn default() -> Self {
        Self {
            mode: DeformMode::Twist,
            angle: 45.0,
            factor: 0.35,
            axis: Axis::Z,
            limits: [0.0, 1.0],
            centre: [0.0; 3],
        }
    }
}

/// Displace's textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Texture {
    /// Value noise in four octaves.
    #[default]
    Noise,
    /// Cells: the distance to the nearest of points scattered one a cell.
    Voronoi,
    /// Rings round the axis of the mapping.
    Rings,
    /// A greyscale image (PNG), projected.
    Image,
}

impl Texture {
    /// Every texture, in order.
    pub const ALL: [Texture; 4] = [
        Texture::Noise,
        Texture::Voronoi,
        Texture::Rings,
        Texture::Image,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Texture::Noise => "Noise",
            Texture::Voronoi => "Voronoi",
            Texture::Rings => "Rings",
            Texture::Image => "Image",
        }
    }
}

/// How an image is laid on the surface (procedural textures need none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mapping {
    /// Projected along X.
    PlanarX,
    /// Projected along Y.
    PlanarY,
    /// Projected along Z.
    PlanarZ,
    /// The three projections blended by the normal.
    Triplanar,
    /// Each point takes the one axis nearest its normal, no blending: for
    /// hard models (Overwatch, Tuesday 1 December 2026).
    #[default]
    Box,
}

impl Mapping {
    /// Every mapping, in order.
    pub const ALL: [Mapping; 5] = [
        Mapping::Box,
        Mapping::Triplanar,
        Mapping::PlanarX,
        Mapping::PlanarY,
        Mapping::PlanarZ,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Mapping::PlanarX => "Planar X",
            Mapping::PlanarY => "Planar Y",
            Mapping::PlanarZ => "Planar Z",
            Mapping::Triplanar => "Triplanar",
            Mapping::Box => "Box",
        }
    }
}

/// Which way Displace pushes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Direction {
    /// Along each point's normal.
    #[default]
    Normal,
    /// Along X.
    X,
    /// Along Y.
    Y,
    /// Along Z.
    Z,
    /// Along a typed direction.
    Custom,
}

impl Direction {
    /// Every direction, in order.
    pub const ALL: [Direction; 5] = [
        Direction::Normal,
        Direction::X,
        Direction::Y,
        Direction::Z,
        Direction::Custom,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Direction::Normal => "Normal",
            Direction::X => "X",
            Direction::Y => "Y",
            Direction::Z => "Z",
            Direction::Custom => "Custom",
        }
    }
}

/// Displace's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplaceValues {
    /// The texture.
    pub texture: Texture,
    /// The image's file, for the Image texture.
    pub image: String,
    /// How the image is laid on (procedural textures ignore it).
    pub mapping: Mapping,
    /// The texture's size: one tile of the image, or the noise's scale,
    /// mm.
    pub size: f64,
    /// The texture moved by this, mm.
    pub offset: [f64; 3],
    /// The push at a texture value of 1, mm.
    pub strength: f64,
    /// The texture value that does not move a point.
    pub midlevel: f64,
    /// Which way it pushes.
    pub direction: Direction,
    /// The typed direction.
    pub custom: [f64; 3],
    /// Edges longer than this are split before displacing, mm; 0 off
    /// (Overwatch, Tuesday 1 December 2026).
    pub refine_to: f64,
}

impl Default for DisplaceValues {
    fn default() -> Self {
        Self {
            texture: Texture::Noise,
            image: String::new(),
            mapping: Mapping::Box,
            size: 10.0,
            offset: [0.0; 3],
            strength: 1.0,
            midlevel: 0.5,
            direction: Direction::Normal,
            custom: [0.0, 0.0, 1.0],
            refine_to: 0.0,
        }
    }
}

/// Cast's shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CastShape {
    /// A sphere.
    #[default]
    Sphere,
    /// A cylinder along Z.
    Cylinder,
    /// A cube.
    Cuboid,
}

impl CastShape {
    /// Every shape, in order.
    pub const ALL: [CastShape; 3] = [CastShape::Sphere, CastShape::Cylinder, CastShape::Cuboid];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            CastShape::Sphere => "Sphere",
            CastShape::Cylinder => "Cylinder",
            CastShape::Cuboid => "Cuboid",
        }
    }
}

/// Cast's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CastValues {
    /// The shape.
    pub shape: CastShape,
    /// How far toward the shape, 0 to 1 (more or less goes past).
    pub factor: f64,
    /// The sphere's or cylinder's radius, mm; 0 the points' mean distance.
    pub radius: f64,
    /// The cube's half size, mm; 0 the points' mean distance.
    pub size: f64,
    /// Which axes are cast.
    pub axes: [bool; 3],
    /// The centre, mm.
    pub centre: [f64; 3],
}

impl Default for CastValues {
    fn default() -> Self {
        Self {
            shape: CastShape::Sphere,
            factor: 0.5,
            radius: 0.0,
            size: 0.0,
            axes: [true; 3],
            centre: [0.0; 3],
        }
    }
}

/// Warp's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WarpValues {
    /// The point pulled from, mm.
    pub from: [f64; 3],
    /// The point pulled to, mm.
    pub to: [f64; 3],
    /// How far round `from` the pull reaches, mm.
    pub radius: f64,
    /// The pull's falloff.
    pub falloff: Falloff,
    /// The pull's strength.
    pub strength: f64,
}

impl Default for WarpValues {
    fn default() -> Self {
        Self {
            from: [0.0; 3],
            to: [0.0, 0.0, 5.0],
            radius: 10.0,
            falloff: Falloff::Smooth,
            strength: 1.0,
        }
    }
}

/// Smooth's methods (MeshForge's Smooth and Denoise, SD-SW-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SmoothMethod {
    /// Each point to its neighbours' average.
    #[default]
    Laplacian,
    /// Laplacian steps forward and back: smooths without shrinking.
    Taubin,
    /// Laplacian with the HC push back.
    Hc,
    /// Two-Step Denoise: sharp edges kept.
    Denoise,
}

impl SmoothMethod {
    /// Every method, in order.
    pub const ALL: [SmoothMethod; 4] = [
        SmoothMethod::Laplacian,
        SmoothMethod::Taubin,
        SmoothMethod::Hc,
        SmoothMethod::Denoise,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            SmoothMethod::Laplacian => "Laplacian",
            SmoothMethod::Taubin => "Taubin",
            SmoothMethod::Hc => "HC",
            SmoothMethod::Denoise => "Denoise",
        }
    }
}

/// Smooth's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmoothValues {
    /// The method.
    pub method: SmoothMethod,
    /// How much of the smoothed move is taken, 0 to 1.
    pub factor: f64,
    /// Steps (Denoise: rounds).
    pub steps: u32,
    /// Taubin's forward factor.
    pub lambda: f64,
    /// Taubin's backward factor.
    pub mu: f64,
    /// HC's push back.
    pub beta: f64,
    /// Denoise's Feature Angle, degrees.
    pub feature_angle: f64,
    /// Open-boundary points stay put.
    pub keep_boundary: bool,
}

impl Default for SmoothValues {
    fn default() -> Self {
        Self {
            method: SmoothMethod::Laplacian,
            factor: 1.0,
            steps: 3,
            lambda: 0.5,
            mu: -0.53,
            beta: 0.5,
            feature_angle: 60.0,
            keep_boundary: true,
        }
    }
}

/// Laplacian Smooth's values: the cotangent Laplacian in Taubin's steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LaplacianSmoothValues {
    /// Steps.
    pub steps: u32,
    /// The forward factor.
    pub lambda: f64,
    /// The backward factor.
    pub mu: f64,
    /// How much of the smoothed move is taken, 0 to 1.
    pub factor: f64,
    /// Open-boundary points stay put.
    pub keep_boundary: bool,
}

impl Default for LaplacianSmoothValues {
    fn default() -> Self {
        Self {
            steps: 10,
            lambda: 0.5,
            mu: -0.53,
            factor: 1.0,
            keep_boundary: true,
        }
    }
}

/// Where Corrective Smooth's rest shape comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Rest {
    /// The object's own points, before the stack.
    #[default]
    Original,
    /// The points as they reached the modifier when Bind was pressed.
    Bound,
}

/// Corrective Smooth's values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CorrectiveSmoothValues {
    /// How much of the correction is taken, 0 to 1.
    pub factor: f64,
    /// Laplacian steps.
    pub steps: u32,
    /// The rest shape.
    pub rest: Rest,
    /// The bound rest shape's points, mm (saved in the file's buffers, not
    /// in its JSON or the settings).
    #[serde(skip)]
    pub bound: Vec<[f32; 3]>,
}

impl Default for CorrectiveSmoothValues {
    fn default() -> Self {
        Self {
            factor: 0.5,
            steps: 5,
            rest: Rest::Original,
            bound: Vec::new(),
        }
    }
}

/// The Boolean modifier's operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BooleanOperation {
    /// The outside of both.
    Union,
    /// The object outside the cutters.
    #[default]
    Difference,
    /// The inside of both.
    Intersect,
}

impl BooleanOperation {
    /// Every operation, in order.
    pub const ALL: [BooleanOperation; 3] = [
        BooleanOperation::Union,
        BooleanOperation::Difference,
        BooleanOperation::Intersect,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            BooleanOperation::Union => "Union",
            BooleanOperation::Difference => "Difference",
            BooleanOperation::Intersect => "Intersect",
        }
    }
}

/// Boolean's values (0.0.40).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BooleanValues {
    /// The operation.
    pub operation: BooleanOperation,
    /// The cutters, by object name, each cut with its own mesh (not its
    /// stack's result; Overwatch, Wednesday 2 December 2026).
    pub cutters: Vec<String>,
}

/// How Shrinkwrap finds each point's place on the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WrapMode {
    /// The target's nearest point.
    #[default]
    Nearest,
    /// Along the point's normal, either way, else the nearest.
    AlongNormal,
}

impl WrapMode {
    /// Every mode, in order.
    pub const ALL: [WrapMode; 2] = [WrapMode::Nearest, WrapMode::AlongNormal];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            WrapMode::Nearest => "Nearest Surface Point",
            WrapMode::AlongNormal => "Along Normal",
        }
    }
}

/// Shrinkwrap's values (0.0.41).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ShrinkwrapValues {
    /// The target, by object name (its own mesh).
    pub target: String,
    /// How a point finds its place.
    pub mode: WrapMode,
    /// Points further than this from their place stay put, mm; 0 no limit.
    pub max_distance: f64,
    /// Left this far off the target along its normal, mm.
    pub offset: f64,
}

/// Surface Deform's binding: each point's triangle of the target (its
/// display triangles), where on it, and how far off it in the triangle's
/// own frame (along its first edge, across it, along its normal); and the
/// target's points and triangles when bound.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Binding {
    /// Each point's triangle.
    pub triangle: Vec<u32>,
    /// Each point's shares of its triangle's corners.
    pub shares: Vec<[f32; 3]>,
    /// Each point's offset from its place on the triangle in the
    /// triangle's frame, mm.
    pub offset: Vec<[f32; 3]>,
    /// The target's points when bound.
    pub target_points: u32,
    /// The target's display triangles when bound.
    pub target_triangles: u32,
}

impl Binding {
    /// Whether nothing is bound.
    pub fn is_empty(&self) -> bool {
        self.triangle.is_empty()
    }
}

/// Surface Deform's values (0.0.41).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceDeformValues {
    /// The target, by object name (its own mesh).
    pub target: String,
    /// How much of the target's change is taken, 0 to 1.
    pub strength: f64,
    /// The binding (saved in the file's buffers, not its JSON).
    #[serde(skip)]
    pub binding: Binding,
}

impl Default for SurfaceDeformValues {
    fn default() -> Self {
        Self {
            target: String::new(),
            strength: 1.0,
            binding: Binding::default(),
        }
    }
}

/// Where Surface Array puts its copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Placement {
    /// Spread evenly over the surface, a spacing apart.
    #[default]
    Scatter,
    /// One at each point of a vertex group.
    GroupPoints,
}

impl Placement {
    /// Every placement, in order.
    pub const ALL: [Placement; 2] = [Placement::Scatter, Placement::GroupPoints];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Placement::Scatter => "Scatter",
            Placement::GroupPoints => "At Group Points",
        }
    }
}

/// Surface Array's values (0.0.41).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SurfaceArrayValues {
    /// The source, by object name (its own mesh, placed by its origin).
    pub source: String,
    /// Where the copies go.
    pub placement: Placement,
    /// Scatter: the least distance between copies, mm.
    pub spacing: f64,
    /// Scatter: the seed, so a spread repeats.
    pub seed: u32,
    /// At Group Points: the vertex group.
    pub group: String,
    /// Each copy's Z turned to the surface's normal.
    pub align: bool,
    /// Each copy moved along the normal, mm.
    pub offset: f64,
    /// Each copy turned about the normal, degrees.
    pub turn: f64,
    /// And by up to this either way at random, degrees.
    pub random_turn: f64,
    /// Each copy scaled at random between these.
    pub scale: [f64; 2],
}

impl Default for SurfaceArrayValues {
    fn default() -> Self {
        Self {
            source: String::new(),
            placement: Placement::Scatter,
            spacing: 5.0,
            seed: 1,
            group: String::new(),
            align: true,
            offset: 0.0,
            turn: 0.0,
            random_turn: 0.0,
            scale: [1.0, 1.0],
        }
    }
}

/// Ring Bend's values (0.0.41): a straight band closed into a ring of an
/// ISO 8653 size (Overwatch, Thursday 3 December 2026).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RingBendValues {
    /// The ring size: its inner circumference, mm (ISO 8653:2016).
    pub size: f64,
    /// The axis the band runs along.
    pub length_axis: Axis,
    /// The axis across its thickness; its lowest face becomes the inside.
    pub thickness_axis: Axis,
}

impl Default for RingBendValues {
    fn default() -> Self {
        Self {
            size: 54.0,
            length_axis: Axis::X,
            thickness_axis: Axis::Z,
        }
    }
}

/// Curve's values (0.0.42): the curve held in the modifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CurveValues {
    /// The points a Catmull-Rom curve runs through, mm.
    pub points: Vec<[f64; 3]>,
    /// The object's axis laid along the curve.
    pub axis: Axis,
}

impl Default for CurveValues {
    fn default() -> Self {
        Self {
            points: vec![[0.0; 3], [10.0, 0.0, 0.0]],
            axis: Axis::X,
        }
    }
}

/// How a Lattice blends its points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LatticeBlend {
    /// Trilinear between the cell's eight points.
    #[default]
    Linear,
    /// Cubic B-spline over the points round it (smoother, approximating).
    Smooth,
}

impl LatticeBlend {
    /// Every blend, in order.
    pub const ALL: [LatticeBlend; 2] = [LatticeBlend::Linear, LatticeBlend::Smooth];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            LatticeBlend::Linear => "Linear",
            LatticeBlend::Smooth => "Smooth",
        }
    }
}

/// Lattice's values (0.0.42): the cage held in the modifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LatticeValues {
    /// Points along X, Y, Z (2 to 16).
    pub resolution: [u32; 3],
    /// How the points blend.
    pub blend: LatticeBlend,
    /// The box the cage was fitted to, mm: where its points rest.
    pub lo: [f64; 3],
    /// Its far corner, mm.
    pub hi: [f64; 3],
    /// The points as moved, X fastest, then Y, then Z, mm.
    pub points: Vec<[f64; 3]>,
}

impl Default for LatticeValues {
    fn default() -> Self {
        let mut v = Self {
            resolution: [2; 3],
            blend: LatticeBlend::Linear,
            lo: [0.0; 3],
            hi: [10.0; 3],
            points: Vec::new(),
        };
        v.points = v.rest();
        v
    }
}

impl LatticeValues {
    /// The points where they rest: a grid over the box.
    pub fn rest(&self) -> Vec<[f64; 3]> {
        let n = self.resolution.map(|r| r.clamp(2, 16) as usize);
        let mut out = Vec::with_capacity(n[0] * n[1] * n[2]);
        for k in 0..n[2] {
            for j in 0..n[1] {
                for i in 0..n[0] {
                    let t = [i, j, k];
                    out.push(std::array::from_fn(|a| {
                        self.lo[a] + (self.hi[a] - self.lo[a]) * t[a] as f64 / (n[a] - 1) as f64
                    }));
                }
            }
        }
        out
    }
}

/// Hook's values (0.0.42).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookValues {
    /// Where the hook holds, mm.
    pub centre: [f64; 3],
    /// Where it has been pulled to, mm.
    pub moved: [f64; 3],
    /// How far round the centre it pulls, mm; 0 pulls every point (limit
    /// it to a vertex group).
    pub radius: f64,
    /// The pull's falloff within the radius.
    pub falloff: Falloff,
    /// The pull's strength.
    pub strength: f64,
}

impl Default for HookValues {
    fn default() -> Self {
        Self {
            centre: [0.0; 3],
            moved: [0.0; 3],
            radius: 0.0,
            falloff: Falloff::Smooth,
            strength: 1.0,
        }
    }
}

/// Smooth by Angle's values (0.0.43).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SmoothByAngleValues {
    /// Edges whose faces meet at more than this are marked sharp, degrees.
    pub angle: f64,
    /// Edges already marked sharp stay sharp.
    pub keep_sharp: bool,
}

impl Default for SmoothByAngleValues {
    fn default() -> Self {
        Self {
            angle: 30.0,
            keep_sharp: true,
        }
    }
}

/// What Weighted Normal weighs each face by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WeightBy {
    /// The face's area.
    #[default]
    FaceArea,
    /// The face's angle at the corner.
    CornerAngle,
    /// Both, multiplied.
    AreaAndAngle,
}

impl WeightBy {
    /// Every choice, in order.
    pub const ALL: [WeightBy; 3] = [
        WeightBy::FaceArea,
        WeightBy::CornerAngle,
        WeightBy::AreaAndAngle,
    ];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            WeightBy::FaceArea => "Face Area",
            WeightBy::CornerAngle => "Corner Angle",
            WeightBy::AreaAndAngle => "Face Area And Angle",
        }
    }
}

/// Weighted Normal's values (0.0.43).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeightedNormalValues {
    /// What each face is weighed by.
    pub weigh_by: WeightBy,
    /// How strongly the larger lead, 1 to 100: the weight is raised to the
    /// power Weight / 50 (50 as it is, 100 squared, low nearly even).
    pub weight: f64,
    /// The averaging stops at sharp edges.
    pub keep_sharp: bool,
}

impl Default for WeightedNormalValues {
    fn default() -> Self {
        Self {
            weigh_by: WeightBy::FaceArea,
            weight: 50.0,
            keep_sharp: true,
        }
    }
}

/// Normal Edit's ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NormalEditMode {
    /// Out from the centre.
    #[default]
    Radial,
    /// Toward the target.
    Directional,
}

impl NormalEditMode {
    /// Every way, in order.
    pub const ALL: [NormalEditMode; 2] = [NormalEditMode::Radial, NormalEditMode::Directional];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            NormalEditMode::Radial => "Radial",
            NormalEditMode::Directional => "Directional",
        }
    }
}

/// Normal Edit's values (0.0.43).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NormalEditValues {
    /// The way.
    pub mode: NormalEditMode,
    /// Radial: the centre; Directional: the target, mm.
    pub centre: [f64; 3],
    /// How much of the new normals is taken, 0 to 1.
    pub mix: f64,
}

impl Default for NormalEditValues {
    fn default() -> Self {
        Self {
            mode: NormalEditMode::Radial,
            centre: [0.0; 3],
            mix: 1.0,
        }
    }
}

/// A modifier's handles: their places, mm, and the lines between them
/// (0.0.42).
pub type Handles = (Vec<[f64; 3]>, Vec<[usize; 2]>);

/// A modifier's kind and values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum Values {
    /// Mirror.
    Mirror(MirrorValues),
    /// Array, radial arrays included.
    Array(ArrayValues),
    /// Screw.
    Screw(ScrewValues),
    /// Simple Deform.
    SimpleDeform(SimpleDeformValues),
    /// Displace.
    Displace(DisplaceValues),
    /// Cast.
    Cast(CastValues),
    /// Warp.
    Warp(WarpValues),
    /// Smooth.
    Smooth(SmoothValues),
    /// Laplacian Smooth.
    LaplacianSmooth(LaplacianSmoothValues),
    /// Corrective Smooth.
    CorrectiveSmooth(CorrectiveSmoothValues),
    /// Boolean (0.0.40).
    Boolean(BooleanValues),
    /// Shrinkwrap (0.0.41).
    Shrinkwrap(ShrinkwrapValues),
    /// Surface Deform (0.0.41).
    SurfaceDeform(SurfaceDeformValues),
    /// Surface Array (0.0.41).
    SurfaceArray(SurfaceArrayValues),
    /// Ring Bend (0.0.41).
    RingBend(RingBendValues),
    /// Curve (0.0.42).
    Curve(CurveValues),
    /// Lattice (0.0.42).
    Lattice(LatticeValues),
    /// Hook (0.0.42).
    Hook(HookValues),
    /// Smooth by Angle (0.0.43).
    SmoothByAngle(SmoothByAngleValues),
    /// Weighted Normal (0.0.43).
    WeightedNormal(WeightedNormalValues),
    /// Normal Edit (0.0.43).
    NormalEdit(NormalEditValues),
}

impl Default for Values {
    fn default() -> Self {
        Values::Mirror(MirrorValues::default())
    }
}

/// The kinds of modifier built so far, as the Modifiers tab names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// Mirror.
    Mirror,
    /// Array.
    Array,
    /// Screw.
    Screw,
    /// Simple Deform.
    SimpleDeform,
    /// Displace.
    Displace,
    /// Cast.
    Cast,
    /// Warp.
    Warp,
    /// Smooth.
    Smooth,
    /// Laplacian Smooth.
    LaplacianSmooth,
    /// Corrective Smooth.
    CorrectiveSmooth,
    /// Boolean (0.0.40).
    Boolean,
    /// Shrinkwrap (0.0.41).
    Shrinkwrap,
    /// Surface Deform (0.0.41).
    SurfaceDeform,
    /// Surface Array (0.0.41).
    SurfaceArray,
    /// Ring Bend (0.0.41).
    RingBend,
    /// Curve (0.0.42).
    Curve,
    /// Lattice (0.0.42).
    Lattice,
    /// Hook (0.0.42).
    Hook,
    /// Smooth by Angle (0.0.43).
    SmoothByAngle,
    /// Weighted Normal (0.0.43).
    WeightedNormal,
    /// Normal Edit (0.0.43).
    NormalEdit,
}

impl Kind {
    /// Every kind, in the Modifiers tab's order.
    pub const ALL: [Kind; 21] = [
        Kind::Boolean,
        Kind::SurfaceArray,
        Kind::Mirror,
        Kind::Array,
        Kind::Screw,
        Kind::SimpleDeform,
        Kind::RingBend,
        Kind::Curve,
        Kind::Displace,
        Kind::Lattice,
        Kind::Shrinkwrap,
        Kind::Cast,
        Kind::Warp,
        Kind::Smooth,
        Kind::LaplacianSmooth,
        Kind::CorrectiveSmooth,
        Kind::SurfaceDeform,
        Kind::Hook,
        Kind::WeightedNormal,
        Kind::SmoothByAngle,
        Kind::NormalEdit,
    ];

    /// The name a new modifier of this kind takes, and its tool's name on
    /// the Modifiers tab ("Smooth Modifier" there, the brush being Smooth).
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mirror => "Mirror",
            Kind::Array => "Array",
            Kind::Screw => "Screw",
            Kind::SimpleDeform => "Simple Deform",
            Kind::Displace => "Displace",
            Kind::Cast => "Cast",
            Kind::Warp => "Warp",
            Kind::Smooth => "Smooth",
            Kind::LaplacianSmooth => "Laplacian Smooth",
            Kind::CorrectiveSmooth => "Corrective Smooth",
            Kind::Boolean => "Boolean",
            Kind::Shrinkwrap => "Shrinkwrap",
            Kind::SurfaceDeform => "Surface Deform",
            Kind::SurfaceArray => "Surface Array",
            Kind::RingBend => "Ring Bend",
            Kind::Curve => "Curve",
            Kind::Lattice => "Lattice",
            Kind::Hook => "Hook",
            Kind::SmoothByAngle => "Smooth by Angle",
            Kind::WeightedNormal => "Weighted Normal",
            Kind::NormalEdit => "Normal Edit",
        }
    }

    /// The kind behind a Modifiers tab tool's name.
    pub fn of_tool(name: &str) -> Option<Kind> {
        match name {
            "Smooth Modifier" => Some(Kind::Smooth),
            "Smooth" => None,
            n => Kind::ALL.into_iter().find(|k| k.name() == n),
        }
    }

    /// Whether it makes new geometry (else it only moves points). Displace
    /// with Refine To on also makes new geometry ([`Values::keeps_points`]).
    pub fn generates(self) -> bool {
        matches!(
            self,
            Kind::Mirror
                | Kind::Array
                | Kind::Screw
                | Kind::Boolean
                | Kind::SurfaceArray
                | Kind::RingBend
        )
    }

    /// Its values to start.
    pub fn values(self) -> Values {
        match self {
            Kind::Mirror => Values::Mirror(MirrorValues::default()),
            Kind::Array => Values::Array(ArrayValues::default()),
            Kind::Screw => Values::Screw(ScrewValues::default()),
            Kind::SimpleDeform => Values::SimpleDeform(SimpleDeformValues::default()),
            Kind::Displace => Values::Displace(DisplaceValues::default()),
            Kind::Cast => Values::Cast(CastValues::default()),
            Kind::Warp => Values::Warp(WarpValues::default()),
            Kind::Smooth => Values::Smooth(SmoothValues::default()),
            Kind::LaplacianSmooth => Values::LaplacianSmooth(LaplacianSmoothValues::default()),
            Kind::CorrectiveSmooth => Values::CorrectiveSmooth(CorrectiveSmoothValues::default()),
            Kind::Boolean => Values::Boolean(BooleanValues::default()),
            Kind::Shrinkwrap => Values::Shrinkwrap(ShrinkwrapValues::default()),
            Kind::SurfaceDeform => Values::SurfaceDeform(SurfaceDeformValues::default()),
            Kind::SurfaceArray => Values::SurfaceArray(SurfaceArrayValues::default()),
            Kind::RingBend => Values::RingBend(RingBendValues::default()),
            Kind::Curve => Values::Curve(CurveValues::default()),
            Kind::Lattice => Values::Lattice(LatticeValues::default()),
            Kind::Hook => Values::Hook(HookValues::default()),
            Kind::SmoothByAngle => Values::SmoothByAngle(SmoothByAngleValues::default()),
            Kind::WeightedNormal => Values::WeightedNormal(WeightedNormalValues::default()),
            Kind::NormalEdit => Values::NormalEdit(NormalEditValues::default()),
        }
    }
}

impl Values {
    /// Its kind.
    pub fn kind(&self) -> Kind {
        match self {
            Values::Mirror(_) => Kind::Mirror,
            Values::Array(_) => Kind::Array,
            Values::Screw(_) => Kind::Screw,
            Values::SimpleDeform(_) => Kind::SimpleDeform,
            Values::Displace(_) => Kind::Displace,
            Values::Cast(_) => Kind::Cast,
            Values::Warp(_) => Kind::Warp,
            Values::Smooth(_) => Kind::Smooth,
            Values::LaplacianSmooth(_) => Kind::LaplacianSmooth,
            Values::CorrectiveSmooth(_) => Kind::CorrectiveSmooth,
            Values::Boolean(_) => Kind::Boolean,
            Values::Shrinkwrap(_) => Kind::Shrinkwrap,
            Values::SurfaceDeform(_) => Kind::SurfaceDeform,
            Values::SurfaceArray(_) => Kind::SurfaceArray,
            Values::RingBend(_) => Kind::RingBend,
            Values::Curve(_) => Kind::Curve,
            Values::Lattice(_) => Kind::Lattice,
            Values::Hook(_) => Kind::Hook,
            Values::SmoothByAngle(_) => Kind::SmoothByAngle,
            Values::WeightedNormal(_) => Kind::WeightedNormal,
            Values::NormalEdit(_) => Kind::NormalEdit,
        }
    }

    /// Whether it keeps the mesh's points and faces as they are, only
    /// moving points (so the edit cage can show it).
    pub fn keeps_points(&self) -> bool {
        match self {
            Values::Displace(d) => d.refine_to <= 0.0,
            v => !v.kind().generates(),
        }
    }

    /// A Boolean's cutters, by name (drawn as wire).
    pub fn cutters(&self) -> &[String] {
        match self {
            Values::Boolean(b) => &b.cutters,
            _ => &[],
        }
    }

    /// Every object it reads, by name: a Boolean's cutters, Shrinkwrap's
    /// and Surface Deform's target, Surface Array's source (0.0.41).
    pub fn objects(&self) -> Vec<&String> {
        match self {
            Values::Boolean(b) => b.cutters.iter().collect(),
            Values::Shrinkwrap(v) if !v.target.is_empty() => vec![&v.target],
            Values::SurfaceDeform(v) if !v.target.is_empty() => vec![&v.target],
            Values::SurfaceArray(v) if !v.source.is_empty() => vec![&v.source],
            _ => Vec::new(),
        }
    }

    /// Follows an object renamed from `from` to `to`; returns whether it
    /// named it.
    pub fn rename_object(&mut self, from: &str, to: &str) -> bool {
        let one = |n: &mut String| {
            if n == from {
                *n = to.to_owned();
                true
            } else {
                false
            }
        };
        match self {
            Values::Boolean(b) => {
                let mut any = false;
                for c in &mut b.cutters {
                    any |= one(c);
                }
                any
            }
            Values::Shrinkwrap(v) => one(&mut v.target),
            Values::SurfaceDeform(v) => one(&mut v.target),
            Values::SurfaceArray(v) => one(&mut v.source),
            _ => false,
        }
    }

    /// Forgets an object deleted, `name`; returns whether it named it.
    pub fn forget_object(&mut self, name: &str) -> bool {
        let one = |n: &mut String| {
            if n == name {
                n.clear();
                true
            } else {
                false
            }
        };
        match self {
            Values::Boolean(b) => {
                let before = b.cutters.len();
                b.cutters.retain(|c| c != name);
                b.cutters.len() != before
            }
            Values::Shrinkwrap(v) => one(&mut v.target),
            Values::SurfaceDeform(v) => one(&mut v.target),
            Values::SurfaceArray(v) => one(&mut v.source),
            _ => false,
        }
    }

    /// Its handles on the canvas (0.0.42): their places, mm, and the lines
    /// drawn between them; `None` for a modifier with none.
    pub fn handles(&self) -> Option<Handles> {
        match self {
            Values::Curve(c) => {
                let links = (1..c.points.len()).map(|i| [i - 1, i]).collect();
                Some((c.points.clone(), links))
            }
            Values::Lattice(l) => {
                let n = l.resolution.map(|r| r.clamp(2, 16) as usize);
                let at = |i: usize, j: usize, k: usize| i + n[0] * (j + n[1] * k);
                let mut links = Vec::new();
                for k in 0..n[2] {
                    for j in 0..n[1] {
                        for i in 0..n[0] {
                            if i + 1 < n[0] {
                                links.push([at(i, j, k), at(i + 1, j, k)]);
                            }
                            if j + 1 < n[1] {
                                links.push([at(i, j, k), at(i, j + 1, k)]);
                            }
                            if k + 1 < n[2] {
                                links.push([at(i, j, k), at(i, j, k + 1)]);
                            }
                        }
                    }
                }
                Some((l.points.clone(), links))
            }
            Values::Hook(h) => Some((vec![h.centre, h.moved], vec![[0, 1]])),
            _ => None,
        }
    }

    /// Puts handle `i` at `at`, mm; returns whether there was one.
    pub fn set_handle(&mut self, i: usize, at: [f64; 3]) -> bool {
        let slot = match self {
            Values::Curve(c) => c.points.get_mut(i),
            Values::Lattice(l) => l.points.get_mut(i),
            Values::Hook(h) => match i {
                0 => Some(&mut h.centre),
                1 => Some(&mut h.moved),
                _ => None,
            },
            _ => None,
        };
        match slot {
            Some(s) => {
                *s = at;
                true
            }
            None => false,
        }
    }

    /// Fits it to the object's box `lo` to `hi`, mm (0.0.42): Curve a
    /// straight line of four points along its axis through the box's
    /// middle; Lattice its cage round the box (a flat side given 1 mm),
    /// its points at rest.
    pub fn fit_to(&mut self, lo: [f64; 3], hi: [f64; 3]) {
        match self {
            Values::Curve(c) => {
                let a = c.axis.index();
                let mid: [f64; 3] = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
                let (from, to) = (lo[a], if hi[a] > lo[a] { hi[a] } else { lo[a] + 10.0 });
                c.points = (0..4)
                    .map(|i| {
                        let mut p = mid;
                        p[a] = from + (to - from) * i as f64 / 3.0;
                        p
                    })
                    .collect();
            }
            Values::Lattice(l) => {
                for k in 0..3 {
                    let pad = if hi[k] - lo[k] < 1e-6 { 0.5 } else { 0.0 };
                    l.lo[k] = lo[k] - pad;
                    l.hi[k] = hi[k] + pad;
                }
                l.points = l.rest();
            }
            _ => {}
        }
    }

    /// Sets the place it works about (centre, Warp's from point) to `at`,
    /// mm: a new modifier starts at the object's origin.
    pub fn centre_at(&mut self, at: [f64; 3]) {
        match self {
            Values::Array(v) => v.centre = at,
            Values::Screw(v) => v.centre = at,
            Values::SimpleDeform(v) => v.centre = at,
            Values::Cast(v) => v.centre = at,
            Values::NormalEdit(v) => v.centre = at,
            Values::Hook(v) => {
                v.centre = at;
                v.moved = at;
            }
            Values::Warp(v) => {
                let d = [
                    v.to[0] - v.from[0],
                    v.to[1] - v.from[1],
                    v.to[2] - v.from[2],
                ];
                v.from = at;
                v.to = [at[0] + d[0], at[1] + d[1], at[2] + d[2]];
            }
            _ => {}
        }
    }
}

/// One modifier of a stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Modifier {
    /// Its name in the stack.
    pub name: String,
    /// Shown on the canvas.
    pub canvas: bool,
    /// Taken by Export.
    pub export: bool,
    /// Shown while editing (the select tools and weights), where every
    /// modifier up to it only moves points.
    pub cage: bool,
    /// What limits it.
    pub limit: Limit,
    /// The limit's shares turned round.
    pub invert: bool,
    /// Its kind and values.
    pub values: Values,
}

impl Default for Modifier {
    fn default() -> Self {
        Modifier::new(Kind::Mirror)
    }
}

impl Modifier {
    /// A new modifier of `kind` with its starting values, shown on the
    /// canvas and taken by Export.
    pub fn new(kind: Kind) -> Self {
        Self {
            name: kind.name().to_owned(),
            canvas: true,
            export: true,
            cage: false,
            limit: Limit::None,
            invert: false,
            values: kind.values(),
        }
    }

    /// A new modifier of `kind` with `values`.
    pub fn with_values(kind: Kind, values: Values) -> Self {
        let mut m = Self::new(kind);
        if values.kind() == kind {
            m.values = values;
        }
        m
    }
}

/// A stack's name for a new modifier: `name`, or `name.001` and on when
/// taken, as Blender's.
pub fn free_name(stack: &[Modifier], name: &str) -> String {
    let taken = |n: &str| stack.iter().any(|m| m.name == n);
    if !taken(name) {
        return name.to_owned();
    }
    (1..)
        .map(|k| format!("{name}.{k:03}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stack_reads_back_as_written_and_unknown_kinds_fail_alone() {
        let mut m = Modifier::new(Kind::Displace);
        m.limit = Limit::Group { name: "rim".into() };
        m.cage = true;
        let text = serde_json::to_string(&m).unwrap();
        let back: Modifier = serde_json::from_str(&text).unwrap();
        assert_eq!(back, m);
        let unknown = r#"{"name":"x","values":{"kind":"Ocean"}}"#;
        assert!(serde_json::from_str::<Modifier>(unknown).is_err());
        // Fields left out take their defaults.
        let short = r#"{"name":"Arr","values":{"kind":"Array","count":5}}"#;
        let a: Modifier = serde_json::from_str(short).unwrap();
        match a.values {
            Values::Array(v) => {
                assert_eq!(v.count, 5);
                assert!(v.relative);
            }
            _ => panic!("not an array"),
        }
    }

    #[test]
    fn names_and_tools_match() {
        for k in Kind::ALL {
            assert_eq!(Modifier::new(k).values.kind(), k);
        }
        assert_eq!(Kind::of_tool("Smooth Modifier"), Some(Kind::Smooth));
        assert_eq!(Kind::of_tool("Smooth"), None);
        assert_eq!(Kind::of_tool("Simple Deform"), Some(Kind::SimpleDeform));
        let stack = [Modifier::new(Kind::Cast), Modifier::new(Kind::Cast)];
        assert_eq!(free_name(&stack[..1], "Cast"), "Cast.001");
        assert_eq!(free_name(&[], "Cast"), "Cast");
    }

    #[test]
    fn falloffs_run_from_edge_to_centre() {
        for f in Falloff::ALL {
            assert!(f.at(1.0) > 0.999, "{}", f.name());
            assert!(f.at(0.0) < 1e-9, "{}", f.name());
        }
    }

    #[test]
    fn a_boolean_follows_its_cutters_renamed_and_deleted() {
        let mut v = Kind::Boolean.values();
        if let Values::Boolean(b) = &mut v {
            b.cutters = vec!["Ball".into(), "Bore".into()];
        }
        assert!(v.rename_object("Ball", "Sphere"));
        assert_eq!(v.cutters(), ["Sphere".to_string(), "Bore".to_string()]);
        assert!(v.forget_object("Bore"));
        assert!(!v.forget_object("Bore"));
        assert_eq!(v.cutters(), ["Sphere".to_string()]);
        assert_eq!(Kind::of_tool("Boolean"), Some(Kind::Boolean));
        assert!(Kind::Boolean.generates());
        let text = serde_json::to_string(&Modifier::with_values(Kind::Boolean, v.clone())).unwrap();
        let back: Modifier = serde_json::from_str(&text).unwrap();
        assert_eq!(back.values, v);
    }

    #[test]
    fn targets_and_sources_follow_a_rename() {
        let mut v = Kind::Shrinkwrap.values();
        if let Values::Shrinkwrap(w) = &mut v {
            w.target = "Form".into();
        }
        assert_eq!(v.objects(), vec![&"Form".to_string()]);
        assert!(v.cutters().is_empty());
        assert!(v.rename_object("Form", "Body"));
        assert_eq!(v.objects(), vec![&"Body".to_string()]);
        for k in [
            Kind::Shrinkwrap,
            Kind::SurfaceDeform,
            Kind::SurfaceArray,
            Kind::RingBend,
        ] {
            assert_eq!(Kind::of_tool(k.name()), Some(k));
            assert_eq!(k.values().kind(), k);
        }
        assert!(Kind::SurfaceArray.generates() && Kind::RingBend.generates());
        assert!(!Kind::Shrinkwrap.generates() && !Kind::SurfaceDeform.generates());
    }

    #[test]
    fn handles_are_the_curves_cages_and_hooks_points() {
        let mut c = Kind::Curve.values();
        c.fit_to([0.0; 3], [20.0, 4.0, 4.0]);
        let (pts, links) = c.handles().unwrap();
        assert_eq!(pts.len(), 4);
        assert_eq!(pts[3], [20.0, 2.0, 2.0]);
        assert_eq!(links.len(), 3);
        assert!(c.set_handle(1, [5.0, 5.0, 2.0]));
        assert!(!c.set_handle(9, [0.0; 3]));
        let mut l = Kind::Lattice.values();
        l.fit_to([0.0; 3], [10.0, 10.0, 0.0]);
        let (pts, links) = l.handles().unwrap();
        assert_eq!(pts.len(), 8);
        assert_eq!(links.len(), 12);
        assert_eq!(pts[7], [10.0, 10.0, 0.5]);
        let mut h = Kind::Hook.values();
        h.centre_at([1.0, 2.0, 3.0]);
        assert_eq!(h.handles().unwrap().0, vec![[1.0, 2.0, 3.0]; 2]);
        assert!(Kind::Mirror.values().handles().is_none());
    }
}
