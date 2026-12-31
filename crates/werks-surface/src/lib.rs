//! # werks-surface
//!
//! SculptWerks — the surface tier | v0.0.39 | Tuesday 1 December 2026
//!
//! The surface tier of production notes §4.1: the mesh brushes sculpt,
//! held in spatial nodes so a stroke reaches and uploads only what it
//! touches, with each stroke one undo step. Positions are `f32`
//! millimetres; every computation runs in `f64` (production notes §2
//! item 8).
//!
//! Dependency rule: depends on `werks-geom` and `werks-mesh` only.
//!
//! * [`mesh`] — triangles over points, each point's triangles kept;
//! * [`nodes`] — the triangles in groups of 5,000 to 10,000 with their
//!   boxes;
//! * [`undo`] — a stroke's changes, to take back and do again;
//! * [`convert`] — to and from the scene's raw mesh;
//! * [`dyntopo`] — dynamic topology: split, collapse and flip under the
//!   brush, and topology rake; the split alone over a whole mesh for
//!   Displace's Refine To (0.0.39).

pub mod convert;
pub mod dyntopo;
pub mod mesh;
pub mod nodes;
pub mod undo;
