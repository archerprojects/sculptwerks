//! SculptWerks — Ring Bend | v0.0.41 | Thursday 3 December 2026
//!
//! A straight band closed into a ring of an ISO 8653 size (production
//! notes §4.4; ISO 8653:2016 gives a ring's size as its inner circumference
//! in millimetres; Overwatch, Thursday 3 December 2026: ISO 8653 only, the
//! ring closed).
//!
//! The band runs along the Length axis; its lowest face across the
//! Thickness axis becomes the inside of the ring. Its length is taken round
//! the ring once, so its inside face measures exactly the size's
//! circumference whatever the band's own length; its thickness stands out
//! from the inside and its width (the third axis) is kept. The ring's
//! middle lies where the band's middle was, its inside touching the band's
//! inside face there; the band's two ends meet at the far side and are
//! joined, points within 0.001 mm of each other.

use std::f64::consts::TAU;

use werks_mesh::modifier::RingBendValues;
use werks_mesh::raw::RawMesh;

use crate::common::{bounds, dvec, fvec, merge_close, start};

/// What Ring Bend says when the band has no length.
pub const NO_LENGTH: &str = "Ring Bend: The Band Has No Length Along Its Axis";
/// What it says when the two axes are one.
pub const SAME_AXES: &str = "Ring Bend: Choose Two Different Axes";

/// The inner diameter of ISO 8653 size `size`, mm.
pub fn inner_diameter(size: f64) -> f64 {
    size / std::f64::consts::PI
}

/// `mesh` closed into a ring by `v`.
pub fn ring_bend(mesh: &RawMesh, v: &RingBendValues, notes: &mut Vec<String>) -> RawMesh {
    let (l, t) = (v.length_axis.index(), v.thickness_axis.index());
    if l == t {
        notes.push(SAME_AXES.into());
        return mesh.clone();
    }
    let mut out = start(mesh);
    let (lo, hi) = bounds(&out);
    let length = hi[l] - lo[l];
    if length <= 1e-9 || v.size <= 0.0 {
        notes.push(NO_LENGTH.into());
        return mesh.clone();
    }
    let r_in = v.size / TAU;
    let middle = (lo[l] + hi[l]) / 2.0;
    let centre_t = lo[t] + r_in;
    for p in 0..out.vertex_count() {
        let q = dvec(out.positions()[p]);
        let theta = TAU * (q[l] - lo[l]) / length - std::f64::consts::PI;
        let r = r_in + (q[t] - lo[t]);
        let mut to = q;
        // Turned so the faces keep facing out.
        to[l] = middle - r * theta.sin();
        to[t] = centre_t - r * theta.cos();
        out.set_position(p, fvec(to));
    }
    // The two ends meet at the far side: join them.
    let far = centre_t + r_in;
    merge_close(&out, 0.001, |_, p| {
        (p[l] - middle).abs() < 1e-3 * (1.0 + r_in) && p[t] >= far - 1e-6
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::tests::{closed, volume};
    use werks_mesh::modifier::Axis;

    /// A band `len` long (X), `w` wide (Y), `h` thick (Z), cut into `n`
    /// slices along its length, open at its two ends.
    fn band(len: f32, w: f32, h: f32, n: usize) -> RawMesh {
        let mut m = RawMesh::new("band");
        for i in 0..=n {
            let x = len * i as f32 / n as f32;
            for (y, z) in [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)] {
                m.add_vertex([x, y, z]);
            }
        }
        for i in 0..n {
            let b = 4 * i as u32;
            for k in 0..4u32 {
                let j = (k + 1) % 4;
                m.add_face(&[b + k, b + j, b + 4 + j, b + 4 + k]);
            }
        }
        m
    }

    #[test]
    fn a_band_closes_into_a_ring_of_the_size() {
        // Any length: the ring's inside measures the size.
        for len in [30.0, 60.0] {
            let m = band(len, 3.0, 1.5, 96);
            let mut notes = Vec::new();
            let v = RingBendValues {
                size: 54.0,
                length_axis: Axis::X,
                thickness_axis: Axis::Z,
            };
            let ring = ring_bend(&m, &v, &mut notes);
            assert!(notes.is_empty());
            assert!(closed(&ring), "closed at {len}");
            assert!(volume(&ring) > 0.0);
            // The inside's diameter: 54 / π, faceted a little by 96 slices.
            let (lo, hi) = bounds(&ring);
            let outside = hi.x - lo.x;
            let inside = outside - 2.0 * 1.5;
            assert!((inside - inner_diameter(54.0)).abs() < 0.01, "{inside}");
            // The width kept.
            assert!((hi.y - lo.y - 3.0).abs() < 1e-5);
        }
        let mut notes = Vec::new();
        let flat = RingBendValues {
            length_axis: Axis::Z,
            thickness_axis: Axis::Z,
            ..RingBendValues::default()
        };
        ring_bend(&band(30.0, 3.0, 1.5, 8), &flat, &mut notes);
        assert_eq!(notes, vec![SAME_AXES.to_string()]);
    }
}
