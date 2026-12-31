//! # werks-boolean
//!
//! SculptWerks — exact Boolean | v0.0.40 | Wednesday 2 December 2026
//!
//! Union, Difference and Intersect of closed meshes, exact (production
//! notes §4.5, M09):
//!
//! * [`exact`] — points as exact fractions;
//! * [`cut`] — every crossing between triangles found and cut in, exactly;
//! * [`classify`] — the pieces judged inside or outside by winding numbers;
//! * [`resolve`] — rounding to `f32` with up to three rounds of cutting and
//!   judging again, per group of crossings, so no result is left
//!   non-manifold;
//! * [`weld`], [`degenerate`] — the tidy of short edges and slivers round
//!   the cut lines;
//! * [`boolean`] — the operation step: the operands joined, each piece
//!   judged by its winding number in each operand, and kept by the
//!   operation;
//! * [`local`] — the same worked only near the cutters, the rest of A
//!   prepared once, for the Boolean modifier's live cutter (0.0.40).
//!
//! Dependency rule: depends on `werks-geom` and `werks-mesh` only.

pub mod boolean;
pub mod classify;
pub mod cut;
pub mod degenerate;
pub mod exact;
pub mod local;
pub mod resolve;
#[cfg(test)]
mod testcheck;
pub mod weld;
