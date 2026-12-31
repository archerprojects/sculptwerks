//! SculptWerks — Surface To Volume | v0.0.15 | Sunday 15 November 2026
//!
//! A surface made a field (production notes §4.1): each sample's distance
//! to the nearest point of the mesh (through the BVH, `werks_geom::bvh`),
//! negative where the generalised winding number says inside
//! (`werks_geom::winding`), so a mesh with holes, cracks or doubled walls
//! still gives a sensible solid. Only bricks within reach of the surface
//! are sampled; every other brick is marked inside or outside by the
//! winding number at its centre. Bricks are worked on every core.

use rayon::prelude::*;
use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_geom::winding::Winding;
use werks_mesh::raw::RawMesh;

use crate::grid::{BRICK, BRICK_SAMPLES, BrickKey, Grid};

/// What a brick became.
enum Made {
    Side(bool),
    Values(Box<[f32; BRICK_SAMPLES]>),
}

/// The field of `mesh`'s live faces, `voxel` mm apart. `None` for a mesh
/// with nothing to fill.
pub fn from_mesh(mesh: &RawMesh, voxel: f64) -> Option<Grid> {
    let (lo, hi) = mesh.bounds()?;
    let triangles = mesh.triangles();
    if triangles.is_empty() || voxel <= 0.0 {
        return None;
    }
    let points = mesh.positions();
    let bvh = TriangleBvh::build(points, &triangles);
    let winding = Winding::build(points, &triangles);
    let v = |p: [f32; 3]| DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    let mut grid = Grid::new(voxel, v(lo), v(hi));
    let band = grid.band();
    let (first, end) = grid.brick_range();
    let mut keys: Vec<BrickKey> = Vec::new();
    for z in first[2]..end[2] {
        for y in first[1]..end[1] {
            for x in first[0]..end[0] {
                keys.push([x, y, z]);
            }
        }
    }
    let half = BRICK as f64 * voxel * 0.5;
    let reach = half * 3f64.sqrt() + band;
    let g = &grid;
    let made: Vec<(BrickKey, Made)> = keys
        .par_iter()
        .map(|&b| {
            let corner = b.map(|x| x * BRICK as i64);
            let centre = g.position(corner) + DVec3::splat(half - voxel * 0.5);
            if bvh.nearest(points, &triangles, centre, reach).is_none() {
                return (b, Made::Side(winding.inside(centre)));
            }
            let mut vals = Box::new([0.0f32; BRICK_SAMPLES]);
            for z in 0..BRICK {
                for y in 0..BRICK {
                    for x in 0..BRICK {
                        let s = [
                            corner[0] + x as i64,
                            corner[1] + y as i64,
                            corner[2] + z as i64,
                        ];
                        let p = g.position(s);
                        let d = bvh
                            .nearest(points, &triangles, p, band)
                            .map_or(band, |n| n.distance);
                        let sign = if winding.inside(p) { -1.0 } else { 1.0 };
                        vals[x + BRICK * (y + BRICK * z)] = (d * sign) as f32;
                    }
                }
            }
            (b, Made::Values(vals))
        })
        .collect();
    for (b, m) in made {
        match m {
            Made::Side(inside) => grid.set_side(b, inside),
            Made::Values(vals) => grid.set_brick(b, &vals),
        }
    }
    Some(grid)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ball of radius 10 at the origin, faces out; without its top cap
    /// when `open`.
    pub(crate) fn ball(open: bool) -> RawMesh {
        let (around, up) = (64u32, 32u32);
        let mut m = RawMesh::new("ball");
        let top = m.add_vertex([0.0, 0.0, 10.0]);
        for j in 1..up {
            for i in 0..around {
                let (a, b) = (
                    std::f32::consts::TAU * i as f32 / around as f32,
                    std::f32::consts::PI * j as f32 / up as f32,
                );
                m.add_vertex([
                    10.0 * b.sin() * a.cos(),
                    10.0 * b.sin() * a.sin(),
                    10.0 * b.cos(),
                ]);
            }
        }
        let bottom = m.add_vertex([0.0, 0.0, -10.0]);
        let ring = |j: u32, i: u32| 1 + (j - 1) * around + i % around;
        for i in 0..around {
            if !open {
                m.add_face(&[top, ring(1, i), ring(1, i + 1)]);
            }
            m.add_face(&[bottom, ring(up - 1, i + 1), ring(up - 1, i)]);
        }
        for j in 1..up - 1 {
            for i in 0..around {
                m.add_face(&[ring(j, i), ring(j + 1, i), ring(j + 1, i + 1)]);
                m.add_face(&[ring(j, i), ring(j + 1, i + 1), ring(j, i + 1)]);
            }
        }
        m
    }

    #[test]
    fn a_ball_becomes_its_distance() {
        let started = std::time::Instant::now();
        let g = from_mesh(&ball(false), 0.5).expect("a field");
        eprintln!(
            "ball at 0.5 mm: {} bricks in {} ms",
            g.brick_count(),
            started.elapsed().as_millis()
        );
        let band = g.band() as f32;
        for p in [
            DVec3::new(9.0, 0.0, 0.0),
            DVec3::new(0.0, 10.5, 0.0),
            DVec3::new(3.0, 4.0, 8.5),
            DVec3::new(-7.0, -7.0, 0.5),
        ] {
            let s = g.sample_below(p);
            let q = g.position(s);
            let want = ((q.length() - 10.0) as f32).clamp(-band, band);
            let got = g.value(s);
            // The mesh is facets of a sphere: within a twentieth of a mm.
            assert!((got - want).abs() < 0.05, "{q}: {got} vs {want}");
        }
        assert_eq!(g.value(g.sample_below(DVec3::ZERO)), -band);
        assert_eq!(g.value(g.sample_below(DVec3::splat(20.0))), band);
    }

    #[test]
    fn an_open_ball_still_has_an_inside() {
        let g = from_mesh(&ball(true), 0.5).expect("a field");
        assert!(g.value(g.sample_below(DVec3::new(0.0, 0.0, -6.0))) < 0.0);
        assert!(g.value(g.sample_below(DVec3::new(0.0, 0.0, -11.0))) > 0.0);
    }
}
