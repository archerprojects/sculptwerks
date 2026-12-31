//! SculptWerks — wall thickness | v0.0.32 | Tuesday 24 November 2026
//!
//! The suite's one thickness measurement, taken whole (production notes
//! §4.7, §5; SD-SW-005), for the Uniformity Check (`uniformity.rs`). Free
//! of UI: it reads
//! a mesh and returns numbers.
//!
//! **Local thickness** (Overwatch, Monday 23 November 2026; Hildebrand and
//! Rüegsegger, "A new method for the model-independent assessment of
//! thickness in three-dimensional images", Journal of Microscopy, 1997, as
//! BoneJ measures it): the thickness at a point of the surface is the
//! diameter of the largest ball inside the part that holds the point.
//!
//! 1. **Samples.** The surface is sampled at about [`Values::spacing`]
//!    apart: each display triangle cut into `k × k` like triangles, `k` its
//!    longest edge over the spacing, a sample at each one's centre with the
//!    triangle's normal.
//! 2. **Balls.** At each sample, the largest ball inside the part tangent
//!    there is found by shrinking (Ma, Bai, Abdel-Malek, "3D medial axis
//!    point approximation using nearest neighbors and the normal field",
//!    The Visual Computer, 2012): from a ball reaching halfway to the
//!    surface met straight inward, the surface point nearest its centre is
//!    found through the BVH; while it is nearer than the radius, the ball is
//!    shrunk to the one tangent at the sample and through that point,
//!    `r = |q − p|² / (2 n·(q − p))`.
//! 3. **Lift.** Each sample takes the largest of those balls that holds it
//!    (a grid over the balls' centres finds them), so a plate's rim reads
//!    the plate, not the small ball tangent a third of the way up its side.
//!    Only balls up to [`Values::lift`] across lift, which bounds the cost;
//!    anything thicker reads at least its own ball. A ball holds a sample
//!    within [`LIFT_SLACK`] of its radius beyond its surface: at a
//!    square convex edge the surface lies outside every full-size ball by
//!    up to √2 − 1 of its radius, at a corner of three square faces by
//!    √3 − 1, so without the slack those bands would read thinner toward
//!    the edge (Overwatch, Monday 23 November 2026: √3 − 1, corners
//!    right). Sharper (knife) edges still read thin, as they are. The cost:
//!    a thin rib within about 0.73 of a thick wall's half-thickness of it
//!    reads as that wall.
//!
//! A face reads its samples' least, a point its faces' area-weighted mean.
//! Inward is against the normal: the mesh must face out (Orient first).

use crate::raw::RawMesh;
use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;

/// Most shrinking steps for one ball.
const MAX_STEPS: usize = 64;
/// A ball whose nearest surface is within this share of its radius has
/// none inside.
const SETTLED: f64 = 1e-6;

/// The thickness of a mesh's walls.
#[derive(Debug, Clone, Default)]
pub struct Thickness {
    /// Each live face's thickness, mm (raw numbering; removed faces NaN):
    /// its samples' least.
    pub faces: Vec<f64>,
    /// Each point's thickness, mm: its faces' area-weighted mean; NaN
    /// for a point no live face uses.
    pub points: Vec<f64>,
    /// The thinnest and thickest face, mm.
    pub range: (f64, f64),
    /// The mean over the surface, by area, mm.
    pub mean: f64,
}

impl Thickness {
    /// The live faces thinner than `minimum` mm.
    pub fn thin_faces(&self, minimum: f64) -> Vec<u32> {
        (0..self.faces.len() as u32)
            .filter(|&f| self.faces[f as usize] < minimum)
            .collect()
    }

    /// The live faces thicker than `maximum` mm (a profile's maximum wall).
    /// Read only up to the lift: take the values from
    /// [`Values::for_walls`] so the lift reaches past the maximum.
    pub fn thick_faces(&self, maximum: f64) -> Vec<u32> {
        (0..self.faces.len() as u32)
            .filter(|&f| self.faces[f as usize] > maximum)
            .collect()
    }

    /// The area thicker than `maximum` mm, mm², over `mesh`.
    pub fn thick_area(&self, mesh: &RawMesh, maximum: f64) -> f64 {
        self.thick_faces(maximum)
            .into_iter()
            .map(|f| face_area(mesh, f as usize))
            .sum()
    }

    /// The area thinner than `minimum` mm, mm², over `mesh`.
    pub fn thin_area(&self, mesh: &RawMesh, minimum: f64) -> f64 {
        self.thin_faces(minimum)
            .into_iter()
            .map(|f| face_area(mesh, f as usize))
            .sum()
    }
}

fn pos(mesh: &RawMesh, v: u32) -> DVec3 {
    DVec3::from(mesh.positions()[v as usize].map(f64::from))
}

fn face_area(mesh: &RawMesh, f: usize) -> f64 {
    let c = mesh.face(f);
    (1..c.len() - 1)
        .map(|i| {
            let (a, b, d) = (pos(mesh, c[0]), pos(mesh, c[i]), pos(mesh, c[i + 1]));
            (b - a).cross(d - a).length() / 2.0
        })
        .sum()
}

/// The inscribed ball's radius at `p`, inward normal `n` (unit), `limit`
/// the largest it may be.
pub fn ball(
    points: &[[f32; 3]],
    tris: &[u32],
    bvh: &TriangleBvh,
    p: DVec3,
    n: DVec3,
    limit: f64,
) -> f64 {
    // Start at half the way straight in to the surface opposite.
    let start = p + n * (limit * 1e-9).max(1e-9);
    let mut r = bvh
        .ray_cast(points, tris, start, n)
        .map_or(limit, |h| (h.t / 2.0).min(limit));
    for _ in 0..MAX_STEPS {
        if r <= 1e-9 {
            return 0.0;
        }
        let c = p + n * r;
        let Some(q) = bvh.nearest(points, tris, c, r) else {
            return r;
        };
        if q.distance >= r * (1.0 - SETTLED) {
            return r;
        }
        let d = q.point - p;
        let along = n.dot(d);
        let next = if along > 1e-15 {
            d.length_squared() / (2.0 * along)
        } else {
            0.0
        };
        // Always smaller: at worst halved.
        r = if next < r { next } else { r / 2.0 };
    }
    r
}

/// How finely to measure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    /// About how far apart the samples lie, mm.
    pub spacing: f64,
    /// The largest ball, across, that lifts the samples it holds, mm.
    pub lift: f64,
}

impl Values {
    /// For a check against `minimum` mm (0: none) on `mesh`: samples a
    /// quarter of the minimum apart (half reads a 2 mm plate's rim 0.02 mm
    /// thin, outside a 0.01 mm acceptance; [`MAX_SAMPLES`] widens it on a large
    /// part), balls up to four times it lifting; with none, the
    /// part's size over 400 and over 20. Readings above the lift are not
    /// lifted, so read at about the lift: thick enough, not measured.
    pub fn for_minimum(mesh: &RawMesh, minimum: f64) -> Values {
        let size = mesh.bounds().map_or(1.0, |(lo, hi)| {
            (DVec3::from(hi.map(f64::from)) - DVec3::from(lo.map(f64::from))).length()
        });
        if minimum > 0.0 {
            Values {
                spacing: minimum / 4.0,
                lift: 4.0 * minimum,
            }
        } else {
            Values {
                spacing: size / 400.0,
                lift: size / 20.0,
            }
        }
    }
}

/// How far beyond its radius a ball still holds a sample, as a share of
/// the radius: √3 − 1, a corner of three square faces.
pub const LIFT_SLACK: f64 = 0.732_050_9;

impl Values {
    /// As [`Values::for_minimum`], the lift raised to a quarter past
    /// `maximum` mm when given, so walls over it read over it.
    pub fn for_walls(mesh: &RawMesh, minimum: f64, maximum: Option<f64>) -> Values {
        let mut v = Values::for_minimum(mesh, minimum);
        if let Some(m) = maximum.filter(|m| *m > 0.0) {
            v.lift = v.lift.max(1.25 * m);
        }
        v
    }
}

/// Most samples taken: beyond, the spacing is widened.
pub const MAX_SAMPLES: usize = 2_000_000;

/// One sample: where, on which display triangle, the share of the
/// triangle's area it stands for.
pub(crate) struct Sample {
    pub(crate) at: DVec3,
    pub(crate) normal: DVec3,
    pub(crate) triangle: u32,
    pub(crate) area: f64,
}

/// Each display triangle cut `k × k`, `k` its longest edge over `spacing`.
pub(crate) fn samples(points: &[[f32; 3]], tris: &[u32], spacing: f64) -> Vec<Sample> {
    let corner = |t: usize, j: usize| DVec3::from(points[tris[t * 3 + j] as usize].map(f64::from));
    let cuts = |t: usize, spacing: f64| {
        let (a, b, c) = (corner(t, 0), corner(t, 1), corner(t, 2));
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        ((longest / spacing).ceil() as usize).clamp(1, 4096)
    };
    let count = tris.len() / 3;
    let mut spacing = spacing.max(1e-6);
    while (0..count).map(|t| cuts(t, spacing).pow(2)).sum::<usize>() > MAX_SAMPLES {
        spacing *= 1.5;
    }
    let mut out = Vec::new();
    for t in 0..count {
        let (a, b, c) = (corner(t, 0), corner(t, 1), corner(t, 2));
        let cross = (b - a).cross(c - a);
        let Some(normal) = cross.try_normalize() else {
            continue;
        };
        let k = cuts(t, spacing);
        let area = cross.length() / 2.0 / (k * k) as f64;
        let (u, v) = ((b - a) / k as f64, (c - a) / k as f64);
        for i in 0..k {
            for j in 0..k - i {
                // The upright small triangle, and the inverted one beside it.
                let base = a + u * i as f64 + v * j as f64;
                out.push(Sample {
                    at: base + (u + v) / 3.0,
                    normal,
                    triangle: t as u32,
                    area,
                });
                if i + j + 1 < k {
                    out.push(Sample {
                        at: base + (u + v) * (2.0 / 3.0),
                        normal,
                        triangle: t as u32,
                        area,
                    });
                }
            }
        }
    }
    out
}

/// Runs `work` over `0..count` on every core, each index's result in its
/// slot.
pub(crate) fn parallel<T: Send + Default + Clone>(
    count: usize,
    work: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let mut out = vec![T::default(); count];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let per = count.div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        for (k, chunk) in out.chunks_mut(per).enumerate() {
            let work = &work;
            scope.spawn(move || {
                for (i, slot) in chunk.iter_mut().enumerate() {
                    *slot = work(k * per + i);
                }
            });
        }
    });
    out
}

/// Measures `mesh`'s walls by `values`, on every core.
pub fn thickness(mesh: &RawMesh, values: &Values) -> Thickness {
    let points = mesh.positions();
    let tris = mesh.triangles();
    let tri_face = crate::selection::triangle_faces(mesh);
    let mut out = Thickness {
        faces: vec![f64::NAN; mesh.face_count()],
        points: vec![f64::NAN; mesh.vertex_count()],
        ..Thickness::default()
    };
    let Some((lo, hi)) = mesh.bounds() else {
        return out;
    };
    if tris.is_empty() {
        return out;
    }
    let limit = (DVec3::from(hi.map(f64::from)) - DVec3::from(lo.map(f64::from))).length() / 2.0;
    let bvh = TriangleBvh::build(points, &tris);
    let samples = samples(points, &tris, values.spacing);

    // 2. Each sample's tangent ball, its radius.
    let radius = parallel(samples.len(), |i| {
        let s = &samples[i];
        ball(points, &tris, &bvh, s.at, -s.normal, limit)
    });

    // 3. Lift: each sample takes the largest ball holding it, of those up
    // to `lift` across, through a grid of their centres.
    let cap = values.lift / 2.0;
    let cell = (cap * (1.0 + LIFT_SLACK)).max(1e-6);
    let key = |p: DVec3| {
        let q = (p / cell).floor();
        (q.x as i64, q.y as i64, q.z as i64)
    };
    let mut grid: std::collections::HashMap<(i64, i64, i64), Vec<u32>> =
        std::collections::HashMap::new();
    for (i, s) in samples.iter().enumerate() {
        let r = radius[i];
        if r > 0.0 && r <= cap {
            grid.entry(key(s.at - s.normal * r))
                .or_default()
                .push(i as u32);
        }
    }
    let local = parallel(samples.len(), |i| {
        let p = samples[i].at;
        let mut best = radius[i];
        let (x, y, z) = key(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = grid.get(&(x + dx, y + dy, z + dz)) else {
                        continue;
                    };
                    for &j in list {
                        let r = radius[j as usize];
                        if r > best {
                            let s = &samples[j as usize];
                            let c = s.at - s.normal * r;
                            if (p - c).length() <= r * (1.0 + LIFT_SLACK) + 1e-9 {
                                best = r;
                            }
                        }
                    }
                }
            }
        }
        2.0 * best
    });

    // A face: its samples' least. A point: its faces' area-weighted mean.
    let mut tri_area = vec![0.0f64; tris.len() / 3];
    for (s, &d) in samples.iter().zip(&local) {
        let f = tri_face[s.triangle as usize] as usize;
        let slot = &mut out.faces[f];
        *slot = if slot.is_nan() { d } else { slot.min(d) };
        tri_area[s.triangle as usize] += s.area;
    }
    let mut sum = vec![0.0f64; mesh.vertex_count()];
    let mut weight = vec![0.0f64; mesh.vertex_count()];
    let (mut total, mut area_sum) = (0.0, 0.0);
    for (t, &area) in tri_area.iter().enumerate() {
        let d = out.faces[tri_face[t] as usize];
        if d.is_nan() {
            continue;
        }
        for j in 0..3 {
            let v = tris[t * 3 + j] as usize;
            sum[v] += d * area;
            weight[v] += area;
        }
        total += d * area;
        area_sum += area;
    }
    for v in 0..sum.len() {
        if weight[v] > 0.0 {
            out.points[v] = sum[v] / weight[v];
        }
    }
    let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
    for f in out.faces.iter().filter(|f| !f.is_nan()) {
        lo = lo.min(*f);
        hi = hi.max(*f);
    }
    out.range = if lo.is_finite() { (lo, hi) } else { (0.0, 0.0) };
    out.mean = if area_sum > 0.0 {
        total / area_sum
    } else {
        0.0
    };
    out
}

/// A point's thickness as the weight colours draw it (red 1 to blue 0):
/// 1 at or under `minimum`, 0 at twice it and over; with no minimum
/// (0), red at `range`'s thinnest and blue at its thickest.
pub fn shade(thickness: f64, minimum: f64, range: (f64, f64)) -> f32 {
    if thickness.is_nan() {
        return -1.0;
    }
    let (lo, hi) = if minimum > 0.0 {
        (minimum, 2.0 * minimum)
    } else {
        range
    };
    if hi <= lo {
        return 1.0;
    }
    (1.0 - (thickness - lo) / (hi - lo)).clamp(0.0, 1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALUES: Values = Values {
        spacing: 0.5,
        lift: 8.0,
    };

    /// A closed box of quads from `lo` to `hi`, facing out (or in).
    fn add_box(m: &mut RawMesh, lo: [f32; 3], hi: [f32; 3], inward: bool) {
        let base = m.vertex_count() as u32;
        for i in 0..8u32 {
            let b = |k: u32| {
                if i & (1 << k) != 0 {
                    hi[k as usize]
                } else {
                    lo[k as usize]
                }
            };
            m.add_vertex([b(0), b(1), b(2)]);
        }
        for f in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            let mut f = f.map(|k| base + k).to_vec();
            if inward {
                f.reverse();
            }
            m.add_face(&f);
        }
    }

    #[test]
    fn a_plate_reads_its_thickness() {
        // 40 × 30 × 2 mm: top, bottom and every rim read 2 within 0.01 mm
        // (a 0.01 mm acceptance).
        let mut m = RawMesh::new("plate");
        add_box(&mut m, [0.0, 0.0, 0.0], [40.0, 30.0, 2.0], false);
        let t = thickness(&m, &VALUES);
        for f in 0..6 {
            assert!((t.faces[f] - 2.0).abs() < 0.01, "face {f}: {}", t.faces[f]);
        }
        assert!((t.range.0 - 2.0).abs() < 0.01 && (t.mean - 2.0).abs() < 0.01);
        assert_eq!(t.thin_faces(2.5).len(), 6);
        assert!(t.thin_faces(1.5).is_empty());
        assert!((t.thin_area(&m, 2.5) - (2.0 * 1200.0 + 2.0 * 80.0 + 2.0 * 60.0)).abs() < 1e-6);
    }

    #[test]
    fn a_hollow_box_reads_its_wall_not_its_width() {
        let mut m = RawMesh::new("shell");
        add_box(&mut m, [0.0, 0.0, 0.0], [20.0, 20.0, 20.0], false);
        add_box(&mut m, [1.5, 1.5, 1.5], [18.5, 18.5, 18.5], true);
        let t = thickness(&m, &VALUES);
        for f in 0..12 {
            assert!((t.faces[f] - 1.5).abs() < 0.01, "face {f}: {}", t.faces[f]);
        }
    }

    #[test]
    fn a_slanted_wall_is_not_overestimated() {
        // A wedge: a 10 mm square base rising to a 0.5 mm ridge over 20 mm.
        // Straight in from a sloping side the ray meets the base far off;
        // the ball is held by the other slope, so it reads thinner.
        let mut m = RawMesh::new("wedge");
        for p in [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [4.75, 0.0, 20.0],
            [5.25, 0.0, 20.0],
            [5.25, 10.0, 20.0],
            [4.75, 10.0, 20.0],
        ] {
            m.add_vertex(p);
        }
        for f in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [1, 2, 6, 5],
            [3, 0, 4, 7],
        ] {
            m.add_face(&f);
        }
        let t = thickness(&m, &VALUES);
        // The sloping side's centre is at height 10, where the wedge is
        // 5.25 mm across; its ball is narrower than that.
        // Its least is down at the knife edge by the base, thin as it is.
        let side = t.faces[4];
        assert!((0.0..5.25).contains(&side), "{side}");
        let ray = {
            let tris = m.triangles();
            let bvh = TriangleBvh::build(m.positions(), &tris);
            let n = DVec3::new(-20.0, 0.0, -4.75).normalize();
            let c = DVec3::new(7.625, 5.0, 10.0);
            bvh.ray_cast(m.positions(), &tris, c + n * 1e-6, n)
                .unwrap()
                .t
        };
        assert!(side < ray, "ball {side} under the ray's {ray}");
    }

    #[test]
    fn the_shade_runs_red_at_the_minimum_to_blue_at_twice() {
        assert_eq!(shade(1.0, 2.0, (0.0, 9.0)), 1.0);
        assert_eq!(shade(3.0, 2.0, (0.0, 9.0)), 0.5);
        assert_eq!(shade(5.0, 2.0, (0.0, 9.0)), 0.0);
        assert_eq!(shade(1.0, 0.0, (1.0, 3.0)), 1.0);
        assert_eq!(shade(f64::NAN, 2.0, (0.0, 1.0)), -1.0);
    }

    #[test]
    fn walls_over_the_maximum_are_found() {
        // A 6 mm plate against a 4 mm maximum: every face over it; against
        // 8 mm, none. The lift reaches past the maximum.
        let mut m = RawMesh::new("slab");
        add_box(&mut m, [0.0, 0.0, 0.0], [30.0, 30.0, 6.0], false);
        let v = Values::for_walls(&m, 2.0, Some(8.0));
        assert!(v.lift >= 10.0);
        let t = thickness(&m, &v);
        assert_eq!(t.thick_faces(4.0).len(), 6);
        assert!(t.thick_faces(8.0).is_empty());
        assert!((t.thick_area(&m, 4.0) - (2.0 * 900.0 + 4.0 * 180.0)).abs() < 1e-6);
    }
}
