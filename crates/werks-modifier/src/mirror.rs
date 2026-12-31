//! SculptWerks — Mirror | v0.0.39 | Tuesday 1 December 2026
//!
//! The mesh copied across the plane through the object's origin square to
//! each axis chosen, X, then Y, then Z, each doubling what came before
//! (production notes §4.4). The copy's faces are turned round, so it faces
//! out as the original does.
//!
//! **Bisect** first cuts away the half on the far side of the plane (the
//! side below the origin; with Flip, the side above), each face crossing
//! it clipped along the plane, the new points on the plane exactly, shared
//! between the faces either side. **Merge** joins points of the two halves
//! within the merge distance of the plane and of each other, so a mesh cut
//! on the plane closes into one piece; first, points within the merge
//! distance of the plane are put on it, so a point just off the plane and
//! its own mirror image (twice as far apart) join too.

use werks_geom::DVec3;
use werks_mesh::modifier::MirrorValues;
use werks_mesh::raw::{NOT_IN, RawMesh, edge_key};

use crate::common::{append, darr, dvec, empty_like, fvec, merge_close, start};

/// `mesh` mirrored by `v` about `origin`, mm.
pub fn mirror(mesh: &RawMesh, v: &MirrorValues, origin: [f64; 3]) -> RawMesh {
    let o = darr(origin);
    let mut out = mesh.clone();
    for k in 0..3 {
        if !v.axes[k] {
            continue;
        }
        if v.bisect[k] {
            let sign = if v.flip[k] { -1.0 } else { 1.0 };
            out = bisect(&out, k, o[k], sign);
        }
        let mut half = start(&out);
        if v.merge {
            let d = v.merge_distance.max(0.0);
            crate::common::move_points(&mut half, None, |_, p| {
                let mut q = p;
                if (p[k] - o[k]).abs() <= d {
                    q[k] = o[k];
                }
                q
            });
        }
        let mut both = empty_like(&half);
        append(&mut both, &half, |p| p, false);
        append(
            &mut both,
            &half,
            |p| {
                let mut q = p;
                q[k] = 2.0 * o[k] - p[k];
                q
            },
            true,
        );
        out = if v.merge {
            let d = v.merge_distance.max(0.0);
            merge_close(&both, d, |_, p| (p[k] - o[k]).abs() <= d)
        } else {
            both
        };
    }
    out
}

/// `mesh` with the part where `sign · (p[k] − at)` is below 0 cut away,
/// faces across the plane clipped to it.
pub(crate) fn bisect(mesh: &RawMesh, k: usize, at: f64, sign: f64) -> RawMesh {
    let mut out = start(mesh);
    let side: Vec<f64> = out
        .positions()
        .iter()
        .map(|&p| sign * (f64::from(p[k]) - at))
        .collect();
    let mut cut: std::collections::HashMap<[u32; 2], u32> = std::collections::HashMap::new();
    let faces = out.face_count();
    let mut corners = Vec::new();
    for f in 0..faces {
        let c = out.face(f).to_vec();
        let below = c.iter().any(|&p| side[p as usize] < 0.0);
        if !below {
            continue;
        }
        out.set_removed(f, true);
        if c.iter().all(|&p| side[p as usize] <= 0.0) {
            continue;
        }
        corners.clear();
        for i in 0..c.len() {
            let (a, b) = (c[i], c[(i + 1) % c.len()]);
            let (da, db) = (side[a as usize], side[b as usize]);
            if da >= 0.0 {
                corners.push(a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                let key = edge_key(a, b);
                let p = *cut.entry(key).or_insert_with(|| {
                    let t = da / (da - db);
                    let (pa, pb) = (
                        dvec(out.positions()[a as usize]),
                        dvec(out.positions()[b as usize]),
                    );
                    let mut q: DVec3 = pa + (pb - pa) * t;
                    q[k] = at;
                    let new = out.add_vertex(fvec(q));
                    // Weights and mask between the edge's ends.
                    for g in 0..out.vertex_groups().len() {
                        let wa = out.vertex_groups()[g].weights[a as usize];
                        let wb = out.vertex_groups()[g].weights[b as usize];
                        let w = match (wa == NOT_IN, wb == NOT_IN) {
                            (true, true) => None,
                            (true, false) => Some(wb * t as f32),
                            (false, true) => Some(wa * (1.0 - t) as f32),
                            (false, false) => Some(wa + (wb - wa) * t as f32),
                        };
                        out.set_weight(g, new as usize, w);
                    }
                    let m = out.mask(a as usize)
                        + (out.mask(b as usize) - out.mask(a as usize)) * t as f32;
                    if m != 0.0 {
                        out.set_mask(new as usize, m);
                    }
                    new
                });
                corners.push(p);
            }
        }
        if corners.len() >= 3 {
            let keep = corners.clone();
            out.add_face(&keep);
        }
    }
    start(&out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::{closed, cube, sphere, volume};

    #[test]
    fn mirror_doubles_and_faces_out() {
        let m = start(&cube(10.0));
        let v = MirrorValues {
            merge: false,
            ..MirrorValues::default()
        };
        let out = mirror(&m, &v, [-5.0, 0.0, 0.0]);
        assert_eq!(out.vertex_count(), 16);
        assert_eq!(out.face_count(), 12);
        // Each half holds the cube's volume, both facing out.
        assert!((volume(&out) - 2000.0).abs() < 1e-3, "{}", volume(&out));
    }

    #[test]
    fn three_axes_make_eight_copies() {
        let m = start(&cube(10.0));
        let v = MirrorValues {
            axes: [true; 3],
            merge: false,
            ..MirrorValues::default()
        };
        let out = mirror(&m, &v, [-1.0, -1.0, -1.0]);
        assert_eq!(out.face_count(), 48);
        assert!((volume(&out) - 8000.0).abs() < 1e-2);
    }

    #[test]
    fn bisect_and_merge_close_a_cut_sphere() {
        let m = sphere(10.0, 16, 24);
        let v = MirrorValues {
            bisect: [true, false, false],
            ..MirrorValues::default()
        };
        // Through its centre: the far half cut away, the near half
        // mirrored, joined on the plane into one closed sphere again.
        let out = mirror(&start(&m), &v, [0.0, 0.0, 0.0]);
        assert!(closed(&out));
        assert!((volume(&out) - volume(&m)).abs() < 1e-2 * volume(&m));
        // Off centre: still closed, the volume of twice the kept part.
        let off = mirror(&start(&m), &v, [3.0, 0.0, 0.0]);
        assert!(closed(&off));
        assert!(volume(&off) < volume(&m));
    }

    #[test]
    fn a_point_just_off_the_plane_still_closes() {
        let m = start(&sphere(10.0, 16, 24));
        // The plane 0.0006 mm below one of the sphere's points: that point
        // and its mirror image lie 0.0012 apart, over the merge distance.
        let x = f64::from(m.positions()[30][0]) - 0.0006;
        let v = MirrorValues {
            bisect: [true, false, false],
            ..MirrorValues::default()
        };
        let out = mirror(&m, &v, [x, 0.0, 0.0]);
        assert!(closed(&out));
    }
}
