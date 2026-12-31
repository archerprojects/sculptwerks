//! SculptWerks — symmetry | v0.0.9 | Saturday 14 November 2026
//!
//! Mirror in X, Y and Z, and radial symmetry at any count about one axis
//! (production notes §4.2; wheels, rosettes, turbines, ornaments), for
//! every brush, through the scene's origin along its axes (objects have no
//! transforms, so this is Blender's object origin for an object not moved;
//! Overwatch, Saturday 14 November 2026). Mirrors and the radial copies
//! combine: X mirror with radial 6 gives 12 places.
//!
//! [`SymmetrySettings::transforms`] gives the linear maps, the first always
//! the identity; a dab at `c` is applied at `T c` for each map `T`, its
//! directions turned by `T` too.

use serde::{Deserialize, Serialize};
use werks_geom::{DMat3, DVec3};

/// An axis of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Axis {
    /// The X axis.
    X,
    /// The Y axis.
    Y,
    /// The Z axis (default: things turned on a wheel stand on Z).
    #[default]
    Z,
}

impl Axis {
    /// The axis as a unit vector.
    pub fn unit(self) -> DVec3 {
        match self {
            Self::X => DVec3::X,
            Self::Y => DVec3::Y,
            Self::Z => DVec3::Z,
        }
    }
}

/// Symmetry, for every brush.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SymmetrySettings {
    /// Mirror across the planes X = 0, Y = 0, Z = 0.
    pub mirror: [bool; 3],
    /// Radial symmetry is on.
    pub radial: bool,
    /// The axis the radial copies turn about.
    pub axis: Axis,
    /// How many radial copies, the stroke's own among them.
    pub count: u32,
}

impl Default for SymmetrySettings {
    fn default() -> Self {
        Self {
            mirror: [false; 3],
            radial: false,
            axis: Axis::Z,
            count: 6,
        }
    }
}

impl SymmetrySettings {
    /// Whether any symmetry is on.
    pub fn any(&self) -> bool {
        self.mirror.iter().any(|&m| m) || (self.radial && self.count > 1)
    }

    /// The maps a dab is applied through, the identity first, none twice.
    pub fn transforms(&self) -> Vec<DMat3> {
        let mut mirrors = vec![DMat3::IDENTITY];
        for k in 0..3 {
            if self.mirror[k] {
                let mut d = DVec3::ONE;
                d[k] = -1.0;
                let flip = DMat3::from_diagonal(d);
                let more: Vec<DMat3> = mirrors.iter().map(|m| flip * *m).collect();
                mirrors.extend(more);
            }
        }
        let count = if self.radial { self.count.max(1) } else { 1 };
        let mut out: Vec<DMat3> = Vec::new();
        for m in &mirrors {
            for i in 0..count {
                let angle = std::f64::consts::TAU * f64::from(i) / f64::from(count);
                let t = DMat3::from_axis_angle(self.axis.unit(), angle) * *m;
                if !out.iter().any(|o| o.abs_diff_eq(t, 1e-9)) {
                    out.push(t);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirrors_and_radial_copies_combine() {
        let mut s = SymmetrySettings::default();
        assert_eq!(s.transforms().len(), 1);
        assert!(!s.any());
        s.mirror = [true, false, false];
        let t = s.transforms();
        assert_eq!(t.len(), 2);
        assert_eq!(t[1] * DVec3::new(3.0, 1.0, 2.0), DVec3::new(-3.0, 1.0, 2.0));
        s.mirror = [true, true, true];
        assert_eq!(s.transforms().len(), 8);
        s.mirror = [false; 3];
        s.radial = true;
        s.count = 12;
        let t = s.transforms();
        assert_eq!(t.len(), 12);
        let p = DVec3::new(10.0, 0.0, 5.0);
        let q = t[3] * p; // a quarter turn about Z
        assert!((q - DVec3::new(0.0, 10.0, 5.0)).length() < 1e-9);
        s.mirror = [true, false, false];
        s.count = 6;
        assert_eq!(s.transforms().len(), 12);
        // Radial 2 about Z and mirrors in X and Y meet: the same maps once.
        s.mirror = [true, true, false];
        s.count = 2;
        assert_eq!(s.transforms().len(), 4);
    }
}
