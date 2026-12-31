//! SculptWerks — line geometry | v0.0.1 | Friday 13 November 2026
//!
//! Line vertices for the canvas, and the world axes. Positions are stored
//! relative to the renderer's *render origin* and only then converted to
//! `f32`, so geometry far from the world origin keeps sub-millimetre
//! precision on the GPU.

use bytemuck::{Pod, Zeroable};
use werks_geom::DVec3;

/// A line vertex: position, colour, distance along the line (for dashing) and
/// a dashed flag.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct LineVertex {
    /// Position relative to the render origin, mm.
    pub position: [f32; 3],
    /// Linear RGBA colour.
    pub color: [f32; 4],
    /// Distance from the line's start in mm (dash phase).
    pub along: f32,
    /// 1.0 for dashed lines, 0.0 for solid.
    pub dashed: f32,
}

/// Length of each drawn axis half, in mm (effectively "to the horizon").
pub const AXIS_LENGTH: f64 = 1e6;

/// `p` relative to the render `origin`, as `f32`.
pub fn rel(p: DVec3, origin: DVec3) -> [f32; 3] {
    (p - origin).as_vec3().to_array()
}

/// The X (red), Y (green) and Z (blue) world axes through the world origin,
/// relative to the render `origin`: solid in the positive direction, dashed
/// in the negative.
pub fn axes(origin: DVec3) -> Vec<LineVertex> {
    // Saturated and fairly dark, for contrast on the white background.
    const RED: [f32; 4] = [0.80, 0.02, 0.02, 1.0];
    const GREEN: [f32; 4] = [0.02, 0.45, 0.04, 1.0];
    const BLUE: [f32; 4] = [0.02, 0.08, 0.80, 1.0];
    let mut v = Vec::with_capacity(12);
    for (dir, color) in [(DVec3::X, RED), (DVec3::Y, GREEN), (DVec3::Z, BLUE)] {
        for (sign, dashed) in [(1.0, 0.0), (-1.0, 1.0)] {
            v.push(LineVertex {
                position: rel(DVec3::ZERO, origin),
                color,
                along: 0.0,
                dashed,
            });
            v.push(LineVertex {
                position: rel(dir * (sign * AXIS_LENGTH), origin),
                color,
                along: AXIS_LENGTH as f32,
                dashed,
            });
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_are_solid_forward_and_dashed_back() {
        let v = axes(DVec3::ZERO);
        assert_eq!(v.len(), 12);
        for pair in v.chunks(2) {
            assert_eq!(pair[0].position, [0.0; 3]);
            assert_eq!(pair[0].dashed, pair[1].dashed);
        }
        assert_eq!(v[1].position, [AXIS_LENGTH as f32, 0.0, 0.0]);
        assert_eq!(v[1].dashed, 0.0);
        assert_eq!(v[3].position, [-AXIS_LENGTH as f32, 0.0, 0.0]);
        assert_eq!(v[3].dashed, 1.0);
    }

    #[test]
    fn positions_are_relative_to_the_render_origin() {
        let origin = DVec3::new(1000.0, 2000.0, 0.0);
        assert_eq!(
            rel(DVec3::new(1000.001, 2000.0, 0.0), origin)[0],
            0.001f64 as f32
        );
    }
}
