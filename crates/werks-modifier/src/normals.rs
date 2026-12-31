//! SculptWerks — the Normals modifiers | v0.0.43 | Monday 7 December 2026
//!
//! Production notes §4.4, Normals; these change no point, only how the
//! surface shades (sharp edges and custom normals, `werks_mesh::normals`):
//!
//! * **Smooth by Angle** marks every edge sharp where its two faces meet
//!   at more than the Angle; with Keep Sharp off, edges marked before are
//!   cleared first. Where limited, an edge is marked only with both its
//!   points taking a share.
//! * **Weighted Normal** gives each face corner the weighted average of
//!   the normals of the faces round its point (joined to the corner's face
//!   without crossing a sharp edge, with Keep Sharp): by face area, by the
//!   face's angle at the corner, or both multiplied, each weight raised to
//!   the power Weight / 50, so larger faces lead more strongly above 50
//!   and the average evens out below it.
//! * **Normal Edit**, Radial: each corner's normal points out from the
//!   centre to its point; Directional: from its point toward the target.
//!   Mixed with the normal it had by the Mix and the point's share.

use std::collections::HashMap;

use werks_geom::DVec3;
use werks_mesh::modifier::{
    NormalEditMode, NormalEditValues, SmoothByAngleValues, WeightBy, WeightedNormalValues,
};
use werks_mesh::raw::{RawMesh, edge_key};

use crate::common::{darr, dvec};

/// A face's area vector (twice its area along its normal, summed by fan).
fn area(mesh: &RawMesh, f: usize) -> DVec3 {
    let c = mesh.face(f);
    let at = |v: u32| dvec(mesh.positions()[v as usize]);
    (1..c.len() - 1)
        .map(|i| (at(c[i]) - at(c[0])).cross(at(c[i + 1]) - at(c[0])))
        .sum()
}

/// Smooth by Angle.
pub fn smooth_by_angle(mesh: &mut RawMesh, v: &SmoothByAngleValues, shares: Option<&[f64]>) {
    if !v.keep_sharp {
        let all: Vec<[u32; 2]> = mesh.sharp_edges().iter().copied().collect();
        for [a, b] in all {
            mesh.set_sharp(a, b, false);
        }
    }
    let (place, _) = mesh.coincident_groups();
    // Each edge's faces' normals, edges by their places.
    let mut sides: HashMap<[u32; 2], (Vec<DVec3>, [u32; 2])> = HashMap::new();
    for f in (0..mesh.face_count()).filter(|&f| mesh.is_live(f)) {
        let n = area(mesh, f).normalize_or_zero();
        let c = mesh.face(f);
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            let key = edge_key(place[a as usize], place[b as usize]);
            sides
                .entry(key)
                .or_insert_with(|| (Vec::new(), [a, b]))
                .0
                .push(n);
        }
    }
    let cos = v.angle.clamp(0.0, 180.0).to_radians().cos();
    let takes = |p: u32| shares.is_none_or(|s| s[p as usize] > 0.0);
    for (normals, [a, b]) in sides.into_values() {
        if normals.len() == 2 && normals[0].dot(normals[1]) < cos - 1e-12 && takes(a) && takes(b) {
            mesh.set_sharp(a, b, true);
        }
    }
}

/// The interior angle of face `f` at its corner `k`, radians.
fn corner_angle(mesh: &RawMesh, f: usize, k: usize) -> f64 {
    let c = mesh.face(f);
    let n = c.len();
    let at = |v: u32| dvec(mesh.positions()[v as usize]);
    let p = at(c[k]);
    let (u, w) = (at(c[(k + n - 1) % n]) - p, at(c[(k + 1) % n]) - p);
    u.angle_between(w)
}

/// Weighted Normal.
pub fn weighted_normal(mesh: &mut RawMesh, v: &WeightedNormalValues, shares: Option<&[f64]>) {
    let power = (v.weight / 50.0).clamp(0.02, 2.0);
    // The normals the mesh shades with now, as the base where limited.
    let before = werks_mesh::normals::corner_normals(mesh, 180.0);
    // Without Keep Sharp, the sharp edges do not split the averaging.
    let mut work = mesh.clone();
    work.clear_custom_normals();
    if !v.keep_sharp {
        let all: Vec<[u32; 2]> = work.sharp_edges().iter().copied().collect();
        for [a, b] in all {
            work.set_sharp(a, b, false);
        }
    }
    // Each face corner's weighted normal: faces round the corner's place,
    // joined to it, weighted. Built on the shared fan logic by weighting
    // each face's area vector before the sum: one pass per corner.
    let (place, places) = work.coincident_groups();
    let live: Vec<usize> = (0..work.face_count())
        .filter(|&f| work.is_live(f))
        .collect();
    let unit: Vec<DVec3> = live
        .iter()
        .map(|&f| area(&work, f).normalize_or_zero())
        .collect();
    let size: Vec<f64> = live
        .iter()
        .map(|&f| area(&work, f).length() / 2.0)
        .collect();
    let mut around: Vec<Vec<(u32, usize)>> = vec![Vec::new(); places];
    for (k, &f) in live.iter().enumerate() {
        for (i, &p) in work.face(f).iter().enumerate() {
            around[place[p as usize] as usize].push((k as u32, i));
        }
    }
    // Which faces at a place are joined to which, by the smooth-angle-free
    // shading of the work mesh: two corners at a place share a fan when
    // their shading normals (with only sharp edges splitting) agree.
    let fan = werks_mesh::normals::corner_normals(&work, 180.0);
    let mut first_corner = Vec::with_capacity(live.len());
    let mut c = 0;
    for &f in &live {
        first_corner.push(c);
        c += work.face(f).len();
    }
    let mut out_normals = vec![DVec3::ZERO; c];
    for list in &around {
        for &(k, i) in list {
            let mine = fan[first_corner[k as usize] + i];
            let mut sum = DVec3::ZERO;
            for &(h, j) in list {
                if fan[first_corner[h as usize] + j].distance(mine) > 1e-9 {
                    continue;
                }
                let base = match v.weigh_by {
                    WeightBy::FaceArea => size[h as usize],
                    WeightBy::CornerAngle => corner_angle(&work, live[h as usize], j),
                    WeightBy::AreaAndAngle => {
                        size[h as usize] * corner_angle(&work, live[h as usize], j)
                    }
                };
                sum += unit[h as usize] * base.max(0.0).powf(power);
            }
            out_normals[first_corner[k as usize] + i] = sum.normalize_or_zero();
        }
    }
    write_normals(
        mesh,
        &live,
        &first_corner,
        &out_normals,
        &before,
        shares,
        1.0,
    );
}

/// Normal Edit.
pub fn normal_edit(mesh: &mut RawMesh, v: &NormalEditValues, shares: Option<&[f64]>) {
    let before = werks_mesh::normals::corner_normals(mesh, 180.0);
    let live: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    let centre = darr(v.centre);
    let mut first_corner = Vec::with_capacity(live.len());
    let mut new = Vec::with_capacity(before.len());
    for &f in &live {
        first_corner.push(new.len());
        for &p in mesh.face(f) {
            let q = dvec(mesh.positions()[p as usize]);
            let n = match v.mode {
                NormalEditMode::Radial => q - centre,
                NormalEditMode::Directional => centre - q,
            };
            new.push(n.normalize_or_zero());
        }
    }
    write_normals(
        mesh,
        &live,
        &first_corner,
        &new,
        &before,
        shares,
        v.mix.clamp(0.0, 1.0),
    );
}

/// Sets each corner's custom normal to `new` mixed with `before` by `mix`
/// and its point's share.
fn write_normals(
    mesh: &mut RawMesh,
    live: &[usize],
    first_corner: &[usize],
    new: &[DVec3],
    before: &[DVec3],
    shares: Option<&[f64]>,
    mix: f64,
) {
    for (k, &f) in live.iter().enumerate() {
        let corners: Vec<u32> = mesh.face(f).to_vec();
        for (i, &p) in corners.iter().enumerate() {
            let c = first_corner[k] + i;
            let t = mix * shares.map_or(1.0, |s| s[p as usize]);
            let n = before[c].lerp(new[c], t).normalize_or_zero();
            let n = if n == DVec3::ZERO { before[c] } else { n };
            mesh.set_custom_normal(f, i, Some([n.x as f32, n.y as f32, n.z as f32]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{cube, sphere};

    #[test]
    fn smooth_by_angle_marks_a_cubes_twelve_edges_and_shades_it_flat() {
        let mut m = start(&cube(10.0));
        smooth_by_angle(&mut m, &SmoothByAngleValues::default(), None);
        assert_eq!(m.sharp_edges().len(), 12);
        let n = werks_mesh::normals::corner_normals(&m, 180.0);
        assert!(
            n.iter()
                .all(|v| [v.x, v.y, v.z].iter().filter(|c| c.abs() > 0.999).count() == 1)
        );
        // A sphere's gentle edges are not sharp.
        let mut s = start(&sphere(10.0, 16, 32));
        smooth_by_angle(&mut s, &SmoothByAngleValues::default(), None);
        assert!(s.sharp_edges().is_empty());
    }

    #[test]
    fn weighted_normal_keeps_a_chamfered_boxs_flat_faces_flat() {
        // A box 10 mm with one edge chamfered by a narrow face: the big
        // face's corners on the chamfer should face straight up (area).
        let mut m = RawMesh::new("chamfer");
        for p in [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 9.5],
            [9.5, 0.0, 10.0],
            [9.5, 10.0, 10.0],
            [0.0, 10.0, 9.5],
            [10.0, 0.0, 9.5],
            [10.0, 10.0, 9.5],
        ] {
            m.add_vertex(p);
        }
        // Top (a little sloped on the left so it is not square), chamfer,
        // right side, bottom, front, back, left.
        m.add_face(&[4, 5, 6, 7]);
        m.add_face(&[5, 8, 9, 6]);
        m.add_face(&[8, 1, 2, 9]);
        m.add_face(&[0, 3, 2, 1]);
        m.add_face(&[0, 1, 8, 5, 4]);
        m.add_face(&[3, 7, 6, 9, 2]);
        m.add_face(&[0, 4, 7, 3]);
        let mut w = m.clone();
        weighted_normal(&mut w, &WeightedNormalValues::default(), None);
        // The top face's corner at point 5: area-weighted, the top leads
        // over the narrow chamfer far more than an even mean would.
        let top = area(&m, 0).normalize();
        let n = w.custom_normal(0, 1).unwrap();
        let n = DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2]));
        let even = werks_mesh::normals::corner_normals(&m, 180.0)[1];
        assert!(n.dot(top) > even.dot(top), "{n:?} {even:?}");
        assert!(w.has_custom_normals());
    }

    #[test]
    fn radial_gives_a_spheres_own_normals_and_mix_0_changes_nothing() {
        let m = start(&sphere(10.0, 16, 32));
        let mut r = m.clone();
        normal_edit(&mut r, &NormalEditValues::default(), None);
        let mut k = 0;
        for f in 0..r.face_count() {
            for (i, &p) in r.face(f).iter().enumerate() {
                let n = r.custom_normal(f, i).unwrap();
                let q = dvec(r.positions()[p as usize]).normalize();
                assert!(
                    DVec3::new(f64::from(n[0]), f64::from(n[1]), f64::from(n[2])).dot(q) > 0.9999
                );
                k += 1;
            }
        }
        assert!(k > 0);
        let mut none = m.clone();
        normal_edit(
            &mut none,
            &NormalEditValues {
                mix: 0.0,
                ..NormalEditValues::default()
            },
            None,
        );
        let before = werks_mesh::normals::corner_normals(&m, 180.0);
        let after = werks_mesh::normals::corner_normals(&none, 180.0);
        for (a, b) in before.iter().zip(&after) {
            assert!(a.distance(*b) < 1e-5);
        }
    }
}
