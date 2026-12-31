//! # werks-mesh
//!
//! SculptWerks — mesh model | v0.0.62 | Tuesday 22 December 2026
//!
//! The surface mesh and what edits it (production notes §8): an indexed
//! face set that takes any input as it arrives (triangles, quads and
//! n-gons; broken topology kept, not checked), its vertex groups, its
//! selection and its undo history. Positions are `f32` millimetres; every
//! computation runs in `f64` (production notes §2 item 8).
//!
//! Dependency rule: depends only on `werks-geom`.
//!
//! * [`raw`] — the mesh in flat arrays, edited without reshuffling;
//! * [`detail`] — the detail tier's subdivision level stack as data
//!   (`werks-detail` fills it; M08);
//! * [`field`] — a volume object's field, as data (`werks-volume` works
//!   on it);
//! * [`groups`] — vertex groups as Blender's: points with weights;
//! * [`history`] — undo and redo, each step the size of its edit;
//! * [`modifier`] — the modifier stack as data (0.0.39, M10);
//! * [`normals`] — corner normals by the smooth angle, sharp edges and
//!   custom normals, for the canvas and export (0.0.43);
//! * [`profile`] — material profiles, every number blank until entered
//!   (0.0.27);
//! * [`scene`] — the objects of a scene and the active one;
//! * [`shell`] — Thicken Shell: an open sheet given a thickness and closed,
//!   for Extract Shell (0.0.18);
//! * [`selection`] — selection as Blender makes it (Set, Extend, Subtract,
//!   Difference, Intersect);
//! * [`statistics`] — a mesh's figures for the statistics overlay;
//! * [`transform`] — Move, Rotate, Scale, Mirror about a pivot (0.0.30);
//! * [`thickness`] — local wall thickness by inscribed balls (0.0.29);
//! * [`uniformity`] — the Uniformity Check against a material profile
//!   (0.0.29);
//! * [`test_meshes`] — meshes generated in code, for the canvas and tests.

pub mod detail;
pub mod field;
pub mod groups;
pub mod history;
pub mod layers;
pub mod modifier;
pub mod normals;
pub mod profile;
pub mod raw;
pub mod scene;
pub mod selection;
pub mod shell;
pub mod statistics;
pub mod test_meshes;
pub mod thickness;
pub mod transform;
pub mod uniformity;
