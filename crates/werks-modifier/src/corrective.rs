//! SculptWerks — Smooth, Laplacian Smooth and Corrective Smooth | v0.0.39 | Tuesday 1 December 2026
//!
//! The smoothing modifiers on the suite's Smooth and Denoise (`smooth.rs`,
//! SD-SW-005), production notes §4.4:
//!
//! * **Smooth:** Laplacian, Taubin, HC or Two-Step Denoise, its steps (for
//!   Denoise, rounds), the move taken by the factor (Overwatch, Tuesday 1
//!   December 2026).
//! * **Laplacian Smooth:** the cotangent Laplacian in Taubin's steps, so it
//!   smooths without shrinking.
//! * **Corrective Smooth:** what the modifiers before it did, smoothed
//!   where it distorted the surface and its detail put back: the rest
//!   shape's detail (its points less their uniform Laplacian smoothing) is
//!   held in each point's frame (its normal, the direction to its first
//!   neighbour across it, and their cross), and added back in the same
//!   frame to the arriving points smoothed alike. Where nothing was
//!   deformed the arriving points come back unchanged. The rest shape is
//!   the object's own points (Original) or those that reached the modifier
//!   when Bind was pressed (Bound); it needs the same points as arrive, or
//!   the modifier passes the mesh on and says so.

use werks_geom::DVec3;
use werks_mesh::modifier::{
    CorrectiveSmoothValues, LaplacianSmoothValues, SmoothMethod, SmoothValues,
};
use werks_mesh::raw::RawMesh;

use crate::common::{dvec, fvec, move_points, point_normals};
use crate::smooth::{self, DenoiseValues, Method};

/// What Corrective Smooth says when its rest shape does not fit.
pub const REST_MISMATCH: &str = "Corrective Smooth: The Rest Shape Has Other Points; Bind Again";

/// `mesh`'s points after `edit`, as positions.
fn after(mesh: &RawMesh, edit: werks_mesh::history::Edit) -> Vec<DVec3> {
    let mut at: Vec<DVec3> = mesh.positions().iter().map(|&p| dvec(p)).collect();
    for (v, _, to) in edit.moved {
        at[v as usize] = dvec(to);
    }
    at
}

/// Moves `mesh`'s points to `to`, blended by `factor` and each share.
fn take(mesh: &mut RawMesh, to: &[DVec3], factor: f64, shares: Option<&[f64]>) {
    let blended: Option<Vec<f64>> = match shares {
        Some(s) => Some(s.iter().map(|&x| x * factor).collect()),
        None if (factor - 1.0).abs() > 1e-12 => Some(vec![factor; mesh.vertex_count()]),
        None => None,
    };
    move_points(mesh, blended.as_deref(), |p, _| to[p]);
}

/// Smooth.
pub fn smooth_modifier(mesh: &mut RawMesh, v: &SmoothValues, shares: Option<&[f64]>) {
    let steps = v.steps as usize;
    let edit = match v.method {
        SmoothMethod::Denoise => smooth::denoise(
            mesh,
            &DenoiseValues {
                feature_angle: v.feature_angle,
                rounds: steps,
                keep_boundary: v.keep_boundary,
                ..DenoiseValues::default()
            },
        ),
        m => {
            let method = match m {
                SmoothMethod::Taubin => Method::Taubin {
                    lambda: v.lambda,
                    mu: v.mu,
                    cotangent: false,
                },
                SmoothMethod::Hc => Method::Hc { beta: v.beta },
                _ => Method::Laplacian { cotangent: false },
            };
            smooth::smooth(
                mesh,
                &smooth::SmoothValues {
                    method,
                    steps,
                    keep_boundary: v.keep_boundary,
                },
            )
        }
    };
    let to = after(mesh, edit);
    take(mesh, &to, v.factor, shares);
}

/// Laplacian Smooth.
pub fn laplacian_smooth(mesh: &mut RawMesh, v: &LaplacianSmoothValues, shares: Option<&[f64]>) {
    let edit = smooth::smooth(
        mesh,
        &smooth::SmoothValues {
            method: Method::Taubin {
                lambda: v.lambda,
                mu: v.mu,
                cotangent: true,
            },
            steps: v.steps as usize,
            keep_boundary: v.keep_boundary,
        },
    );
    let to = after(mesh, edit);
    take(mesh, &to, v.factor, shares);
}

/// The points smoothed by `steps` uniform Laplacian steps.
fn smoothed(mesh: &RawMesh, steps: u32) -> Vec<DVec3> {
    let edit = smooth::smooth(
        mesh,
        &smooth::SmoothValues {
            method: Method::Laplacian { cotangent: false },
            steps: steps as usize,
            keep_boundary: true,
        },
    );
    after(mesh, edit)
}

/// Each point's first neighbour, the next corner of the first live face
/// round it.
fn first_neighbours(mesh: &RawMesh) -> Vec<u32> {
    let mut out = vec![u32::MAX; mesh.vertex_count()];
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let c = mesh.face(f);
        for k in 0..c.len() {
            let p = c[k] as usize;
            if out[p] == u32::MAX {
                out[p] = c[(k + 1) % c.len()];
            }
        }
    }
    out
}

/// The frames of `at` (the mesh's points moved there): tangent, bitangent,
/// normal; `None` where they cannot be made.
fn frames(mesh: &RawMesh, at: &[DVec3], next: &[u32]) -> Vec<Option<[DVec3; 3]>> {
    let mut shaped = mesh.clone();
    for (p, &q) in at.iter().enumerate() {
        shaped.set_position(p, fvec(q));
    }
    let normals = point_normals(&shaped);
    (0..at.len())
        .map(|p| {
            let n = normals[p];
            if n == DVec3::ZERO || next[p] == u32::MAX {
                return None;
            }
            let e = at[next[p] as usize] - at[p];
            let t = (e - n * e.dot(n)).try_normalize()?;
            Some([t, n.cross(t), n])
        })
        .collect()
}

/// Corrective Smooth, the rest shape the object's own points `original`
/// (as the stack started) or the bound ones.
pub fn corrective_smooth(
    mesh: &mut RawMesh,
    v: &CorrectiveSmoothValues,
    original: &[[f32; 3]],
    shares: Option<&[f64]>,
    notes: &mut Vec<String>,
) {
    let rest_points: &[[f32; 3]] = match v.rest {
        werks_mesh::modifier::Rest::Original => original,
        werks_mesh::modifier::Rest::Bound => &v.bound,
    };
    if rest_points.len() != mesh.vertex_count() {
        notes.push(REST_MISMATCH.into());
        return;
    }
    let next = first_neighbours(mesh);
    let mut rest = mesh.clone();
    for (p, &q) in rest_points.iter().enumerate() {
        rest.set_position(p, q);
    }
    let rest_at: Vec<DVec3> = rest_points.iter().map(|&p| dvec(p)).collect();
    let rest_smooth = smoothed(&rest, v.steps);
    let rest_frames = frames(&rest, &rest_smooth, &next);
    let detail: Vec<DVec3> = (0..rest_at.len())
        .map(|p| {
            let d = rest_at[p] - rest_smooth[p];
            match rest_frames[p] {
                Some([t, b, n]) => DVec3::new(d.dot(t), d.dot(b), d.dot(n)),
                None => d,
            }
        })
        .collect();
    let now_smooth = smoothed(mesh, v.steps);
    let now_frames = frames(mesh, &now_smooth, &next);
    let to: Vec<DVec3> = (0..detail.len())
        .map(|p| {
            let l = detail[p];
            match (rest_frames[p], now_frames[p]) {
                (Some(_), Some([t, b, n])) => now_smooth[p] + t * l.x + b * l.y + n * l.z,
                _ => now_smooth[p] + l,
            }
        })
        .collect();
    take(mesh, &to, v.factor.clamp(0.0, 1.0), shares);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::sphere;
    use werks_mesh::modifier::Rest;

    #[test]
    fn corrective_smooth_on_an_undeformed_mesh_changes_nothing() {
        let m = start(&sphere(10.0, 12, 16));
        let mut out = m.clone();
        let mut notes = Vec::new();
        let v = CorrectiveSmoothValues {
            factor: 1.0,
            ..CorrectiveSmoothValues::default()
        };
        corrective_smooth(&mut out, &v, m.positions(), None, &mut notes);
        for (a, b) in out.positions().iter().zip(m.positions()) {
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-4, "{a:?} {b:?}");
            }
        }
        assert!(notes.is_empty());
        // A bound shape of other points is refused.
        let bad = CorrectiveSmoothValues {
            rest: Rest::Bound,
            ..v
        };
        corrective_smooth(&mut out, &bad, m.positions(), None, &mut notes);
        assert_eq!(notes, vec![REST_MISMATCH.to_string()]);
    }

    #[test]
    fn corrective_smooth_takes_out_a_dent_and_keeps_the_rest() {
        let m = start(&sphere(10.0, 16, 24));
        let mut dented = m.clone();
        // One point pushed in 2 mm: a distortion.
        let p = 100;
        let q = dvec(m.positions()[p]);
        dented.set_position(p, fvec(q * 0.8));
        let mut out = dented.clone();
        corrective_smooth(
            &mut out,
            &CorrectiveSmoothValues {
                factor: 1.0,
                steps: 5,
                ..CorrectiveSmoothValues::default()
            },
            m.positions(),
            None,
            &mut Vec::new(),
        );
        let err = |x: &RawMesh| dvec(x.positions()[p]).distance(q);
        assert!(
            err(&out) < err(&dented) / 2.0,
            "{} {}",
            err(&out),
            err(&dented)
        );
    }

    #[test]
    fn smooth_factor_0_changes_nothing_and_laplacian_smooth_keeps_the_size() {
        let m = start(&sphere(10.0, 16, 24));
        let mut same = m.clone();
        smooth_modifier(
            &mut same,
            &SmoothValues {
                factor: 0.0,
                ..SmoothValues::default()
            },
            None,
        );
        assert_eq!(same.positions(), m.positions());
        let radius = |x: &RawMesh| {
            x.positions().iter().map(|&p| dvec(p).length()).sum::<f64>() / x.vertex_count() as f64
        };
        let mut lap = m.clone();
        smooth_modifier(
            &mut lap,
            &SmoothValues {
                steps: 10,
                ..SmoothValues::default()
            },
            None,
        );
        let mut cot = m.clone();
        laplacian_smooth(&mut cot, &LaplacianSmoothValues::default(), None);
        assert!(10.0 - radius(&cot) < (10.0 - radius(&lap)) / 3.0);
        let mut den = m.clone();
        smooth_modifier(
            &mut den,
            &SmoothValues {
                method: SmoothMethod::Denoise,
                ..SmoothValues::default()
            },
            None,
        );
        assert!((radius(&den) - 10.0).abs() < 0.5);
    }
}
