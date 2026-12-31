//! SculptWerks — Lattice | v0.0.42 | Thursday 3 December 2026
//!
//! Lattice (production notes §4.4): a cage of points held in the
//! modifier, fitted to a box where its points rest; moving them moves the
//! object, by free-form deformation (Sederberg and Parry, SIGGRAPH 1986):
//! each point of the object moves by the blend of the cage points' moves
//! round it, at its place within the box. **Linear** blends the eight
//! points of its cell (trilinear); **Smooth** the four by four by four
//! round it by the uniform cubic B-spline, smoother and not passing through the
//! points. Beyond the box a point takes the move at the box's side nearest
//! it. A cage at rest changes nothing. [`resample`] gives a cage of another
//! resolution that moves the object as this one did (in the Linear blend).

use werks_geom::DVec3;
use werks_mesh::modifier::{LatticeBlend, LatticeValues};
use werks_mesh::raw::RawMesh;

use crate::common::{darr, move_points};

/// The uniform cubic B-spline's four weights at `f`.
fn bspline(f: f64) -> [f64; 4] {
    let g = 1.0 - f;
    [
        g * g * g / 6.0,
        (3.0 * f * f * f - 6.0 * f * f + 4.0) / 6.0,
        (-3.0 * f * f * f + 3.0 * f * f + 3.0 * f + 1.0) / 6.0,
        f * f * f / 6.0,
    ]
}

/// The cage's move at `p`.
fn moved(v: &LatticeValues, moves: &[DVec3], p: DVec3) -> DVec3 {
    let n = v.resolution.map(|r| r.clamp(2, 16) as usize);
    let at = |i: usize, j: usize, k: usize| moves[i + n[0] * (j + n[1] * k)];
    // Grid coordinates, clamped to the cage.
    let x: [f64; 3] = std::array::from_fn(|a| {
        let span = v.hi[a] - v.lo[a];
        let t = if span.abs() < 1e-12 {
            0.0
        } else {
            (p[a] - v.lo[a]) / span
        };
        (t.clamp(0.0, 1.0)) * (n[a] - 1) as f64
    });
    match v.blend {
        LatticeBlend::Linear => {
            let i: [usize; 3] = std::array::from_fn(|a| (x[a].floor() as usize).min(n[a] - 2));
            let f: [f64; 3] = std::array::from_fn(|a| x[a] - i[a] as f64);
            let mut sum = DVec3::ZERO;
            for dk in 0..2 {
                for dj in 0..2 {
                    for di in 0..2 {
                        let w = (if di == 1 { f[0] } else { 1.0 - f[0] })
                            * (if dj == 1 { f[1] } else { 1.0 - f[1] })
                            * (if dk == 1 { f[2] } else { 1.0 - f[2] });
                        if w != 0.0 {
                            sum += at(i[0] + di, i[1] + dj, i[2] + dk) * w;
                        }
                    }
                }
            }
            sum
        }
        LatticeBlend::Smooth => {
            let i: [isize; 3] = std::array::from_fn(|a| x[a].floor() as isize);
            let w: [[f64; 4]; 3] = std::array::from_fn(|a| bspline(x[a] - i[a] as f64));
            let clamp = |c: isize, a: usize| c.clamp(0, n[a] as isize - 1) as usize;
            let mut sum = DVec3::ZERO;
            for (dk, wk) in w[2].iter().enumerate() {
                for (dj, wj) in w[1].iter().enumerate() {
                    for (di, wi) in w[0].iter().enumerate() {
                        let c = at(
                            clamp(i[0] + di as isize - 1, 0),
                            clamp(i[1] + dj as isize - 1, 1),
                            clamp(i[2] + dk as isize - 1, 2),
                        );
                        sum += c * (wi * wj * wk);
                    }
                }
            }
            sum
        }
    }
}

/// Each cage point's move from rest.
fn moves(v: &LatticeValues) -> Option<Vec<DVec3>> {
    let rest = v.rest();
    (rest.len() == v.points.len()).then(|| {
        rest.iter()
            .zip(&v.points)
            .map(|(&r, &p)| darr(p) - darr(r))
            .collect()
    })
}

/// Moves `mesh`'s points by the cage `v`, each by its share.
pub fn lattice(mesh: &mut RawMesh, v: &LatticeValues, shares: Option<&[f64]>) {
    let Some(m) = moves(v) else {
        return;
    };
    if m.iter().all(|d| *d == DVec3::ZERO) {
        return;
    }
    move_points(mesh, shares, |_, p| p + moved(v, &m, p));
}

/// `v` at `resolution`: its box kept, each new point moved as the cage
/// moved that place (Linear), so the object moves as before where the
/// finer cage can follow.
pub fn resample(v: &LatticeValues, resolution: [u32; 3]) -> LatticeValues {
    let mut out = LatticeValues {
        resolution: resolution.map(|r| r.clamp(2, 16)),
        ..v.clone()
    };
    let rest = out.rest();
    let linear = LatticeValues {
        blend: LatticeBlend::Linear,
        ..v.clone()
    };
    out.points = match moves(v) {
        Some(m) => rest
            .iter()
            .map(|&r| (darr(r) + moved(&linear, &m, darr(r))).to_array())
            .collect(),
        None => rest,
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{cube, sphere};

    fn fitted(m: &RawMesh, res: [u32; 3], blend: LatticeBlend) -> LatticeValues {
        let mut v = werks_mesh::modifier::Values::Lattice(LatticeValues {
            resolution: res,
            blend,
            ..LatticeValues::default()
        });
        let (lo, hi) = crate::common::bounds(m);
        v.fit_to(lo.to_array(), hi.to_array());
        match v {
            werks_mesh::modifier::Values::Lattice(l) => l,
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_cage_at_rest_changes_nothing_and_a_moved_corner_moves_the_corner() {
        let m = start(&sphere(10.0, 12, 24));
        for blend in [LatticeBlend::Linear, LatticeBlend::Smooth] {
            let v = fitted(&m, [4, 4, 4], blend);
            let mut out = m.clone();
            lattice(&mut out, &v, None);
            assert_eq!(out.positions(), m.positions());
        }
        let c = start(&cube(10.0));
        let mut v = fitted(&c, [2, 2, 2], LatticeBlend::Linear);
        // The cage's last corner (10, 10, 10) moved 3 mm up.
        v.points[7][2] += 3.0;
        let mut out = c.clone();
        lattice(&mut out, &v, None);
        let k = c
            .positions()
            .iter()
            .position(|p| *p == [10.0, 10.0, 10.0])
            .unwrap();
        assert!((out.positions()[k][2] - 13.0).abs() < 1e-5);
        // The opposite corner stays.
        let o = c
            .positions()
            .iter()
            .position(|p| *p == [0.0, 0.0, 0.0])
            .unwrap();
        assert_eq!(out.positions()[o], [0.0, 0.0, 0.0]);
        // Resampled finer, it moves the object the same (Linear).
        let fine = resample(&v, [5, 5, 5]);
        let mut again = c.clone();
        lattice(&mut again, &fine, None);
        for (a, b) in again.positions().iter().zip(out.positions()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4);
            }
        }
    }
}
