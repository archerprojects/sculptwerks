//! SculptWerks — Graft through the volume | v0.0.50 | Monday 14 December 2026
//!
//! Graft's volume half (production notes §2 item 18, §6 item 29): a part
//! blended into the active object by Quilez's polynomial smooth minimum of
//! the two signed-distance fields over one blend radius, applied over the
//! whole field with no locality test choosing where to blend (Ansys
//! US10083264, to 13 October 2035). The surface half (Poisson/Laplacian
//! merging) waits on MeshForge's modify engine, so it is built here only for
//! the volume tier.
//!
//! As the volume Boolean's union fallback does (`boolean.rs`), each operand
//! becomes a field `voxel` mm apart, inside and outside by winding number
//! ([`crate::convert::from_mesh`]), so open and broken meshes are read as the
//! solid they nearly bound; several parts are joined first (their union). The
//! active object's field and the parts' are then combined by
//! [`crate::grid::smooth_union`] over the whole of both operands' extent —
//! not a seam region picked out by any test.
//!
//! **The fields are narrow-band** (values held to ±[`crate::grid::BAND`]
//! voxels), so a sample far from a surface reads the band value, not its true
//! distance. The smooth minimum rounds only where the two fields are within
//! the blend radius of each other, so a blend wider than the band would round
//! a field against that band value everywhere and swell the whole surface. The
//! blend is therefore held to the band (`k = blend.min(band)`): exact for a
//! blend up to the band, which is the widest fillet a field of this voxel
//! carries. A finer graft needs a finer voxel; a wider fillet, a coarser one.

use crate::convert::from_mesh;
use crate::grid::{Grid, smooth_union};
use werks_geom::DVec3;
use werks_mesh::raw::RawMesh;

/// `a`'s field with `parts` grafted in by a smooth-minimum union over `blend`
/// mm, through fields `voxel` mm apart; `None` when there is no part to graft.
pub fn graft(a: &RawMesh, parts: &[&RawMesh], blend: f64, voxel: f64) -> Option<Grid> {
    graft_into(from_mesh(a, voxel)?, parts, blend)
}

/// `grid` (the active volume object's field) with `parts` grafted in by a
/// smooth-minimum union over `blend` mm, the parts voxelized at the grid's
/// own spacing; `None` when there is no part to graft.
///
/// The smooth minimum rounds only where the two fields are within the blend
/// of each other, so outside the parts' extent the result is `grid`
/// unchanged (no locality test is made; it falls out of the field's band, see
/// the module note). The applied region is therefore the parts' box.
pub fn graft_into(mut grid: Grid, parts: &[&RawMesh], blend: f64) -> Option<Grid> {
    let voxel = grid.voxel;
    let (first, rest) = parts.split_first()?;
    let mut b = from_mesh(first, voxel)?;
    let mut b_box = mesh_box(first)?;
    for c in rest {
        let other = from_mesh(c, voxel)?;
        let o_box = mesh_box(c)?;
        let (lo, hi) = margin(&b, o_box);
        b.apply(lo, hi, |p, old| old.min(other.sample(p) as f32));
        b_box = (b_box.0.min(o_box.0), b_box.1.max(o_box.1));
    }
    let (lo, hi) = margin(&grid, b_box);
    // Held to the band: see the module note.
    let k = blend.max(0.0).min(grid.band()) as f32;
    grid.apply(lo, hi, |p, old| smooth_union(old, b.sample(p) as f32, k));
    Some(grid)
}

/// `mesh`'s box, mm.
fn mesh_box(mesh: &RawMesh) -> Option<(DVec3, DVec3)> {
    let (lo, hi) = mesh.bounds()?;
    let v = |p: [f32; 3]| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    Some((v(lo), v(hi)))
}

/// `region` grown by `grid`'s band and two voxels, so every sample whose
/// value can change is reached.
fn margin(grid: &Grid, (lo, hi): (DVec3, DVec3)) -> (DVec3, DVec3) {
    let m = DVec3::splat(grid.band() + grid.voxel * 2.0);
    (lo - m, hi + m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::Surface;
    use crate::extract::tests::closed_manifold;

    fn cube(size: f32, at: [f32; 3]) -> RawMesh {
        let mut m = werks_mesh::test_meshes::quad_box(size);
        for i in 0..m.vertex_count() {
            let p = m.positions()[i];
            m.set_position(i, [p[0] + at[0], p[1] + at[1], p[2] + at[2]]);
        }
        m
    }

    fn volume(grid: &Grid) -> f64 {
        let m = Surface::of(grid).mesh.compacted();
        closed_manifold(&m);
        werks_mesh::statistics::statistics(&m)
            .volume
            .unwrap_or(f64::NAN)
    }

    #[test]
    fn a_zero_blend_graft_is_the_plain_union() {
        let (a, b) = (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 5.0, 5.0]));
        let union =
            crate::boolean::boolean(&a, &[&b], crate::boolean::Combine::Union, 0.25).unwrap();
        let grafted = graft(&a, &[&b], 0.0, 0.25).unwrap();
        let (u, g) = (volume(&union), volume(&grafted));
        assert!((u - g).abs() < 0.01 * u, "union {u} against graft {g}");
    }

    #[test]
    fn a_fillet_rounds_the_seam_and_adds_material() {
        let (a, b) = (cube(10.0, [0.0; 3]), cube(10.0, [5.0, 5.0, 5.0]));
        let voxel = 0.25;
        let union = volume(
            &crate::boolean::boolean(&a, &[&b], crate::boolean::Combine::Union, voxel).unwrap(),
        );
        // A blend up to the band (3 × voxel = 0.75 mm).
        let grafted = volume(&graft(&a, &[&b], 0.75, voxel).unwrap());
        // The fillet adds material in the inner corner, so a little more than
        // the sharp union, but nowhere near a whole-surface swell.
        assert!(grafted > union, "graft {grafted} not over union {union}");
        assert!(
            grafted < union * 1.05,
            "graft {grafted} swelled past union {union}"
        );
    }

    #[test]
    fn parts_apart_stay_two_closed_blobs() {
        let a = cube(10.0, [0.0; 3]);
        let far = cube(10.0, [50.0, 0.0, 0.0]);
        let grafted = graft(&a, &[&far], 0.75, 0.25).unwrap();
        let m = Surface::of(&grafted).mesh.compacted();
        closed_manifold(&m);
        let stats = werks_mesh::statistics::statistics(&m);
        assert_eq!(stats.shells, 2, "two separate blobs");
        // About two 1000 mm³ cubes, give or take the voxel.
        assert!(
            (stats.volume.unwrap_or(0.0) - 2000.0).abs() < 60.0,
            "{:?}",
            stats.volume
        );
        // An empty part list answers None.
        assert!(graft(&a, &[], 0.5, 0.25).is_none());
    }
}
