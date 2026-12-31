//! SculptWerks — exact points for the arrangement | v0.0.38 | Monday 30 November 2026
//!
//! Exact arithmetic for the Boolean (production notes §4.5): points as
//! exact fractions (`num-rational`'s big fractions). Every `f32` and `f64` converts exactly, so a
//! crossing point worked out here lies exactly on both triangles that make
//! it, and two ways to the same point give the same fraction (fractions are
//! kept in lowest terms), so points can be matched by equality.

use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};
use std::cmp::Ordering;

/// An exact number.
pub type Q = BigRational;

/// An exact point in space.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct P3(pub [Q; 3]);

/// An exact vector, as three numbers.
pub type V3 = [Q; 3];

impl P3 {
    /// The point at `p`, exactly.
    pub fn from_f32(p: [f32; 3]) -> Self {
        P3(p.map(|c| Q::from_float(f64::from(c)).unwrap_or_else(Q::zero)))
    }

    /// The point nearest in `f32`.
    pub fn to_f32(&self) -> [f32; 3] {
        self.to_f64().map(|c| c as f32)
    }

    /// The point nearest in `f64`.
    pub fn to_f64(&self) -> [f64; 3] {
        [0, 1, 2].map(|i| to_f64(&self.0[i]))
    }

    /// `self − o`.
    pub fn sub(&self, o: &P3) -> V3 {
        [0, 1, 2].map(|i| &self.0[i] - &o.0[i])
    }

    /// `self + v · s`.
    pub fn along(&self, v: &V3, s: &Q) -> P3 {
        P3([0, 1, 2].map(|i| &self.0[i] + &v[i] * s))
    }
}

/// A number's nearest `f64`.
pub fn to_f64(q: &Q) -> f64 {
    q.to_f64().unwrap_or_else(|| {
        let (n, d) = (q.numer().to_f64(), q.denom().to_f64());
        match (n, d) {
            (Some(n), Some(d)) if d != 0.0 => n / d,
            _ => 0.0,
        }
    })
}

/// `a × b`.
pub fn cross(a: &V3, b: &V3) -> V3 {
    [
        &a[1] * &b[2] - &a[2] * &b[1],
        &a[2] * &b[0] - &a[0] * &b[2],
        &a[0] * &b[1] - &a[1] * &b[0],
    ]
}

/// `a · b`.
pub fn dot(a: &V3, b: &V3) -> Q {
    &a[0] * &b[0] + &a[1] * &b[1] + &a[2] * &b[2]
}

/// The triangle's normal times twice its area: `(b − a) × (c − a)`.
pub fn normal(t: &[P3; 3]) -> V3 {
    cross(&t[1].sub(&t[0]), &t[2].sub(&t[0]))
}

/// Which side of the plane through `o` with normal `n` the point `p` is,
/// as a number of that sign (`n · (p − o)`).
pub fn side(n: &V3, o: &P3, p: &P3) -> Q {
    dot(n, &p.sub(o))
}

/// Where the edge from `a` (side `da`) to `b` (side `db`) meets the plane;
/// the sides must differ in sign.
pub fn meet(a: &P3, b: &P3, da: &Q, db: &Q) -> P3 {
    let s = da / (da - db);
    a.along(&b.sub(a), &s)
}

/// The axis along which `v` is longest, by its exact size.
pub fn longest_axis(v: &V3) -> usize {
    let size = |i: usize| v[i].abs();
    let mut k = 0;
    for i in 1..3 {
        if size(i) > size(k) {
            k = i;
        }
    }
    k
}

/// A point in a plane, two of its coordinates.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct P2(pub Q, pub Q);

/// The plane's view of space: the two axes kept when the one along which
/// its normal is longest is dropped, in the order that keeps a triangle's
/// turn the same as seen from the normal's side when that coordinate of the
/// normal is positive.
#[derive(Debug, Clone, Copy)]
pub struct Flat {
    u: usize,
    v: usize,
}

impl Flat {
    /// The view for a plane with normal `n`; also whether it turns the
    /// plane's triangles the other way.
    pub fn new(n: &V3) -> (Self, bool) {
        let k = longest_axis(n);
        (
            Flat {
                u: (k + 1) % 3,
                v: (k + 2) % 3,
            },
            n[k].is_negative(),
        )
    }

    /// The point's two kept coordinates.
    pub fn of(&self, p: &P3) -> P2 {
        P2(p.0[self.u].clone(), p.0[self.v].clone())
    }
}

/// The sign of a 2 × 2 determinant of differences, worked out in `f64`
/// when that is certain: `x` is the determinant as `f64` arithmetic gave
/// it, `m` the largest coordinate it came from. Each coordinate's `f64` is
/// within 2⁻⁵² of it relatively, the differences, products and their
/// difference each round once more; the error stays under
/// `128 · 2⁻⁵³ · m²`, so a value past that keeps its sign (production
/// notes §4.5, the filtered predicates). `None`: too near zero to tell.
fn certain_sign(x: f64, m: f64) -> Option<Ordering> {
    let bound = 128.0 * f64::EPSILON * 0.5 * m * m;
    if !x.is_finite() || !bound.is_finite() {
        return None;
    }
    if x > bound {
        Some(Ordering::Greater)
    } else if x < -bound {
        Some(Ordering::Less)
    } else {
        None
    }
}

/// A point's two coordinates as `f64`, and the larger of their sizes.
fn approx(p: &P2) -> ([f64; 2], f64) {
    let x = [to_f64(&p.0), to_f64(&p.1)];
    (x, x[0].abs().max(x[1].abs()))
}

/// The turn from `a` to `b` to `c`: `Greater` to the left, `Less` to the
/// right, `Equal` on one line. Decided in `f64` when that is certain, else
/// exactly.
pub fn turn(a: &P2, b: &P2, c: &P2) -> Ordering {
    let ((pa, ma), (pb, mb), (pc, mc)) = (approx(a), approx(b), approx(c));
    let x = (pb[0] - pa[0]) * (pc[1] - pa[1]) - (pb[1] - pa[1]) * (pc[0] - pa[0]);
    if let Some(sign) = certain_sign(x, ma.max(mb).max(mc)) {
        return sign;
    }
    turn_exact(a, b, c)
}

/// [`turn`], always in exact fractions.
pub fn turn_exact(a: &P2, b: &P2, c: &P2) -> Ordering {
    let x = (&b.0 - &a.0) * (&c.1 - &a.1) - (&b.1 - &a.1) * (&c.0 - &a.0);
    x.cmp(&Q::zero())
}

/// Where the segments `a`–`b` and `c`–`d` cross at a point inside both
/// (not at an end): the fraction along `a`–`b`.
pub fn crossing(a: &P2, b: &P2, c: &P2, d: &P2) -> Option<Q> {
    // In `f64` first: where the signs that place the crossing are certain
    // and put it outside either segment, there is none.
    let ((pa, ma), (pb, mb), (pc, mc), (pd, md)) = (approx(a), approx(b), approx(c), approx(d));
    let m = ma.max(mb).max(mc).max(md);
    let ab = [pb[0] - pa[0], pb[1] - pa[1]];
    let cd = [pd[0] - pc[0], pd[1] - pc[1]];
    let ac = [pc[0] - pa[0], pc[1] - pa[1]];
    let denom = ab[0] * cd[1] - ab[1] * cd[0];
    let s_num = ac[0] * cd[1] - ac[1] * cd[0];
    let t_num = ac[0] * ab[1] - ac[1] * ab[0];
    if let Some(sd) = certain_sign(denom, m) {
        // Inside a segment: the numerator has the denominator's sign and
        // is smaller than it; the difference of two determinants has at
        // most twice the error.
        let outside = |n: f64| {
            certain_sign(n, m).is_some_and(|sn| sn != sd)
                || certain_sign((denom - n) * 0.5, m).is_some_and(|sr| sr != sd)
        };
        if outside(s_num) || outside(t_num) {
            return None;
        }
    }
    crossing_exact(a, b, c, d)
}

/// [`crossing`], always in exact fractions.
pub fn crossing_exact(a: &P2, b: &P2, c: &P2, d: &P2) -> Option<Q> {
    let (ab, cd) = ((&b.0 - &a.0, &b.1 - &a.1), (&d.0 - &c.0, &d.1 - &c.1));
    let denom = &ab.0 * &cd.1 - &ab.1 * &cd.0;
    if denom.is_zero() {
        return None;
    }
    let ac = (&c.0 - &a.0, &c.1 - &a.1);
    let s = (&ac.0 * &cd.1 - &ac.1 * &cd.0) / &denom;
    let t = (&ac.0 * &ab.1 - &ac.1 * &ab.0) / &denom;
    let inside = |x: &Q| x.is_positive() && *x < Q::from_integer(1.into());
    (inside(&s) && inside(&t)).then_some(s)
}

/// Whether `p` lies on the segment `a`–`b`, strictly between its ends.
pub fn within(a: &P2, b: &P2, p: &P2) -> bool {
    if turn(a, b, p) != Ordering::Equal || p == a || p == b {
        return false;
    }
    let between = |x: &Q, y: &Q, z: &Q| (x <= z && z <= y) || (y <= z && z <= x);
    between(&a.0, &b.0, &p.0) && between(&a.1, &b.1, &p.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An exact number from a fraction.
    fn q(n: i64, d: i64) -> Q {
        Q::new(n.into(), d.into())
    }

    #[test]
    fn the_filters_agree_with_the_exact_tests() {
        // A small generator, the same every run.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = |span: i64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % (2 * span as u64 + 1)) as i64 - span
        };
        let mut decided_in_f64 = 0;
        for i in 0..4000 {
            let mut p = |s: i64| P2(q(next(s), 7 + i % 5), q(next(s), 3 + i % 11));
            let (a, b, c, d) = (p(40), p(40), p(40), p(40));
            // On one line, exactly: c between a and b.
            let on = P2(
                &a.0 + (&b.0 - &a.0) * q(1, 3),
                &a.1 + (&b.1 - &a.1) * q(1, 3),
            );
            // A hair off the line.
            let near = P2(on.0.clone(), &on.1 + q(1, 100_000_000_000_000_000));
            for (x, y, z) in [
                (&a, &b, &c),
                (&a, &b, &on),
                (&a, &b, &near),
                (&b, &a, &near),
            ] {
                assert_eq!(turn(x, y, z), turn_exact(x, y, z), "turn {i}");
            }
            let mid = P2(&on.0 + q(1, 1_000_000), on.1.clone());
            for (w, x, y, z) in [
                (&a, &b, &c, &d),
                (&a, &b, &on, &d),
                (&a, &b, &a, &near),
                (&c, &d, &a, &mid),
            ] {
                assert_eq!(
                    crossing(w, x, y, z),
                    crossing_exact(w, x, y, z),
                    "crossing {i}"
                );
            }
            let x = (to_f64(&b.0) - to_f64(&a.0)) * (to_f64(&c.1) - to_f64(&a.1))
                - (to_f64(&b.1) - to_f64(&a.1)) * (to_f64(&c.0) - to_f64(&a.0));
            if certain_sign(x, 40.0).is_some() {
                decided_in_f64 += 1;
            }
        }
        // Points in general position are nearly always decided in `f64`.
        assert!(decided_in_f64 > 3900, "{decided_in_f64}");
        // Exactly on the line is never decided in `f64`.
        assert_eq!(certain_sign(0.0, 1.0), None);
    }

    #[test]
    fn floats_convert_exactly_and_points_match_by_value() {
        let p = P3::from_f32([0.1, -2.5, 1e-7]);
        assert_eq!(p.to_f32(), [0.1, -2.5, 1e-7]);
        // The same crossing reached from either end is the same fraction.
        let (a, b) = (
            P3::from_f32([0.0, 0.0, -1.0]),
            P3::from_f32([0.3, 0.7, 2.0]),
        );
        let n: V3 = [Q::zero(), Q::zero(), Q::from_integer(1.into())];
        let o = P3::from_f32([0.0, 0.0, 0.0]);
        let (da, db) = (side(&n, &o, &a), side(&n, &o, &b));
        let m1 = meet(&a, &b, &da, &db);
        let m2 = meet(&b, &a, &db, &da);
        assert_eq!(m1, m2);
        assert!(side(&n, &o, &m1).is_zero());
    }

    #[test]
    fn turns_and_crossings_are_exact() {
        let q = |x: f64, y: f64| P2(Q::from_float(x).unwrap(), Q::from_float(y).unwrap());
        let (a, b) = (q(0.0, 0.0), q(1.0, 1.0));
        assert_eq!(turn(&a, &b, &q(0.1, 0.1)), Ordering::Equal);
        assert_eq!(turn(&a, &b, &q(0.0, 1.0)), Ordering::Greater);
        let s = crossing(&a, &b, &q(0.0, 1.0), &q(1.0, 0.0)).unwrap();
        assert_eq!(s, Q::new(1.into(), 2.into()));
        assert!(
            crossing(&a, &b, &q(1.0, 1.0), &q(2.0, 0.0)).is_none(),
            "meets at an end"
        );
        assert!(within(&a, &b, &q(0.25, 0.25)));
        assert!(!within(&a, &b, &q(1.0, 1.0)));
    }
}
