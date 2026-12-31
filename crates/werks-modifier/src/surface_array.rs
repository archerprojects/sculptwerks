//! SculptWerks — Surface Array | v0.0.41 | Thursday 3 December 2026
//!
//! Copies of a source object, named in the modifier and taken as its own
//! mesh, placed on this object's surface (production notes §4.4: studs,
//! rivets, scales, fasteners, settings):
//!
//! * **Scatter:** spread evenly, no two closer than the Spacing: points
//!   drawn at random over the surface by area (dart throwing, Cook 1986),
//!   each kept only if no copy already lies within the Spacing, from a
//!   seeded draw so a spread repeats; where the modifier is limited, a
//!   triangle is drawn by its area times its corners' mean share.
//! * **At Group Points:** one copy at each point of a vertex group with a
//!   weight, for parts placed by hand.
//!
//! Each copy is placed by the source's origin, its Z turned to the
//! surface's normal (Align), moved along the normal by the Offset, turned
//! about it by the Turn and up to the Random Turn either way, and scaled at
//! random between the two Scales. The copies join the result as separate
//! shells and join no vertex group of the surface; the surface is
//! unchanged, and copies overlapping it are not joined to it.
//! At most [`MAX_COPIES`] copies; past that it stops and says so.

use werks_geom::{DQuat, DVec3};
use werks_mesh::modifier::{Placement, SurfaceArrayValues};
use werks_mesh::raw::RawMesh;

use crate::common::{dvec, fvec, point_normals};
use crate::stack::Context;

/// The most copies made.
pub const MAX_COPIES: usize = 100_000;
/// What Surface Array says with no source.
pub const NO_SOURCE: &str = "Surface Array: Choose A Source";
/// What it says when it stopped at [`MAX_COPIES`].
pub const TOO_MANY: &str = "Surface Array: Stopped At 100,000 Copies; Raise The Spacing";
/// What it says when the group has no point.
pub const NO_POINTS: &str = "Surface Array: The Group Has No Points";

/// A small seeded generator (SplitMix64), 0 to 1.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The places on the surface: points and their normals.
fn scatter(
    mesh: &RawMesh,
    spacing: f64,
    seed: u32,
    shares: Option<&[f64]>,
    notes: &mut Vec<String>,
) -> Vec<(DVec3, DVec3)> {
    let tris = mesh.triangles();
    let at = |v: u32| dvec(mesh.positions()[v as usize]);
    // Each triangle's weight: its area, times its corners' mean share.
    let mut total = 0.0;
    let mut cumulative = Vec::with_capacity(tris.len() / 3);
    for t in tris.as_chunks::<3>().0 {
        let area = (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0])).length() / 2.0;
        let share = shares.map_or(1.0, |s| t.iter().map(|&v| s[v as usize]).sum::<f64>() / 3.0);
        total += area * share.max(0.0);
        cumulative.push(total);
    }
    let spacing = spacing.max(1e-3);
    if total <= 0.0 {
        return Vec::new();
    }
    // About as many as fit, and thirty draws for each.
    let fit = (total / (spacing * spacing * 0.866)).ceil() as usize;
    let draws = (fit.saturating_mul(30)).clamp(30, 20_000_000);
    let mut draw = Draw(u64::from(seed).wrapping_mul(0xA24B_AED4_963E_E407) ^ 0x5851_F42D);
    let cell = |p: DVec3| {
        [
            (p.x / spacing).floor() as i64,
            (p.y / spacing).floor() as i64,
            (p.z / spacing).floor() as i64,
        ]
    };
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
    let mut out: Vec<(DVec3, DVec3)> = Vec::new();
    for _ in 0..draws {
        let pick = draw.next() * total;
        let t = cumulative
            .partition_point(|&c| c < pick)
            .min(cumulative.len() - 1);
        let (a, b, c) = (at(tris[3 * t]), at(tris[3 * t + 1]), at(tris[3 * t + 2]));
        let (mut u, mut w) = (draw.next(), draw.next());
        if u + w > 1.0 {
            u = 1.0 - u;
            w = 1.0 - w;
        }
        let p = a + (b - a) * u + (c - a) * w;
        let k = cell(p);
        let near = (-1..=1).any(|dx| {
            (-1..=1).any(|dy| {
                (-1..=1).any(|dz| {
                    grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz])
                        .is_some_and(|l| l.iter().any(|&i| out[i].0.distance(p) < spacing))
                })
            })
        });
        if near {
            continue;
        }
        if out.len() >= MAX_COPIES {
            notes.push(TOO_MANY.into());
            break;
        }
        let n = (b - a).cross(c - a).normalize_or_zero();
        grid.entry(k).or_default().push(out.len());
        out.push((p, n));
    }
    out
}

/// `mesh` with copies of the source placed on it by `v`.
pub fn surface_array(
    mesh: &RawMesh,
    v: &SurfaceArrayValues,
    ctx: &Context,
    shares: Option<&[f64]>,
    notes: &mut Vec<String>,
) -> RawMesh {
    let Some(source) = ctx.objects.get(&v.source) else {
        notes.push(NO_SOURCE.into());
        return mesh.clone();
    };
    let source = crate::common::start(source);
    let origin = ctx
        .origins
        .get(&v.source)
        .map_or(DVec3::ZERO, |o| DVec3::from_array(*o));
    let places: Vec<(DVec3, DVec3)> = match v.placement {
        Placement::Scatter => scatter(mesh, v.spacing, v.seed, shares, notes),
        Placement::GroupPoints => {
            let normals = point_normals(mesh);
            let group = mesh.vertex_groups().iter().find(|g| g.name == v.group);
            let out: Vec<(DVec3, DVec3)> = group
                .map(|g| {
                    (0..mesh.vertex_count())
                        .filter(|&p| g.weight(p).is_some_and(|w| w > 0.0))
                        .take(MAX_COPIES)
                        .map(|p| (dvec(mesh.positions()[p]), normals[p]))
                        .collect()
                })
                .unwrap_or_default();
            if out.is_empty() {
                notes.push(NO_POINTS.into());
            }
            out
        }
    };
    let mut out = mesh.clone();
    let mut draw = Draw(u64::from(v.seed).wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x1234_5678);
    let (lo, hi) = (v.scale[0].min(v.scale[1]), v.scale[0].max(v.scale[1]));
    let mut corners = Vec::new();
    for (p, n) in places {
        let up = if v.align && n != DVec3::ZERO {
            n
        } else {
            DVec3::Z
        };
        let align = DQuat::from_rotation_arc(DVec3::Z, up);
        let turn = (v.turn + v.random_turn * (2.0 * draw.next() - 1.0)).to_radians();
        let spin = DQuat::from_axis_angle(up, turn);
        let scale = lo + (hi - lo) * draw.next();
        let first = out.vertex_count() as u32;
        for &q in source.positions() {
            let local = (dvec(q) - origin) * scale;
            out.add_vertex(fvec(p + up * v.offset + spin * (align * local)));
        }
        for f in 0..source.face_count() {
            corners.clear();
            corners.extend(source.face(f).iter().map(|&c| c + first));
            out.add_face(&corners);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::start;
    use crate::common::tests::{closed, cube, sphere};
    use std::sync::Arc;

    fn ctx_with(source: RawMesh) -> Context {
        let mut c = Context::default();
        c.objects.insert("Stud".into(), Arc::new(source));
        c.origins.insert("Stud".into(), [0.0, 0.0, 0.0]);
        c
    }

    #[test]
    fn scatter_spreads_copies_no_closer_than_the_spacing() {
        let surface = start(&sphere(10.0, 24, 48));
        let mut stud = start(&cube(1.0));
        crate::common::move_points(&mut stud, None, |_, p| p - DVec3::new(0.5, 0.5, 0.0));
        let ctx = ctx_with(stud.clone());
        let v = SurfaceArrayValues {
            source: "Stud".into(),
            spacing: 4.0,
            ..SurfaceArrayValues::default()
        };
        let mut notes = Vec::new();
        let out = surface_array(&surface, &v, &ctx, None, &mut notes);
        assert!(notes.is_empty());
        let copies = (out.face_count() - surface.face_count()) / stud.face_count();
        // A sphere of 1257 mm² at 4 mm spacing: tens of copies.
        assert!((20..=120).contains(&copies), "{copies}");
        // The same seed gives the same spread; another seed another.
        assert_eq!(surface_array(&surface, &v, &ctx, None, &mut notes), out);
        let other = SurfaceArrayValues {
            seed: 2,
            ..v.clone()
        };
        assert_ne!(surface_array(&surface, &other, &ctx, None, &mut notes), out);
        // Each copy closed (a cube is), standing out of the surface.
        let mut part = RawMesh::new("one");
        let base = surface.vertex_count();
        for &p in &out.positions()[base..base + 8] {
            part.add_vertex(p);
        }
        for f in 0..6 {
            let c: Vec<u32> = out
                .face(surface.face_count() + f)
                .iter()
                .map(|&v| v - base as u32)
                .collect();
            part.add_face(&c);
        }
        assert!(closed(&part));
        let r = |q: [f32; 3]| dvec(q).length();
        let far = out.positions()[base..base + 8]
            .iter()
            .map(|&q| r(q))
            .fold(0.0, f64::max);
        assert!(far > 10.5, "{far}");
    }

    #[test]
    fn group_points_take_one_copy_each() {
        let mut surface = start(&sphere(10.0, 8, 16));
        let g = surface.insert_vertex_group(0, "Settings".into());
        for p in [3usize, 20, 40] {
            surface.set_weight(g, p, Some(1.0));
        }
        let ctx = ctx_with(start(&cube(1.0)));
        let v = SurfaceArrayValues {
            source: "Stud".into(),
            placement: Placement::GroupPoints,
            group: "Settings".into(),
            ..SurfaceArrayValues::default()
        };
        let mut notes = Vec::new();
        let out = surface_array(&surface, &v, &ctx, None, &mut notes);
        assert_eq!(out.face_count(), surface.face_count() + 3 * 6);
        let none = SurfaceArrayValues {
            group: "Nothing".into(),
            ..v
        };
        let same = surface_array(&surface, &none, &ctx, None, &mut notes);
        assert_eq!(same.face_count(), surface.face_count());
        assert_eq!(notes, vec![NO_POINTS.to_string()]);
    }
}
