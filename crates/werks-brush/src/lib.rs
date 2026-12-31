//! # werks-brush
//!
//! SculptWerks — the brush engine | v0.0.44 | Monday 7 December 2026
//!
//! Brushes and strokes (production notes §4.2): what each brush is set by,
//! and a stroke from the pen's samples to the points it moves, with its
//! undo step; symmetry, the sculpt mask and auto-masking; and the volume
//! brushes (M06), on the volume tier's field. The detail tier joins at M08.
//!
//! Dependency rule: depends on `werks-geom`, `werks-mesh`, `werks-surface`,
//! `werks-volume` and `werks-input` (production notes §8).
//!
//! * [`settings`] — each brush's settings, the falloff presets, dynamic
//!   topology's settings;
//! * [`engine`] — a stroke: stabilizer, spacing, dabs, symmetric places;
//! * [`brushes`] — what each brush does with a dab;
//! * [`form`] — the brushes that take their points at the start: Grab,
//!   Elastic Grab, Rotate, Pose, Boundary;
//! * [`symmetry`] — mirrors and radial copies;
//! * [`alpha`] — brush tips: PNG alphas, OpenEXR vector displacement;
//! * [`automask`] — auto-masking by connection, cavity and normal;
//! * [`library`] — brushes kept as presets, and their tips;
//! * [`mask`] — masks from cavity, curvature and angle; Mask Expand;
//! * [`project`] — Scene Project and Shrinkwrap Mode: the sculpt
//!   conformed to other objects;
//! * [`volume`] — the volume brushes: Build, Muddy, Voxel Clay, Volume
//!   Fill, Extrude, Spikes and Snake.

pub mod alpha;
pub mod automask;
pub mod brushes;
pub mod engine;
pub mod form;
pub mod library;
pub mod mask;
pub mod project;
pub mod settings;
pub mod symmetry;
pub mod volume;
