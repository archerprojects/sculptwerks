//! SculptWerks — a volume object's field, as data | v0.0.15 | Sunday 15 November 2026
//!
//! The volume tier's sparse distance grid (production notes §4.1) as plain
//! data, so an object can carry it ([`crate::scene::SceneObject::volume`])
//! and the native file can save it, while the grid's workings stay in
//! `werks-volume`, which turns this into its grid and back. Nothing here
//! reads or edits the values.
//!
//! The grid's samples lie `voxel` mm apart from `origin`; bricks of 8³
//! samples are numbered from `base` across `dims` slots, x fastest. Each
//! slot is [`OUTSIDE`], [`INSIDE`], or [`FIRST_BRICK`] plus the place of its
//! brick in `bricks`. Values are signed distance, mm, negative inside.

/// A slot with no brick, wholly outside.
pub const OUTSIDE: u32 = 0;
/// A slot with no brick, wholly inside.
pub const INSIDE: u32 = 1;
/// A slot's code for brick 0; brick `i` is this plus `i`.
pub const FIRST_BRICK: u32 = 2;
/// Samples per brick.
pub const BRICK_SAMPLES: usize = 512;

/// A volume object's field.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The spacing, mm.
    pub voxel: f64,
    /// Sample (0, 0, 0)'s position, mm.
    pub origin: [f64; 3],
    /// The first slot's brick coordinates.
    pub base: [i64; 3],
    /// Slots along each axis.
    pub dims: [usize; 3],
    /// Each slot, x fastest.
    pub slots: Vec<u32>,
    /// The bricks' values.
    pub bricks: Vec<[f32; BRICK_SAMPLES]>,
}
