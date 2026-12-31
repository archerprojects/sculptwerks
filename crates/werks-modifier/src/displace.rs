//! SculptWerks — Displace | v0.0.39 | Tuesday 1 December 2026
//!
//! Each point pushed by the strength times its texture value less the
//! midlevel (`texture.rs`), along its normal, an axis or a typed direction
//! (production notes §4.4).
//!
//! **Refine To** (Overwatch, Tuesday 1 December 2026): a hard model often
//! has too few points for a texture to show; with Refine To set, every edge
//! longer than it, within the limit, is split at its middle first (dynamic
//! topology's split, `werks_surface::dyntopo::refine`), so the shape is kept
//! exactly and the texture has points to move. The mesh is made triangles
//! for it. At most [`MAX_POINTS`] points; past that the refine stops and
//! says so.
//!
//! Normals are each point's area-weighted normal, points at one place as
//! one, so seams stay closed. A point on a hard edge moves along the
//! average of its faces' directions until sharp edges are carried (M10's
//! Normals build).

use werks_geom::DVec3;
use werks_mesh::modifier::{Direction, DisplaceValues, Texture};
use werks_mesh::raw::RawMesh;

use crate::common::{darr, move_points, point_normals};
use crate::texture;

/// The most points Refine To makes.
pub const MAX_POINTS: usize = 20_000_000;

/// What Displace says when its refine stopped at [`MAX_POINTS`].
pub const REFINE_STOPPED: &str = "Refine To Stopped At 20 Million Points";
/// What it says when the image will not read.
pub const NO_IMAGE: &str = "Displace: The Image Will Not Read";

/// `mesh` refined to edges no longer than `length` where `shares` lets it
/// (both ends with some share), triangles; and whether it stopped short.
pub fn refine(mesh: &RawMesh, length: f64, shares: Option<&[f64]>) -> (RawMesh, bool) {
    let tris = werks_surface::convert::triangulated(mesh);
    let mut m = werks_surface::convert::from_raw(&tris);
    // The shares as a group of the sculpt mesh, so new points get theirs
    // blended from their edge's ends.
    let within_group = shares.map(|_| m.groups().len());
    if let Some(s) = shares {
        let mut with = tris.clone();
        let g = with.insert_vertex_group(with.vertex_groups().len(), "\u{0}share".into());
        for (p, &x) in s.iter().enumerate() {
            with.set_weight(g, p, Some(x as f32));
        }
        m = werks_surface::convert::from_raw(&with);
    }
    let mut log = werks_surface::undo::StrokeLog::start(&m);
    let within = |m: &werks_surface::mesh::SculptMesh, [a, b]: [u32; 2]| match within_group {
        None => true,
        Some(g) => {
            let w = |v| m.weights_of(v)[g];
            w(a) > 0.0 && w(b) > 0.0
        }
    };
    let (_, stopped) =
        werks_surface::dyntopo::refine(&mut m, length, &within, MAX_POINTS, &mut log);
    let mut out = werks_surface::convert::to_raw(&m);
    if within_group.is_some() {
        // The share group was only for the refine.
        let last = out.vertex_groups().len() - 1;
        out.remove_vertex_group(last);
    }
    out.name = mesh.name.clone();
    (out, stopped)
}

/// Moves `mesh`'s points by `v`, each by its share; a note when the image
/// will not read.
pub fn displace(
    mesh: &mut RawMesh,
    v: &DisplaceValues,
    shares: Option<&[f64]>,
    notes: &mut Vec<String>,
) {
    let img = match v.texture {
        Texture::Image => {
            let img = texture::image(&v.image);
            if img.is_none() {
                notes.push(NO_IMAGE.into());
            }
            img
        }
        _ => None,
    };
    let normals = point_normals(mesh);
    let dir = match v.direction {
        Direction::Normal => None,
        Direction::X => Some(DVec3::X),
        Direction::Y => Some(DVec3::Y),
        Direction::Z => Some(DVec3::Z),
        Direction::Custom => Some(darr(v.custom).normalize_or_zero()),
    };
    move_points(mesh, shares, |p, at| {
        let n = normals[p];
        let t = texture::value(v, img.as_deref(), at, n);
        let along = dir.unwrap_or(n);
        at + along * (v.strength * (t - v.midlevel))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{closed, cube};

    #[test]
    fn refine_to_leaves_no_long_edge_and_stays_closed() {
        let m = start(&cube(10.0));
        let (r, stopped) = refine(&m, 1.0, None);
        assert!(!stopped);
        assert!(closed(&r));
        for f in 0..r.face_count() {
            let c = r.face(f);
            for k in 0..3 {
                let a = crate::common::dvec(r.positions()[c[k] as usize]);
                let b = crate::common::dvec(r.positions()[c[(k + 1) % 3] as usize]);
                assert!(a.distance(b) <= 1.0 + 1e-9);
            }
        }
        // Points stay on the cube's faces.
        for p in r.positions() {
            let on = p
                .iter()
                .filter(|&&c| c.abs() < 1e-5 || (c - 10.0).abs() < 1e-5)
                .count();
            assert!(on >= 1);
        }
    }

    #[test]
    fn a_limit_refines_only_its_part() {
        let mut m = start(&cube(10.0));
        let g = m.insert_vertex_group(0, "top".into());
        for p in 0..m.vertex_count() {
            if m.positions()[p][2] > 5.0 {
                m.set_weight(g, p, Some(1.0));
            }
        }
        let shares: Vec<f64> = (0..m.vertex_count())
            .map(|p| f64::from(m.vertex_groups()[0].weight(p).unwrap_or(0.0)))
            .collect();
        let (some, _) = refine(&m, 1.0, Some(&shares));
        let (all, _) = refine(&m, 1.0, None);
        assert!(some.vertex_count() < all.vertex_count());
        assert!(some.vertex_count() > m.vertex_count());
        assert!(closed(&some));
        assert_eq!(some.vertex_groups().len(), 1);
    }

    #[test]
    fn displace_moves_by_strength_times_value_less_midlevel() {
        let mut m = start(&cube(10.0));
        let before = m.clone();
        let v = DisplaceValues {
            texture: Texture::Noise,
            direction: Direction::Z,
            strength: 2.0,
            ..DisplaceValues::default()
        };
        let mut notes = Vec::new();
        displace(&mut m, &v, None, &mut notes);
        for (a, b) in m.positions().iter().zip(before.positions()) {
            assert_eq!(a[0], b[0]);
            assert!((a[2] - b[2]).abs() <= 1.0 + 1e-6);
        }
        // A missing image says so and moves nothing (midlevel).
        let mut same = before.clone();
        displace(
            &mut same,
            &DisplaceValues {
                texture: Texture::Image,
                image: "/nowhere.png".into(),
                ..DisplaceValues::default()
            },
            None,
            &mut notes,
        );
        assert_eq!(same.positions(), before.positions());
        assert!(notes.iter().any(|n| n == NO_IMAGE));
    }
}
