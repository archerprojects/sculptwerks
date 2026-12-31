//! # werks-volume
//!
//! SculptWerks — the volume tier | v0.0.50 | Monday 14 December 2026
//!
//! The volume tier of production notes §4.1: a sparse, narrow-band signed
//! distance grid in bricks, smooth set operations, and conversion from a
//! surface. Positions are millimetres; every computation runs in `f64`
//! (production notes §2 item 8).
//!
//! Dependency rule: depends on `werks-geom` and `werks-mesh`.
//!
//! * [`grid`] — the sparse grid, its edits and the smooth set operations;
//! * [`boolean`] — the Boolean through the volume, the exact Boolean's
//!   fallback (0.0.37);
//! * [`construct`] — the Construct tools as field edits: primitives,
//!   Spline Sweep, Lathe and Split (0.0.18);
//! * [`hollow`] — Hollow: the part made a shell with a closed cavity
//!   (0.0.24);
//! * [`lattice`] — Lattice Infill: TPMS sheet lattices behind a shell,
//!   or openwork (0.0.25);
//! * [`convert`] — Surface To Volume: distance by the BVH, inside and
//!   outside by winding number;
//! * [`extract`] — Volume To Surface: dual contouring over tetrahedra,
//!   closed and manifold, worked out again by brick.

pub mod boolean;
pub mod construct;
pub mod convert;
pub mod extract;
pub mod graft;
pub mod grid;
pub mod hollow;
pub mod lattice;
