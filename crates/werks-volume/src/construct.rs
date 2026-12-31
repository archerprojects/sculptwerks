//! SculptWerks — construction on the field | v0.0.18 | Monday 16 November 2026
//!
//! The Volume tab's Construct tools as edits of the field (production notes
//! §4.1, §4.2; M06 0.0.18). Each is a shape given as a distance function,
//! joined into the field by the smooth union over a blend radius, or taken
//! from it by the smooth subtraction ([`join`]), and reported as one undo
//! step of the bricks it changed ([`BrickEdit`]):
//!
//! * **Primitives** ([`Primitive`], [`Placed`]): sphere, box, cylinder, cone
//!   and torus, each made to fill a unit box and then placed: a centre, a
//!   turn and a size along each of its own axes. A size that differs by axis
//!   scales the distance by the smallest size, which keeps it a bound (never
//!   over), as the band's extraction needs.
//! * **Spline Sweep** ([`Sweep`]): a circle or rectangle profile along a
//!   polyline (the clicked curve, laid as points close together): the union
//!   of each segment's capsule, or each segment's box, the rectangle kept
//!   upright by a frame carried along the curve.
//! * **Lathe** ([`Lathe`]): a profile in (radius, height) revolved about an
//!   axis, the profile closed along the axis; distance to its outline in the
//!   half-plane through each point (Quilez's polygon distance), negative
//!   inside.
//! * **Split** ([`split`]): the field cut sharp by a plane into the part
//!   on each side.
//!
//! Every computation is `f64` (production notes §2 item 8).

use werks_geom::{DQuat, DVec2, DVec3};
use werks_mesh::field::Field;

use crate::grid::{BAND, BRICK, BrickEdit, Grid, smooth_subtract, smooth_union};

/// A primitive, made to fill the box from −½ to ½ on each axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Primitive {
    /// A ball.
    #[default]
    Sphere,
    /// A box.
    Box,
    /// A cylinder along its Z.
    Cylinder,
    /// A cone along its Z, its point up.
    Cone,
    /// A ring about its Z, the tube a fifth of the box across.
    Torus,
}

impl Primitive {
    /// Every primitive, in the panel's order.
    pub const ALL: [Primitive; 5] = [
        Primitive::Sphere,
        Primitive::Box,
        Primitive::Cylinder,
        Primitive::Cone,
        Primitive::Torus,
    ];

    /// Its name on screen and as a new object's name.
    pub fn name(self) -> &'static str {
        match self {
            Primitive::Sphere => "Sphere",
            Primitive::Box => "Box",
            Primitive::Cylinder => "Cylinder",
            Primitive::Cone => "Cone",
            Primitive::Torus => "Torus",
        }
    }

    /// Distance from `q` (in the unit box's frame) to the primitive.
    pub fn distance(self, q: DVec3) -> f64 {
        match self {
            Primitive::Sphere => q.length() - 0.5,
            Primitive::Box => {
                let d = q.abs() - DVec3::splat(0.5);
                d.max(DVec3::ZERO).length() + d.max_element().min(0.0)
            }
            Primitive::Cylinder => {
                let d = DVec2::new(q.truncate().length() - 0.5, q.z.abs() - 0.5);
                d.max(DVec2::ZERO).length() + d.max_element().min(0.0)
            }
            Primitive::Cone => cone(q),
            Primitive::Torus => {
                // Tube radius 0.1, ring through 0.4: the ring fills the box
                // across and stands a fifth of it high.
                let ring = DVec2::new(q.truncate().length() - 0.4, q.z);
                ring.length() - 0.1
            }
        }
    }
}

/// Distance to the cone of base radius ½ at z = −½ and its point at
/// z = ½ (Quilez's capped cone, one radius 0).
fn cone(q: DVec3) -> f64 {
    let (r1, r2, h) = (0.5, 0.0, 0.5);
    let p = DVec2::new(q.truncate().length(), q.z);
    let k1 = DVec2::new(r2, h);
    let k2 = DVec2::new(r2 - r1, 2.0 * h);
    let ca = DVec2::new(
        p.x - p.x.min(if p.y < 0.0 { r1 } else { r2 }),
        p.y.abs() - h,
    );
    let t = ((k1 - p).dot(k2) / k2.dot(k2)).clamp(0.0, 1.0);
    let cb = p - k1 + k2 * t;
    let s = if cb.x < 0.0 && ca.y < 0.0 { -1.0 } else { 1.0 };
    s * ca.dot(ca).min(cb.dot(cb)).sqrt()
}

/// A primitive placed in the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Which.
    pub kind: Primitive,
    /// Its centre, mm.
    pub centre: DVec3,
    /// Its turn from the scene's axes.
    pub rotation: DQuat,
    /// Its size along each of its own axes, mm.
    pub size: DVec3,
}

impl Placed {
    /// Distance from `p` (mm), a bound where the size differs by axis.
    pub fn distance(&self, p: DVec3) -> f64 {
        let size = self.size.max(DVec3::splat(1e-6));
        let local = self.rotation.inverse() * (p - self.centre);
        self.kind.distance(local / size) * size.min_element()
    }

    /// The box round it, mm.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let half = self.size * 0.5;
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for i in 0..8 {
            let c = DVec3::new(
                if i & 1 == 0 { -half.x } else { half.x },
                if i & 2 == 0 { -half.y } else { half.y },
                if i & 4 == 0 { -half.z } else { half.z },
            );
            let w = self.centre + self.rotation * c;
            lo = lo.min(w);
            hi = hi.max(w);
        }
        (lo, hi)
    }
}

/// Spline Sweep's profile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Profile {
    /// A circle of this radius, mm.
    Circle(f64),
    /// A rectangle this wide and high, mm, its height kept upright.
    Rectangle(f64, f64),
}

/// A profile swept along a polyline.
#[derive(Debug, Clone, PartialEq)]
pub struct Sweep {
    /// The curve as points close together, mm.
    pub points: Vec<DVec3>,
    /// The profile.
    pub profile: Profile,
    /// Up, for the rectangle's height (the view's up).
    pub up: DVec3,
}

impl Sweep {
    /// Distance from `p` to the swept solid.
    pub fn distance(&self, p: DVec3) -> f64 {
        if self.points.len() == 1 {
            let r = match self.profile {
                Profile::Circle(r) => r,
                Profile::Rectangle(w, h) => w.min(h) * 0.5,
            };
            return (p - self.points[0]).length() - r;
        }
        self.points
            .windows(2)
            .map(|s| self.segment(p, s[0], s[1]))
            .fold(f64::INFINITY, f64::min)
    }

    fn segment(&self, p: DVec3, a: DVec3, b: DVec3) -> f64 {
        match self.profile {
            Profile::Circle(r) => capsule(p, a, b, r),
            Profile::Rectangle(w, h) => {
                let along = b - a;
                let len = along.length();
                if len <= 0.0 {
                    return (p - a).length() - w.min(h) * 0.5;
                }
                let t = along / len;
                // Up kept square to the segment; any square direction if
                // the segment runs along up.
                let mut up = self.up - t * self.up.dot(t);
                if up.length_squared() < 1e-12 {
                    up = t.any_orthonormal_vector();
                }
                let up = up.normalize();
                let side = t.cross(up);
                let q = p - (a + b) * 0.5;
                let local = DVec3::new(q.dot(side), q.dot(up), q.dot(t));
                let d = local.abs() - DVec3::new(w * 0.5, h * 0.5, len * 0.5);
                d.max(DVec3::ZERO).length() + d.max_element().min(0.0)
            }
        }
    }

    /// The box round it, mm.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let reach = match self.profile {
            Profile::Circle(r) => r,
            Profile::Rectangle(w, h) => (w * w + h * h).sqrt() * 0.5,
        };
        bounds_of(&self.points, reach)
    }
}

/// Distance to the capsule from `a` to `b`, radius `r`.
fn capsule(p: DVec3, a: DVec3, b: DVec3, r: f64) -> f64 {
    let ba = b - a;
    let len2 = ba.length_squared();
    let h = if len2 > 0.0 {
        ((p - a).dot(ba) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - ba * h).length() - r
}

/// A profile revolved about an axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Lathe {
    /// A point on the axis, mm.
    pub origin: DVec3,
    /// The axis's direction (unit).
    pub axis: DVec3,
    /// The profile as (radius, height) pairs, mm, then its mirror across
    /// the axis back to the start: a closed outline with no edge along the
    /// axis, so points on the axis read as inside ([`Lathe::closed`]).
    pub outline: Vec<DVec2>,
}

impl Lathe {
    /// A lathe from a drawn profile, each point (radius from the axis,
    /// height along it), the radius taken as it is (a profile drawn across
    /// the axis is folded onto its side); the profile closed across the
    /// axis at both ends. `None` with fewer than two points or no width.
    pub fn closed(origin: DVec3, axis: DVec3, drawn: &[DVec2]) -> Option<Self> {
        if drawn.len() < 2 {
            return None;
        }
        let mut outline: Vec<DVec2> = drawn.iter().map(|q| DVec2::new(q.x.abs(), q.y)).collect();
        if outline.iter().all(|q| q.x < 1e-9) {
            return None;
        }
        let mirror: Vec<DVec2> = outline
            .iter()
            .rev()
            .map(|q| DVec2::new(-q.x, q.y))
            .collect();
        outline.extend(mirror);
        Some(Self {
            origin,
            axis: axis.normalize(),
            outline,
        })
    }

    /// Distance from `p` to the revolved solid.
    pub fn distance(&self, p: DVec3) -> f64 {
        let q = p - self.origin;
        let h = q.dot(self.axis);
        let r = (q - self.axis * h).length();
        polygon(&self.outline, DVec2::new(r, h))
    }

    /// The box round it, mm.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let rmax = self.outline.iter().map(|q| q.x).fold(0.0, f64::max);
        let (hlo, hhi) = self
            .outline
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), q| {
                (a.min(q.y), b.max(q.y))
            });
        let ends = [self.origin + self.axis * hlo, self.origin + self.axis * hhi];
        bounds_of(&ends, rmax)
    }
}

/// Signed distance from `p` to the closed polygon `v` (Quilez's), negative
/// inside, whichever way round it runs.
fn polygon(v: &[DVec2], p: DVec2) -> f64 {
    let mut d = (p - v[0]).length_squared();
    let mut s = 1.0;
    let n = v.len();
    let mut j = n - 1;
    for i in 0..n {
        let e = v[j] - v[i];
        let w = p - v[i];
        let t = if e.length_squared() > 0.0 {
            (w.dot(e) / e.dot(e)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let b = w - e * t;
        d = d.min(b.dot(b));
        let c = [p.y >= v[i].y, p.y < v[j].y, e.x * w.y > e.y * w.x];
        if c.iter().all(|&x| x) || c.iter().all(|&x| !x) {
            s = -s;
        }
        j = i;
    }
    s * d.sqrt()
}

/// The box round `points`, grown by `reach`.
fn bounds_of(points: &[DVec3], reach: f64) -> (DVec3, DVec3) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &q in points {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    (lo - DVec3::splat(reach), hi + DVec3::splat(reach))
}

/// Joins the shape whose distance is `shape`, inside `lo`–`hi`, into
/// `grid` (`subtract`: takes it away), rounded over `blend` mm. Returns
/// the bricks changed, as one undo step.
pub fn join(
    grid: &mut Grid,
    shape: impl Fn(DVec3) -> f64 + Sync,
    lo: DVec3,
    hi: DVec3,
    subtract: bool,
    blend: f64,
) -> BrickEdit {
    let margin = DVec3::splat(blend.max(0.0) + grid.band() + grid.voxel * 2.0);
    let k = blend.max(0.0) as f32;
    let changed = grid.apply(lo - margin, hi + margin, |p, old| {
        let d = shape(p) as f32;
        if subtract {
            smooth_subtract(old, d, k)
        } else {
            smooth_union(old, d, k)
        }
    });
    BrickEdit {
        bricks: changed
            .into_iter()
            .map(|(b, vals, slot)| (b, (vals, slot), grid.snapshot(b)))
            .collect(),
    }
}

/// A new field holding only the shape, `voxel` mm apart.
pub fn new_field(voxel: f64, shape: impl Fn(DVec3) -> f64 + Sync, lo: DVec3, hi: DVec3) -> Grid {
    let margin = DVec3::splat(BAND * voxel + voxel * 2.0);
    let mut grid = Grid::new(voxel, lo - margin, hi + margin);
    join(&mut grid, shape, lo, hi, false, 0.0);
    grid
}

/// Split: the field cut sharp by the plane through `point` square to
/// `normal`; the part on the normal's side and the part behind. `None`
/// when either part would be empty (the plane misses the object).
pub fn split(field: &Field, point: DVec3, normal: DVec3) -> Option<(Grid, Grid)> {
    let n = normal.normalize_or_zero();
    if n == DVec3::ZERO {
        return None;
    }
    let part = |side: f64| {
        let mut grid = Grid::from_field(field);
        let (blo, bhi) = grid.brick_range();
        let lo = grid.position(blo.map(|b| b * BRICK as i64));
        let hi = grid.position(bhi.map(|b| b * BRICK as i64 - 1));
        // Keep where the plane's distance on this side is inside: the
        // sharp intersection with the half-space.
        grid.apply(lo, hi, |p, old| {
            old.max((-(p - point).dot(n) * side) as f32)
        });
        grid
    };
    let (front, back) = (part(1.0), part(-1.0));
    let solid = |g: &Grid| {
        g.bricks()
            .into_iter()
            .any(|b| g.brick(b).is_some_and(|v| v.iter().any(|&x| x < 0.0)))
    };
    (solid(&front) && solid(&back)).then_some((front, back))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::Surface;
    use crate::extract::tests::closed_manifold;

    fn ball(voxel: f64) -> Grid {
        let s = |p: DVec3| p.length() - 5.0;
        new_field(voxel, s, DVec3::splat(-5.0), DVec3::splat(5.0))
    }

    #[test]
    fn each_primitive_fills_its_unit_box() {
        for kind in Primitive::ALL {
            assert!(kind.distance(DVec3::ZERO) < 0.0 || kind == Primitive::Torus);
            // Every corner of the unit box is outside.
            assert!(kind.distance(DVec3::splat(0.6)) > 0.0, "{kind:?}");
            assert!(kind.distance(DVec3::splat(2.0)) > 1.0, "{kind:?}");
        }
        assert!(Primitive::Torus.distance(DVec3::new(0.4, 0.0, 0.0)) < 0.0);
        assert!((Primitive::Sphere.distance(DVec3::new(0.5, 0.0, 0.0))).abs() < 1e-12);
        assert!((Primitive::Box.distance(DVec3::new(0.0, 0.0, 0.7)) - 0.2).abs() < 1e-12);
        assert!((Primitive::Cylinder.distance(DVec3::new(0.8, 0.0, 0.0)) - 0.3).abs() < 1e-12);
        // The cone: its base edge on the surface, its point on it too.
        assert!(Primitive::Cone.distance(DVec3::new(0.5, 0.0, -0.5)).abs() < 1e-12);
        assert!(Primitive::Cone.distance(DVec3::new(0.0, 0.0, 0.5)).abs() < 1e-12);
        assert!(Primitive::Cone.distance(DVec3::new(0.0, 0.0, -0.4)) < 0.0);
    }

    #[test]
    fn a_placed_box_turns_and_sizes() {
        let p = Placed {
            kind: Primitive::Box,
            centre: DVec3::new(10.0, 0.0, 0.0),
            rotation: DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2),
            size: DVec3::new(20.0, 4.0, 4.0),
        };
        // Turned a quarter: its long side along Y.
        assert!(p.distance(DVec3::new(10.0, 9.0, 0.0)) < 0.0);
        assert!(p.distance(DVec3::new(19.0, 0.0, 0.0)) > 0.0);
        let (lo, hi) = p.bounds();
        assert!((hi.y - lo.y - 20.0).abs() < 1e-9 && (hi.x - lo.x - 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_primitive_joins_and_undoes() {
        let mut grid = ball(0.5);
        let before = grid.to_field();
        let box_ = Placed {
            kind: Primitive::Box,
            centre: DVec3::new(5.0, 0.0, 0.0),
            rotation: DQuat::IDENTITY,
            size: DVec3::splat(4.0),
        };
        let (lo, hi) = box_.bounds();
        let edit = join(&mut grid, |p| box_.distance(p), lo, hi, false, 1.0);
        assert!(!edit.is_empty());
        assert!(
            grid.sample(DVec3::new(6.5, 0.0, 0.0)) < 0.0,
            "the box is in"
        );
        closed_manifold(&Surface::of(&grid).mesh.compacted());
        edit.undo(&mut grid);
        assert_eq!(grid.to_field().bricks, before.bricks);
        // Subtracted: a bite out of the ball.
        let edit = join(&mut grid, |p| box_.distance(p), lo, hi, true, 0.5);
        assert!(grid.sample(DVec3::new(4.0, 0.0, 0.0)) > 0.0);
        closed_manifold(&Surface::of(&grid).mesh.compacted());
        edit.undo(&mut grid);
        edit.redo(&mut grid);
        assert!(grid.sample(DVec3::new(4.0, 0.0, 0.0)) > 0.0);
    }

    #[test]
    fn every_primitive_makes_a_closed_object() {
        for kind in Primitive::ALL {
            let p = Placed {
                kind,
                centre: DVec3::new(1.0, 2.0, 3.0),
                rotation: DQuat::from_rotation_x(0.3),
                size: DVec3::new(10.0, 8.0, 12.0),
            };
            let (lo, hi) = p.bounds();
            let grid = new_field(0.4, |q| p.distance(q), lo, hi);
            let m = Surface::of(&grid).mesh.compacted();
            assert!(m.face_count() > 100, "{kind:?}");
            closed_manifold(&m);
        }
    }

    #[test]
    fn a_sweep_lies_along_its_curve() {
        let points: Vec<DVec3> = (0..=20)
            .map(|i| {
                let a = i as f64 / 20.0 * std::f64::consts::PI;
                DVec3::new(10.0 * a.cos(), 10.0 * a.sin(), 0.0)
            })
            .collect();
        for profile in [Profile::Circle(1.5), Profile::Rectangle(3.0, 1.5)] {
            let s = Sweep {
                points: points.clone(),
                profile,
                up: DVec3::Z,
            };
            assert!(s.distance(DVec3::new(0.0, 10.0, 0.0)) < 0.0);
            assert!(s.distance(DVec3::ZERO) > 5.0);
            let (lo, hi) = s.bounds();
            let grid = new_field(0.3, |p| s.distance(p), lo, hi);
            closed_manifold(&Surface::of(&grid).mesh.compacted());
        }
        // The rectangle stands upright: 1.5 high, 3 wide.
        let s = Sweep {
            points: vec![DVec3::ZERO, DVec3::X * 10.0],
            profile: Profile::Rectangle(3.0, 1.5),
            up: DVec3::Z,
        };
        assert!(s.distance(DVec3::new(5.0, 1.4, 0.0)) < 0.0);
        assert!(s.distance(DVec3::new(5.0, 0.0, 1.0)) > 0.0);
    }

    #[test]
    fn a_lathe_revolves_its_profile() {
        // A vase: out from the axis, up, and back in.
        let drawn = [
            DVec2::new(3.0, 0.0),
            DVec2::new(5.0, 4.0),
            DVec2::new(2.0, 10.0),
        ];
        let l = Lathe::closed(DVec3::ZERO, DVec3::Z, &drawn).unwrap();
        assert!(
            l.distance(DVec3::new(0.0, 0.0, 5.0)) < 0.0,
            "solid on the axis"
        );
        assert!(l.distance(DVec3::new(0.0, 4.0, 4.0)) < 0.0);
        assert!(l.distance(DVec3::new(6.0, 0.0, 4.0)) > 0.0);
        assert!(l.distance(DVec3::new(0.0, 0.0, 11.0)) > 0.0);
        // Drawn the other way round, or across the axis: the same solid.
        let back: Vec<DVec2> = drawn.iter().rev().map(|q| DVec2::new(-q.x, q.y)).collect();
        let l2 = Lathe::closed(DVec3::ZERO, DVec3::Z, &back).unwrap();
        let p = DVec3::new(1.0, 3.5, 6.0);
        assert!((l.distance(p) - l2.distance(p)).abs() < 1e-12);
        let (lo, hi) = l.bounds();
        let grid = new_field(0.3, |p| l.distance(p), lo, hi);
        closed_manifold(&Surface::of(&grid).mesh.compacted());
        assert!(Lathe::closed(DVec3::ZERO, DVec3::Z, &drawn[..1]).is_none());
    }

    #[test]
    fn a_split_makes_two_closed_parts() {
        let field = ball(0.4).to_field();
        let (a, b) = split(&field, DVec3::new(1.0, 0.0, 0.0), DVec3::X).unwrap();
        assert!(a.sample(DVec3::new(3.0, 0.0, 0.0)) < 0.0);
        assert!(a.sample(DVec3::new(-3.0, 0.0, 0.0)) > 0.0);
        assert!(b.sample(DVec3::new(-3.0, 0.0, 0.0)) < 0.0);
        assert!(b.sample(DVec3::new(3.0, 0.0, 0.0)) > 0.0);
        for g in [&a, &b] {
            closed_manifold(&Surface::of(g).mesh.compacted());
        }
        // A plane past the ball misses it.
        assert!(split(&field, DVec3::new(20.0, 0.0, 0.0), DVec3::X).is_none());
    }
}
