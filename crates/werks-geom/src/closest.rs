//! SculptWerks — closest points | v0.0.1 | Friday 13 November 2026
//!
//! The point of a triangle closest to a given point, in `f64`, by
//! Ericson's region test (*Real-Time Collision Detection*, §5.1.5): which
//! corner, edge or the inside the point projects onto, found from dot
//! products alone, with the barycentric shares of the closest point. The
//! BVH's nearest-point search (`bvh.rs`) uses it for distance fields.

use glam::DVec3;

/// The point of triangle `a b c` closest to `p`, and its barycentric shares
/// of `a`, `b` and `c`.
pub fn closest_on_triangle(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> (DVec3, [f64; 3]) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (a, [1.0, 0.0, 0.0]);
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (b, [0.0, 1.0, 0.0]);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (a + ab * v, [1.0 - v, v, 0.0]);
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (c, [0.0, 0.0, 1.0]);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (a + ac * w, [1.0 - w, 0.0, w]);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (b + (c - b) * w, [0.0, 1.0 - w, w]);
    }
    let denom = va + vb + vc;
    if denom == 0.0 {
        // A triangle with no area: its nearest corner.
        return [
            (a, [1.0, 0.0, 0.0]),
            (b, [0.0, 1.0, 0.0]),
            (c, [0.0, 0.0, 1.0]),
        ]
        .into_iter()
        .min_by(|x, y| {
            (x.0 - p)
                .length_squared()
                .total_cmp(&(y.0 - p).length_squared())
        })
        .unwrap_or((a, [1.0, 0.0, 0.0]));
    }
    let (v, w) = (vb / denom, vc / denom);
    (a + ab * v + ac * w, [1.0 - v - w, v, w])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_region_gives_its_closest_point() {
        let (a, b, c) = (DVec3::ZERO, DVec3::X, DVec3::Y);
        let at = |x, y, z| closest_on_triangle(DVec3::new(x, y, z), a, b, c);
        assert!(
            (at(0.2, 0.2, 3.0).0 - DVec3::new(0.2, 0.2, 0.0)).length() < 1e-12,
            "inside"
        );
        assert_eq!(at(-1.0, -1.0, 0.0), (a, [1.0, 0.0, 0.0]), "corner a");
        assert_eq!(at(2.0, -0.5, 0.0).0, b, "corner b");
        assert_eq!(at(0.5, -1.0, 0.0).0, DVec3::new(0.5, 0.0, 0.0), "edge ab");
        let (q, s) = at(1.0, 1.0, 0.0);
        assert!((q - DVec3::new(0.5, 0.5, 0.0)).length() < 1e-12, "edge bc");
        assert!((s[1] - 0.5).abs() < 1e-12 && (s[2] - 0.5).abs() < 1e-12);
    }
}
