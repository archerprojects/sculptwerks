//! SculptWerks — generated test meshes | v0.0.1 | Friday 13 November 2026
//!
//! Meshes generated in code, for the canvas and the automated tests: a
//! wavy surface of any size, for display at scale, and a box of quads.

use crate::raw::RawMesh;

/// Side of the wavy surface, in millimetres.
const SURFACE_SIZE: f32 = 200.0;
/// Height of its waves, in millimetres.
const WAVE_HEIGHT: f32 = 8.0;
/// Length of its waves, in millimetres.
const WAVE_LENGTH: f32 = 50.0;

/// cell), centred on the origin, 200 mm across.
pub fn wavy_surface(triangles: usize) -> RawMesh {
    let cells = ((triangles.max(2) as f64 / 2.0).sqrt().ceil() as usize).max(1);
    let side = cells + 1;
    let mut m = RawMesh::with_capacity(
        format!("Wavy Surface ({} Triangles)", cells * cells * 2),
        side * side,
        cells * cells * 2,
        3,
    );
    let step = SURFACE_SIZE / cells as f32;
    let k = std::f32::consts::TAU / WAVE_LENGTH;
    for j in 0..side {
        for i in 0..side {
            let x = i as f32 * step - SURFACE_SIZE / 2.0;
            let y = j as f32 * step - SURFACE_SIZE / 2.0;
            let z = WAVE_HEIGHT * (k * x).sin() * (k * y).cos();
            m.add_vertex([x, y, z]);
        }
    }
    for j in 0..cells {
        for i in 0..cells {
            let a = (j * side + i) as u32;
            let b = a + 1;
            let c = a + side as u32 + 1;
            let d = a + side as u32;
            m.add_face(&[a, b, c]);
            m.add_face(&[a, c, d]);
        }
    }
    m
}

/// ground plane, faces turned outward.
pub fn quad_box(size: f32) -> RawMesh {
    let mut m = RawMesh::with_capacity("Quad Box", 8, 6, 4);
    let h = size / 2.0;
    for z in [0.0, size] {
        for (x, y) in [(-h, -h), (h, -h), (h, h), (-h, h)] {
            m.add_vertex([x, y, z]);
        }
    }
    for face in [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ] {
        m.add_face(&face);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_reaches_the_triangle_count() {
        let m = wavy_surface(1000);
        assert!(m.face_count() >= 1000);
        assert!(m.face_count() < 1200);
        assert_eq!(m.triangle_count(), m.face_count());
        let (lo, hi) = m.bounds().unwrap();
        assert_eq!((lo[0], hi[0]), (-100.0, 100.0));
        assert!(hi[2] <= WAVE_HEIGHT && lo[2] >= -WAVE_HEIGHT);
    }

    #[test]
    fn the_box_is_six_quads_facing_out() {
        let m = quad_box(20.0);
        assert_eq!((m.vertex_count(), m.face_count()), (8, 6));
        assert_eq!(m.triangle_count(), 12);
        // Each face's normal points away from the box's centre.
        let c = [0.0f32, 0.0, 10.0];
        let p = m.positions();
        for f in 0..6 {
            let v = m.face(f);
            let (a, b, d) = (p[v[0] as usize], p[v[1] as usize], p[v[3] as usize]);
            let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let w = [d[0] - a[0], d[1] - a[1], d[2] - a[2]];
            let n = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            let out = [a[0] - c[0], a[1] - c[1], a[2] - c[2]];
            assert!(
                n[0] * out[0] + n[1] * out[1] + n[2] * out[2] > 0.0,
                "face {f}"
            );
        }
    }
}
