//! SculptWerks — ray picking | v0.0.1 | Friday 13 November 2026
//!
//! Casts a ray into a mesh's display triangles and returns the nearest hit.
//! Used by zoom to the cursor, and later by selection, the fault dots and the
//! 3D cursor.
//!
//! Intersection uses the Möller–Trumbore ray/triangle test (T. Möller and
//! B. Trumbore, "Fast, Minimum Storage Ray-Triangle Intersection", 1997),
//! in `f64` on the `f32` points (every `f32` converts exactly).
//! [`ray_cast_triangles`] scans every triangle; the BVH in [`crate::bvh`]
//! gives the same results faster.

use glam::DVec3;

/// The nearest triangle hit along a ray.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// Distance along the (unit) ray direction.
    pub t: f64,
    /// The hit point.
    pub point: DVec3,
    /// The display triangle hit: its index in the triangle list.
    pub triangle: u32,
}

/// Point `i` of `points` in `f64`.
pub(crate) fn point(points: &[[f32; 3]], i: u32) -> DVec3 {
    let p = points[i as usize];
    DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// Triangle `t`'s corners: `triangles` holds three point indices each.
pub(crate) fn corners(points: &[[f32; 3]], triangles: &[u32], t: u32) -> [DVec3; 3] {
    let k = t as usize * 3;
    [
        point(points, triangles[k]),
        point(points, triangles[k + 1]),
        point(points, triangles[k + 2]),
    ]
}

/// Casts a ray from `origin` along `dir` through every triangle and returns
/// the nearest hit in front of the origin. Both sides of a triangle count.
pub fn ray_cast_triangles(
    points: &[[f32; 3]],
    triangles: &[u32],
    origin: DVec3,
    dir: DVec3,
) -> Option<RayHit> {
    let dir = dir.try_normalize()?;
    let mut best: Option<RayHit> = None;
    for t in 0..(triangles.len() / 3) as u32 {
        if let Some(d) = ray_triangle(origin, dir, corners(points, triangles, t))
            && best.is_none_or(|b| d < b.t)
        {
            best = Some(RayHit {
                t: d,
                point: origin + dir * d,
                triangle: t,
            });
        }
    }
    best
}

/// Möller–Trumbore. Returns the ray parameter of the hit, if it is in front
/// of the origin. Rays parallel to the triangle (to within `f64` resolution)
/// miss.
pub fn ray_triangle(origin: DVec3, dir: DVec3, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() <= f64::EPSILON * e1.length() * e2.length() {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.0).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64, z: f64) -> DVec3 {
        DVec3::new(x, y, z)
    }

    /// Two 10 mm squares, at z = 0 and z = 5, two triangles each.
    fn plates() -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut p = Vec::new();
        for z in [0.0, 5.0] {
            p.extend([
                [0.0, 0.0, z],
                [10.0, 0.0, z],
                [10.0, 10.0, z],
                [0.0, 10.0, z],
            ]);
        }
        (p, vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7])
    }

    #[test]
    fn hits_the_nearest_from_either_side() {
        let (p, t) = plates();
        let hit = ray_cast_triangles(&p, &t, v(5.0, 5.0, 20.0), -DVec3::Z).unwrap();
        assert!((hit.point - v(5.0, 5.0, 5.0)).length() < 1e-12);
        assert!(hit.triangle >= 2, "the upper plate");
        let below = ray_cast_triangles(&p, &t, v(5.0, 5.0, -3.0), DVec3::Z).unwrap();
        assert!((below.t - 3.0).abs() < 1e-12);
        assert!(ray_cast_triangles(&p, &t, v(50.0, 5.0, 20.0), -DVec3::Z).is_none());
        assert!(
            ray_cast_triangles(&p, &t, v(5.0, 5.0, 20.0), DVec3::Z).is_none(),
            "behind the origin"
        );
    }

    #[test]
    fn edge_on_rays_miss() {
        let (p, t) = plates();
        assert!(ray_cast_triangles(&p, &t, v(-5.0, 5.0, 0.0), DVec3::X).is_none());
        assert!(ray_cast_triangles(&p, &t, v(5.0, 5.0, 20.0), DVec3::ZERO).is_none());
    }
}
