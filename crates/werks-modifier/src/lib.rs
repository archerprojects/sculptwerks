//! # werks-modifier
//!
//! SculptWerks — the modifier stack | v0.0.43 | Monday 7 December 2026
//!
//! The modifiers of production notes §4.4 (M10), worked out on a copy of
//! an object's mesh, never on the mesh itself; the stack's values are
//! plain data in `werks_mesh::modifier`, carried by the scene, undo, the
//! native file and the settings. Points are `f32` millimetres; every
//! computation runs in `f64` (production notes §2 item 8).
//!
//! Dependency rule: depends on `werks-geom`, `werks-mesh`,
//! `werks-surface` (Displace's Refine To) and `werks-boolean` (the Boolean
//! modifier, 0.0.40).
//!
//! * [`stack`] — the stack worked out, one modifier applied, the edit
//!   cage, Corrective Smooth's Bind;
//! * [`boolean`], [`mirror`], [`array`], [`screw`], [`surface_array`],
//!   [`ring_bend`] — Generate;
//! * [`simple_deform`], [`displace`] with [`texture`], [`cast`] (Cast and
//!   Warp), [`corrective`] (Smooth, Laplacian Smooth, Corrective Smooth),
//!   [`shrinkwrap`] (on the suite's Project), [`surface_deform`],
//!   [`curve`], [`lattice`], [`hook`] (their handles edited on the canvas,
//!   0.0.42) — Deform;
//! * [`normals`] — Smooth by Angle, Weighted Normal, Normal Edit (0.0.43)
//!   — Normals;
//! * [`smooth`] — the suite's Smooth and Denoise (SD-SW-005), which the
//!   smoothing modifiers run on.

pub mod array;
pub mod boolean;
pub mod cast;
pub(crate) mod common;
pub mod corrective;
pub mod curve;
pub mod displace;
pub mod hook;
pub mod lattice;
pub mod mirror;
pub mod normals;
pub mod ring_bend;
pub mod screw;
pub mod shrinkwrap;
pub mod simple_deform;
pub mod smooth;
pub mod stack;
pub mod surface_array;
pub mod surface_deform;
pub mod texture;
