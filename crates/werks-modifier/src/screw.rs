//! SculptWerks — Screw | v0.0.39 | Tuesday 1 December 2026
//!
//! The mesh's open edges swept round an axis through the centre
//! (production notes §4.4): each step turns them by the angle over the
//! steps and lifts them along the axis by the screw over the steps, every
//! iteration again. Each open edge sweeps a strip of quads. The profile's
//! own faces are kept at the start and copied, turned round, to the end,
//! so a sheet sweeps into a closed solid; a full turn with no rise closes
//! on itself and keeps neither. A mesh with no open edge has nothing to
//! sweep and is passed through, with a note.

use werks_geom::DVec3;
use werks_mesh::modifier::ScrewValues;
use werks_mesh::raw::{NOT_IN, RawMesh};

use crate::common::{darr, dvec, empty_like, fvec, start, turn, unit};

/// The note when there is nothing to sweep.
pub const NO_OPEN_EDGES: &str = "Screw Needs Open Edges";

/// `mesh` screwed by `v`; `None` when it has no open edge.
pub fn screw(mesh: &RawMesh, v: &ScrewValues) -> Option<RawMesh> {
    let one = start(mesh);
    // Open edges, each the way its one face runs: a side with no side the
    // other way (sorted, then searched, for speed on large meshes).
    let mut sides: Vec<(u32, u32)> = Vec::with_capacity(one.corner_count());
    for f in 0..one.face_count() {
        let c = one.face(f);
        for k in 0..c.len() {
            sides.push((c[k], c[(k + 1) % c.len()]));
        }
    }
    sides.sort_unstable();
    sides.dedup();
    let open: Vec<(u32, u32)> = sides
        .iter()
        .filter(|&&(a, b)| sides.binary_search(&(b, a)).is_err())
        .copied()
        .collect();
    if open.is_empty() {
        return None;
    }
    let steps = (v.steps.max(1) * v.iterations.max(1)) as usize;
    let total = v.angle.to_radians() * f64::from(v.iterations.max(1));
    let rise = v.screw * f64::from(v.iterations.max(1));
    let axis = unit(v.axis.index());
    let centre = darr(v.centre);
    let ring = (total.abs() - std::f64::consts::TAU).abs() < 1e-9 && rise == 0.0;
    let rings = if ring { steps } else { steps + 1 };
    let at = |p: DVec3, i: usize| {
        let s = i as f64 / steps as f64;
        centre + turn(p - centre, axis, total * s) + axis * (rise * s)
    };
    let n = one.vertex_count() as u32;
    let mut out = empty_like(&one);
    for i in 0..rings {
        for &p in one.positions() {
            out.add_vertex(fvec(at(dvec(p), i)));
        }
    }
    for (g, group) in one.vertex_groups().iter().enumerate() {
        for i in 0..rings {
            for (p, &w) in group.weights.iter().enumerate() {
                if w != NOT_IN {
                    out.set_weight(g, i * n as usize + p, Some(w));
                }
            }
        }
    }
    if one.has_mask() {
        for i in 0..rings {
            for p in 0..n as usize {
                let m = one.mask(p);
                if m != 0.0 {
                    out.set_mask(i * n as usize + p, m);
                }
            }
        }
    }
    // Which way the sweep runs against the profile's faces: walls and
    // caps turned round when it runs against their normals.
    let mut along = 0.0;
    for f in 0..one.face_count() {
        let c = one.face(f);
        let o = dvec(one.positions()[c[0] as usize]);
        let mut area = DVec3::ZERO;
        let mut mid = DVec3::ZERO;
        for i in 1..c.len() - 1 {
            area += (dvec(one.positions()[c[i] as usize]) - o)
                .cross(dvec(one.positions()[c[i + 1] as usize]) - o);
        }
        for &p in c {
            mid += dvec(one.positions()[p as usize]);
        }
        mid /= c.len() as f64;
        along += area.dot(at(mid, 1) - mid);
    }
    let flip = along < 0.0;
    let index = |p: u32, i: usize| (i % rings) as u32 * n + p;
    let face = |out: &mut RawMesh, mut c: Vec<u32>, turned: bool| {
        if turned != flip {
            c.reverse();
        }
        out.add_face(&c);
    };
    for i in 0..steps {
        for &(a, b) in &open {
            face(
                &mut out,
                vec![index(a, i), index(b, i), index(b, i + 1), index(a, i + 1)],
                false,
            );
        }
    }
    if !ring {
        for f in 0..one.face_count() {
            let c: Vec<u32> = one.face(f).to_vec();
            face(&mut out, c.iter().map(|&p| index(p, 0)).collect(), true);
            face(
                &mut out,
                c.iter().map(|&p| index(p, steps)).collect(),
                false,
            );
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::{closed, volume};
    use werks_mesh::modifier::Axis;

    /// A square sheet in the XZ plane, x 5 to 7, z 0 to 2, facing −Y.
    fn sheet() -> RawMesh {
        let mut m = RawMesh::new("sheet");
        for p in [
            [5.0, 0.0, 0.0],
            [7.0, 0.0, 0.0],
            [7.0, 0.0, 2.0],
            [5.0, 0.0, 2.0],
        ] {
            m.add_vertex(p);
        }
        m.add_face(&[0, 1, 2, 3]);
        m
    }

    #[test]
    fn a_half_turn_sweeps_a_closed_solid() {
        let v = ScrewValues {
            angle: 180.0,
            axis: Axis::Z,
            steps: 64,
            ..ScrewValues::default()
        };
        let out = screw(&sheet(), &v).unwrap();
        assert!(closed(&out));
        // Half a washer: π (7² − 5²) / 2 × 2 mm high, faceted a little.
        let exact = std::f64::consts::PI * 24.0;
        let got = volume(&out);
        assert!(got > 0.0 && (got - exact).abs() < 0.01 * exact, "{got}");
    }

    #[test]
    fn a_full_turn_closes_on_itself() {
        let v = ScrewValues {
            angle: 360.0,
            steps: 32,
            ..ScrewValues::default()
        };
        let out = screw(&sheet(), &v).unwrap();
        assert!(closed(&out));
        assert_eq!(out.vertex_count(), 4 * 32);
        assert!(volume(&out) > 0.0);
        let r = screw(&crate::common::tests::cube(2.0), &v);
        assert!(r.is_none());
    }
}
