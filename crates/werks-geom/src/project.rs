//! SculptWerks — Project | v0.0.41 | Thursday 3 December 2026
//!
//! Points pulled onto a target surface, the suite's Project (SD-SW-005):
//! the Shrinkwrap modifier's (production notes §4.4) and, later, Scene
//! Project's. Free of any mesh type: the target is points, triangles and
//! their BVH.
//!
//! * **Nearest Surface Point:** the target's closest point, through the
//!   BVH (`bvh.rs`, Ericson's closest point, `closest.rs`).
//! * **Along Normal:** the nearer of the first hits along the point's
//!   normal and against it; with neither, the closest point.
//! * **Max Distance:** a point further than this from where it would go
//!   stays put (0: no limit).
//! * **Offset:** the point is left this far off the target along the
//!   target's face normal there (out positive).
//!
//! Run on every core.

use glam::DVec3;

use crate::bvh::TriangleBvh;

/// How a point finds its place on the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The target's closest point.
    Nearest,
    /// Along the point's normal, either way.
    AlongNormal,
}

/// Project's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    /// How a point finds its place.
    pub mode: Mode,
    /// Points further than this stay put, mm; 0 for no limit.
    pub max_distance: f64,
    /// Left this far off the target along its normal, mm.
    pub offset: f64,
}

/// The surface projected onto.
pub struct Target<'a> {
    /// Its points.
    pub points: &'a [[f32; 3]],
    /// Its triangles, three point numbers each.
    pub triangles: &'a [u32],
    /// Their BVH.
    pub bvh: &'a TriangleBvh,
}

impl Target<'_> {
    fn corner(&self, t: u32, k: usize) -> DVec3 {
        DVec3::from(self.points[self.triangles[t as usize * 3 + k] as usize].map(f64::from))
    }

    /// Triangle `t`'s unit normal (zero if it has no area).
    fn normal(&self, t: u32) -> DVec3 {
        let (a, b, c) = (self.corner(t, 0), self.corner(t, 1), self.corner(t, 2));
        (b - a).cross(c - a).normalize_or_zero()
    }

    /// Where `p` (normal `n`, unit or zero) goes, if within reach.
    pub fn place(&self, p: DVec3, n: DVec3, values: &Values) -> Option<DVec3> {
        let reach = if values.max_distance > 0.0 {
            values.max_distance
        } else {
            f64::INFINITY
        };
        let along = (values.mode == Mode::AlongNormal && n != DVec3::ZERO)
            .then(|| {
                [n, -n]
                    .into_iter()
                    .filter_map(|d| self.bvh.ray_cast(self.points, self.triangles, p, d))
                    .min_by(|a, b| a.t.total_cmp(&b.t))
            })
            .flatten()
            .filter(|h| h.t <= reach)
            .map(|h| (h.point, h.triangle));
        let (at, t) = match along {
            Some(hit) => hit,
            None => {
                let q = self.bvh.nearest(self.points, self.triangles, p, reach)?;
                (q.point, q.triangle)
            }
        };
        Some(at + self.normal(t) * values.offset)
    }
}

/// Each point's normal: the area-weighted sum of its triangles' normals,
/// unit (zero where it has none).
pub fn point_normals(points: &[[f32; 3]], triangles: &[u32]) -> Vec<DVec3> {
    let mut n = vec![DVec3::ZERO; points.len()];
    let p = |i: u32| DVec3::from(points[i as usize].map(f64::from));
    for t in triangles.as_chunks::<3>().0 {
        let w = (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0]));
        for &v in t {
            n[v as usize] += w;
        }
    }
    n.iter().map(|v| v.normalize_or_zero()).collect()
}

/// Where each of `points` (normals `normals`) goes on `target`, on every
/// core; `None` for a point out of reach.
pub fn project(
    target: &Target<'_>,
    points: &[DVec3],
    normals: &[DVec3],
    values: &Values,
) -> Vec<Option<DVec3>> {
    let mut out = vec![None; points.len()];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let per = points.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (k, chunk) in out.chunks_mut(per).enumerate() {
            scope.spawn(move || {
                for (i, slot) in chunk.iter_mut().enumerate() {
                    let j = k * per + i;
                    let n = normals.get(j).copied().unwrap_or(DVec3::ZERO);
                    *slot = target.place(points[j], n, values);
                }
            });
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unit-ish octahedron sphere of radius `r`, subdivided `levels`
    /// times, its points pushed out to the sphere.
    fn sphere(r: f64, levels: usize) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut pts: Vec<DVec3> = vec![
            DVec3::X,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
        ];
        let mut tris: Vec<[u32; 3]> = vec![
            [0, 2, 4],
            [2, 1, 4],
            [1, 3, 4],
            [3, 0, 4],
            [2, 0, 5],
            [1, 2, 5],
            [3, 1, 5],
            [0, 3, 5],
        ];
        for _ in 0..levels {
            let mut mid = std::collections::HashMap::new();
            let mut next = Vec::new();
            for t in &tris {
                let mut m = [0u32; 3];
                for k in 0..3 {
                    let (a, b) = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
                    m[k] = *mid.entry((a, b)).or_insert_with(|| {
                        pts.push((pts[a as usize] + pts[b as usize]).normalize());
                        (pts.len() - 1) as u32
                    });
                }
                next.push([t[0], m[0], m[2]]);
                next.push([m[0], t[1], m[1]]);
                next.push([m[2], m[1], t[2]]);
                next.push(m);
            }
            tris = next;
        }
        let points = pts
            .iter()
            .map(|p| (p.normalize() * r).as_vec3().to_array())
            .collect();
        (points, tris.into_iter().flatten().collect())
    }

    #[test]
    fn points_land_on_the_target() {
        let (points, tris) = sphere(10.0, 5);
        let bvh = TriangleBvh::build(&points, &tris);
        let target = Target {
            points: &points,
            triangles: &tris,
            bvh: &bvh,
        };
        let nearest = Values {
            mode: Mode::Nearest,
            max_distance: 0.0,
            offset: 0.0,
        };
        // A shrunk sphere's points go back out to radius 10 (within the
        // faceting of a level-5 sphere's flat faces).
        let inside: Vec<DVec3> = (0..50)
            .map(|i| {
                let a = i as f64 * 0.37;
                DVec3::new(a.cos() * a.sin().abs(), a.sin(), (a * 0.7).cos()).normalize() * 9.0
            })
            .collect();
        for q in project(&target, &inside, &[], &nearest)
            .into_iter()
            .flatten()
        {
            assert!((q.length() - 10.0).abs() < 0.01, "{}", q.length());
        }
        // Max Distance: a point 5 mm in stays put under a 2 mm limit.
        let far = DVec3::new(5.0, 0.0, 0.0);
        let limited = Values {
            max_distance: 2.0,
            ..nearest
        };
        assert_eq!(target.place(far, DVec3::ZERO, &limited), None);
        // Offset: 0.5 mm out from the surface.
        let out = Values {
            offset: 0.5,
            ..nearest
        };
        let q = target
            .place(DVec3::new(0.0, 0.0, 9.0), DVec3::ZERO, &out)
            .unwrap();
        assert!((q.length() - 10.5).abs() < 0.01, "{}", q.length());
    }

    #[test]
    fn along_the_normal_takes_the_hit_that_way() {
        // Two parallel squares 10 mm apart; a point between, its normal
        // along X, nearer the second square sideways but hit along +Z.
        let points = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
        ];
        // The bottom faces down, the top up.
        let tris = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7];
        let bvh = TriangleBvh::build(&points, &tris);
        let target = Target {
            points: &points,
            triangles: &tris,
            bvh: &bvh,
        };
        let v = Values {
            mode: Mode::AlongNormal,
            max_distance: 0.0,
            offset: 0.0,
        };
        // At z = 3, along ±Z: the nearer hit is the bottom square.
        let q = target
            .place(DVec3::new(5.0, 5.0, 3.0), DVec3::Z, &v)
            .unwrap();
        assert!((q - DVec3::new(5.0, 5.0, 0.0)).length() < 1e-9);
        // At z = 7: the top.
        let q = target
            .place(DVec3::new(5.0, 5.0, 7.0), DVec3::Z, &v)
            .unwrap();
        assert!((q - DVec3::new(5.0, 5.0, 10.0)).length() < 1e-9);
        // The normals point the way the faces face.
        let n = point_normals(&points, &tris);
        assert!(n[0].z < 0.0 && n[6].z > 0.0);
    }
}
