//! SculptWerks — material profiles | v0.0.27 | Tuesday 24 November 2026
//!
//! A material profile (production notes §4.7; the suite's
//! `SUITE_FORMAT.md` §2): the limits a part is designed to, from the
//! printer or slurry vendor's data sheet or the user's own test prints.
//! Every number may be blank (`None`): profiles ship blank and no value is
//! hardcoded (production notes §2 item 12). The scene holds its profiles,
//! a default, and each object's own choice (`scene.rs`).
//!
//! Units are the format's: walls and radius in mm; shrinkage as linear %
//! of the printed size (20 means 100 mm comes out 80 mm); thickness
//! variation as % of the thinner section beside it; grading as % change in
//! thickness or lattice density per mm.

/// One material profile.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Profile {
    /// Its name.
    pub name: String,
    /// The thickest a section may be, mm.
    pub max_wall_mm: Option<f64>,
    /// The thinnest a section may be, mm.
    pub min_wall_mm: Option<f64>,
    /// The smallest radius of an internal corner, mm.
    pub min_corner_radius_mm: Option<f64>,
    /// Linear shrinkage in XY, % of the printed size.
    pub shrinkage_xy_pct: Option<f64>,
    /// Linear shrinkage in Z, % of the printed size.
    pub shrinkage_z_pct: Option<f64>,
    /// The most a section's thickness may differ from the thinner one
    /// beside it, %.
    pub max_thickness_variation_pct: Option<f64>,
    /// The steepest change in thickness or lattice density, % per mm.
    pub max_grading_rate_pct_per_mm: Option<f64>,
}

/// A profile's numbers: the format's key, the label on screen, the unit
/// shown, and the field.
pub struct Field {
    /// The key in `SUITE_shared`.
    pub key: &'static str,
    /// The label on screen.
    pub label: &'static str,
    /// The unit on screen.
    pub unit: &'static str,
    /// Reads it.
    pub get: fn(&Profile) -> Option<f64>,
    /// Sets it.
    pub set: fn(&mut Profile, Option<f64>),
}

/// Every number of a profile, in the format's order.
pub const FIELDS: [Field; 7] = [
    Field {
        key: "max_wall_mm",
        label: "Maximum Wall",
        unit: "mm",
        get: |p| p.max_wall_mm,
        set: |p, v| p.max_wall_mm = v,
    },
    Field {
        key: "min_wall_mm",
        label: "Minimum Wall",
        unit: "mm",
        get: |p| p.min_wall_mm,
        set: |p, v| p.min_wall_mm = v,
    },
    Field {
        key: "min_corner_radius_mm",
        label: "Minimum Internal Corner Radius",
        unit: "mm",
        get: |p| p.min_corner_radius_mm,
        set: |p, v| p.min_corner_radius_mm = v,
    },
    Field {
        key: "shrinkage_xy_pct",
        label: "Shrinkage XY",
        unit: "%",
        get: |p| p.shrinkage_xy_pct,
        set: |p, v| p.shrinkage_xy_pct = v,
    },
    Field {
        key: "shrinkage_z_pct",
        label: "Shrinkage Z",
        unit: "%",
        get: |p| p.shrinkage_z_pct,
        set: |p, v| p.shrinkage_z_pct = v,
    },
    Field {
        key: "max_thickness_variation_pct",
        label: "Maximum Thickness Variation",
        unit: "%",
        get: |p| p.max_thickness_variation_pct,
        set: |p, v| p.max_thickness_variation_pct = v,
    },
    Field {
        key: "max_grading_rate_pct_per_mm",
        label: "Maximum Grading Rate",
        unit: "% / mm",
        get: |p| p.max_grading_rate_pct_per_mm,
        set: |p, v| p.max_grading_rate_pct_per_mm = v,
    },
];

impl Profile {
    /// A blank profile named `name`.
    pub fn blank(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Whether a wall of `mm` lies within the profile's walls; if not, the
    /// limit it breaks, as the bottom line says it.
    pub fn check_wall(&self, what: &str, mm: f64) -> Result<(), String> {
        if let Some(most) = self.max_wall_mm
            && mm > most + 1e-9
        {
            return Err(format!(
                "{what} Is Over The Profile's Maximum: {most:.2} mm"
            ));
        }
        if let Some(least) = self.min_wall_mm
            && mm < least - 1e-9
        {
            return Err(format!(
                "{what} Is Under The Profile's Minimum: {least:.2} mm"
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_profile_limits_nothing() {
        let p = Profile::blank("Zirconia");
        assert!(FIELDS.iter().all(|f| (f.get)(&p).is_none()));
        assert!(p.check_wall("Wall", 0.001).is_ok());
        assert!(p.check_wall("Wall", 1000.0).is_ok());
    }

    #[test]
    fn walls_are_held_between_the_limits() {
        let mut p = Profile::blank("Alumina");
        (FIELDS[0].set)(&mut p, Some(4.0));
        (FIELDS[1].set)(&mut p, Some(0.8));
        assert_eq!(p.max_wall_mm, Some(4.0));
        assert!(p.check_wall("Wall", 2.0).is_ok());
        assert_eq!(
            p.check_wall("Wall", 5.0).unwrap_err(),
            "Wall Is Over The Profile's Maximum: 4.00 mm"
        );
        assert_eq!(
            p.check_wall("Shell", 0.5).unwrap_err(),
            "Shell Is Under The Profile's Minimum: 0.80 mm"
        );
    }
}
