//! SculptWerks — Lattice Infill on the field | v0.0.33 | Monday 30 November 2026
//!
//! The Volume tab's Lattice Infill (production notes §4.6; M07 0.0.25): the
//! inside of a volume object filled with a triply periodic minimal surface
//! (TPMS) lattice behind a solid shell, or the whole part made openwork.
//!
//! * **Lattices** ([`Kind`]): gyroid, Schwarz P and diamond, each as a
//!   **sheet**: the surface thickened to the Wall. A sheet parts space into
//!   two channel networks winding through each other, each one connected,
//!   so every cell drains: smooth, open-cell and interconnected, with no
//!   sharp joints.
//! * **Distance:** a TPMS is the zero set of a periodic function `F`; its
//!   distance is near `|F| / |∇F|` (the gradient by central differences),
//!   so the sheet is `|F| / |∇F| − wall / 2`, close to the Wall in mm.
//! * **The part:** solid to the Shell depth (depth measured as Hollow's,
//!   `hollow::Depth`), the lattice within: `max(field, min(depth − shell,
//!   sheet))`. Shell 0 makes openwork: the lattice through the whole part,
//!   `max(field, sheet)`.
//! * **Pockets:** where the shell cuts the channels it can seal small
//!   pockets off from both networks; they would not drain, so any void under
//!   a cell in volume is filled back, as Hollow fills small cavities.
//! * **Narrow channels** (0.0.26): where the channels' throat
//!   ([`Kind::throat`]) is under [`NARROW`] voxels, faces of the surface
//!   may cross in them; the lattice is still made and [`Filled::narrow`]
//!   says so.
//! * **Grading** ([`Grading`]): the sheet's wall changes evenly along an
//!   axis across the part, from the Wall to an end wall, held to a maximum
//!   rate (% change of the thinner wall per mm, the suite's unit; 0.0.27), since a sudden change in density is a
//!   source of uneven shrinkage. The material profile's limit takes the
//!   typed one's place when profiles come (production notes §4.7).
//! * **Held to the profile's maximum wall** (M07, 0.0.33; production notes
//!   §4.7): the shell where it meets the sheets, and a section thinner than
//!   twice the Shell left solid, can hold a ball wider than the maximum.
//!   With a limit, the lattice is held as Hollow is (`hollow::hold`): the
//!   outer surface stays, and within each ball wider than the maximum and
//!   the tolerance what lies over half the maximum below it is cut away,
//!   measured again up to `hollow::PASSES` times. A pocket so cut is kept
//!   and counted with the voids to drain, since filling it back would
//!   undo the hold (Overwatch, Sunday 29 November 2026).
//!
//! Refused: a wall or shell under two voxels, a cell under twice the
//! thickest wall, grading steeper than the maximum, and a tolerance under
//! half a voxel. Every computation
//! is `f64` (production notes §2 item 8).

use crate::grid::Grid;
use crate::hollow::{Depth, Limit, Shell, fill_back, hold, whole};
use std::f64::consts::TAU;
use werks_geom::DVec3;
use werks_mesh::field::Field;

/// The lattices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Schoen's gyroid.
    Gyroid,
    /// Schwarz's primitive surface.
    SchwarzP,
    /// Schwarz's diamond surface.
    Diamond,
}

impl Kind {
    /// Every lattice, in the order shown.
    pub const ALL: [Kind; 3] = [Kind::Gyroid, Kind::SchwarzP, Kind::Diamond];

    /// Its name on screen.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Gyroid => "Gyroid",
            Kind::SchwarzP => "Schwarz P",
            Kind::Diamond => "Diamond",
        }
    }

    /// The channels' throat for a 1 mm cell with no wall: the radius of
    /// the largest ball that passes all the way through a channel network.
    /// Measured once by an exact distance transform of the surface over two
    /// cells at 80 samples a cell, the radius found by halving until the
    /// points farther than it no longer join one side to the other (0.0.26).
    pub fn throat_radius(self) -> f64 {
        match self {
            Kind::Gyroid => 0.2054,
            Kind::SchwarzP => 0.2298,
            Kind::Diamond => 0.1571,
        }
    }

    /// The channels' narrowest width, mm, cells `cell` mm across and the
    /// sheet `wall` mm thick.
    pub fn throat(self, cell: f64, wall: f64) -> f64 {
        2.0 * self.throat_radius() * cell - wall
    }

    /// The periodic function whose zero set is the surface, at `q` in
    /// radians (one cell is 2π).
    fn f(self, q: DVec3) -> f64 {
        let (sx, sy, sz) = (q.x.sin(), q.y.sin(), q.z.sin());
        let (cx, cy, cz) = (q.x.cos(), q.y.cos(), q.z.cos());
        match self {
            Kind::Gyroid => sx * cy + sy * cz + sz * cx,
            Kind::SchwarzP => cx + cy + cz,
            Kind::Diamond => sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz,
        }
    }

    /// The sheet's signed distance at `p` (mm), cells `cell` mm across, the
    /// sheet `wall` mm thick: negative inside the sheet.
    pub fn sheet(self, p: DVec3, cell: f64, wall: f64) -> f64 {
        let k = TAU / cell;
        let q = p * k;
        let h = 1e-4;
        let d = |a: DVec3| (self.f(q + a) - self.f(q - a)) / (2.0 * h);
        let grad = DVec3::new(d(DVec3::X * h), d(DVec3::Y * h), d(DVec3::Z * h)) * k;
        // Kept from nothing where the gradient vanishes (away from the
        // surface): a fifth of its usual size, at least.
        let g = grad.length().max(0.2 * k);
        self.f(q).abs() / g - wall / 2.0
    }
}

/// The wall changing along an axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grading {
    /// The axis: 0 X, 1 Y, 2 Z.
    pub axis: usize,
    /// The wall at the part's far end along the axis, mm (the Wall at the
    /// near end).
    pub end_wall: f64,
    /// The steepest change allowed: % of the thinner wall per mm.
    pub max_rate: f64,
}

/// Lattice Infill's values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    /// Which lattice.
    pub kind: Kind,
    /// A cell's size, mm.
    pub cell: f64,
    /// The sheet's wall, mm (at the near end, when graded).
    pub wall: f64,
    /// The solid shell's thickness, mm; 0 for openwork.
    pub shell: f64,
    /// Grading, if any.
    pub grading: Option<Grading>,
    /// The part's profile's maximum wall to hold to, if set (0.0.33).
    pub limit: Option<Limit>,
}

/// Why Lattice Infill did nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refused {
    /// A wall or the shell is under two voxels.
    TooThin {
        /// The thinnest the field can hold, mm.
        least: f64,
    },
    /// The cell is under twice the thickest wall.
    CellTooSmall {
        /// The smallest cell, mm.
        least: f64,
    },
    /// The grading is steeper than its maximum.
    TooSteep {
        /// The end wall the maximum allows, mm.
        end_wall: f64,
    },
    /// The part has nothing inside the shell to fill.
    NoRoom,
    /// The tolerance is under half a voxel; `least` is the finest it can
    /// be, mm (0.0.33).
    ToleranceTooFine {
        /// The finest tolerance the field can hold, mm.
        least: f64,
    },
}

/// A filled field and what was found doing it.
#[derive(Debug, Clone)]
pub struct Filled {
    /// The part's new field.
    pub grid: Grid,
    /// Closed voids inside the shell: each a channel network, or a pocket
    /// cut to hold the maximum wall, to drain (0 for openwork, whose voids
    /// reach the outside, unless a pocket was cut).
    pub voids: usize,
    /// Pockets under a cell sealed off by the shell, filled back.
    pub pockets: usize,
    /// The channels' throat is under [`NARROW`] voxels: faces may cross in
    /// them; a finer voxel or a larger cell helps (0.0.26).
    pub narrow: bool,
    /// The share of the lattice's volume cut away to hold it to the
    /// profile's maximum wall (0–1); 0 when there is none (0.0.33).
    pub thinned: f64,
    /// The thickest section left, mm (the widest ball inside), when held
    /// to a maximum (0.0.33).
    pub thickest: Option<f64>,
}

/// Channels whose throat is under this many voxels are narrow: faces of
/// the extracted surface may cross in them.
pub const NARROW: f64 = 4.0;

/// Fills `field` with the lattice of `v`.
pub fn fill(field: &Field, v: &Values) -> Result<Filled, Refused> {
    let original = Grid::from_field(field);
    let voxel = original.voxel;
    let least = 2.0 * voxel;
    let end_wall = v.grading.map_or(v.wall, |g| g.end_wall);
    if v.wall < least || end_wall < least || (v.shell > 0.0 && v.shell < least) {
        return Err(Refused::TooThin { least });
    }
    if let Some(l) = v.limit
        && l.tolerance < voxel / 2.0
    {
        return Err(Refused::ToleranceTooFine { least: voxel / 2.0 });
    }
    let thickest = v.wall.max(end_wall);
    if v.cell < 2.0 * thickest {
        return Err(Refused::CellTooSmall {
            least: 2.0 * thickest,
        });
    }
    let (lo, hi) = whole(&original);
    // The part's own extent along the grading axis.
    let wall_at: Box<dyn Fn(DVec3) -> f64 + Sync> = match v.grading {
        None => Box::new(|_| v.wall),
        Some(g) => {
            let (plo, phi) = part_extent(&original, g.axis);
            let length = (phi - plo).max(voxel);
            let rate = (g.end_wall - v.wall).abs() / v.wall.min(g.end_wall) * 100.0 / length;
            if rate > g.max_rate + 1e-9 {
                let reach = 1.0 + g.max_rate * length / 100.0;
                let most = if g.end_wall > v.wall {
                    v.wall * reach
                } else {
                    v.wall / reach
                };
                return Err(Refused::TooSteep {
                    end_wall: most.max(least),
                });
            }
            let w0 = v.wall;
            Box::new(move |p: DVec3| {
                let t = ((p[g.axis] - plo) / length).clamp(0.0, 1.0);
                w0 + (g.end_wall - w0) * t
            })
        }
    };
    let mut grid = original.clone();
    let band = original.band();
    // Depth below the outer surface: as far as the shell and, to hold to
    // a maximum, past half of it by the widening.
    let held_reach = v
        .limit
        .map_or(0.0, |l| l.maximum / 2.0 + crate::hollow::WIDEN * voxel);
    let depth = (v.shell > 0.0 || v.limit.is_some())
        .then(|| Depth::of(&original, v.shell.max(held_reach) + band + voxel));
    if let Some(depth) = depth.as_ref().filter(|_| v.shell > 0.0) {
        grid.apply(lo, hi, |p, old| {
            if old >= 0.0 {
                return old;
            }
            let sheet = v.kind.sheet(p, v.cell, wall_at(p));
            old.max((depth.at(p) - v.shell).min(sheet) as f32)
        });
    } else {
        grid.apply(lo, hi, |p, old| {
            if old >= 0.0 {
                return old;
            }
            old.max(v.kind.sheet(p, v.cell, wall_at(p)) as f32)
        });
    }
    let mesh = crate::extract::Surface::of(&grid).mesh;
    let shells = crate::hollow::shells(&mesh);
    if shells.iter().all(|s| s.volume <= 0.0) {
        return Err(Refused::NoRoom);
    }
    // Pockets the shell seals off from the channel networks, under a cell
    // in volume, would not drain: filled back.
    let (pockets, voids): (Vec<&Shell>, Vec<&Shell>) = shells
        .iter()
        .filter(|s| s.volume < 0.0)
        .partition(|s| -s.volume < v.cell.powi(3));
    fill_back(&mut grid, &original, &pockets, mesh.positions());
    let mut voids = voids.len();
    let (thinned, thickest_left) = match (v.limit, depth.as_ref()) {
        (Some(l), Some(depth)) => {
            let (thinned, widest) = hold(&mut grid, depth, l);
            if thinned > 0.0 {
                // Pockets cut to hold the maximum are kept, to drain.
                voids = crate::hollow::shells(&crate::extract::Surface::of(&grid).mesh)
                    .iter()
                    .filter(|s| s.volume < 0.0)
                    .count();
            }
            (thinned, Some(widest))
        }
        _ => (0.0, None),
    };
    Ok(Filled {
        grid,
        voids,
        pockets: pockets.len(),
        narrow: v.kind.throat(v.cell, thickest) < NARROW * voxel,
        thinned,
        thickest: thickest_left,
    })
}

/// Where the part's inside starts and ends along `axis`, mm.
fn part_extent(grid: &Grid, axis: usize) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for b in grid.bricks() {
        let Some(vals) = grid.brick(b) else {
            if grid.slot(b) == crate::grid::Slot::Inside {
                let n = crate::grid::BRICK as i64;
                let a = grid.position(b.map(|x| x * n));
                let z = grid.position(b.map(|x| x * n + n - 1));
                lo = lo.min(a[axis]);
                hi = hi.max(z[axis]);
            }
            continue;
        };
        let n = crate::grid::BRICK;
        for (i, &x) in vals.iter().enumerate() {
            if x < 0.0 {
                let g = [
                    b[0] * n as i64 + (i % n) as i64,
                    b[1] * n as i64 + ((i / n) % n) as i64,
                    b[2] * n as i64 + (i / (n * n)) as i64,
                ];
                let p = grid.position(g)[axis];
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::construct::new_field;
    use crate::extract::Surface;
    use crate::extract::tests::closed_manifold;

    fn cube(half: f64, voxel: f64) -> Grid {
        let s = move |p: DVec3| {
            let q = p.abs() - DVec3::splat(half);
            q.max(DVec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0)
        };
        new_field(voxel, s, DVec3::splat(-half), DVec3::splat(half))
    }

    fn volume(g: &Grid) -> f64 {
        crate::hollow::shells(&Surface::of(g).mesh)
            .iter()
            .map(|s| s.volume)
            .sum()
    }

    fn values(kind: Kind, shell: f64) -> Values {
        Values {
            kind,
            cell: 8.0,
            wall: 1.0,
            shell,
            grading: None,
            limit: None,
        }
    }

    #[test]
    fn each_sheet_is_near_its_wall_thick() {
        // A sheet's volume is near its wall times its area; per unit
        // volume the area is about 3.09 / cell (gyroid), 2.35 / cell
        // (Schwarz P) and 3.84 / cell (diamond).
        let g = cube(8.0, 0.2);
        let whole = volume(&g);
        for (kind, area) in [
            (Kind::Gyroid, 3.09),
            (Kind::SchwarzP, 2.35),
            (Kind::Diamond, 3.84),
        ] {
            let f = fill(&g.to_field(), &values(kind, 0.0)).expect("filled");
            closed_manifold(&Surface::of(&f.grid).mesh);
            let share = volume(&f.grid) / whole;
            let want = area / 8.0 * 1.0;
            assert!(
                (share - want).abs() < want * 0.15,
                "{kind:?}: {share} against {want}"
            );
            // Openwork: every void reaches the outside.
            assert_eq!(f.voids, 0, "{kind:?}");
        }
    }

    #[test]
    fn behind_a_shell_the_voids_are_the_channel_networks() {
        let g = cube(8.0, 0.25);
        let f = fill(&g.to_field(), &values(Kind::Gyroid, 1.5)).expect("filled");
        closed_manifold(&Surface::of(&f.grid).mesh);
        // A sheet parts space in two networks, each one connected.
        assert_eq!(f.voids, 2);
        // The outside is untouched.
        let m = Surface::of(&f.grid).mesh;
        let (lo, hi) = m.bounds().expect("a surface");
        assert!((f64::from(hi[0]) - 8.0).abs() < 0.2 && (f64::from(lo[0]) + 8.0).abs() < 0.2);
    }

    #[test]
    fn narrow_channels_are_found_by_their_throat() {
        // Diamond, the narrowest: cell 6, wall 1 is a throat of about
        // 0.89 mm, under 4 voxels of 0.25; cell 10 about 2.14 mm.
        assert!((Kind::Diamond.throat(6.0, 1.0) - 0.885).abs() < 0.01);
        let field = cube(6.0, 0.25).to_field();
        let mut v = values(Kind::Diamond, 0.0);
        v.cell = 6.0;
        assert!(fill(&field, &v).expect("filled").narrow);
        v.cell = 10.0;
        assert!(!fill(&field, &v).expect("filled").narrow);
        assert!(Kind::Diamond.throat_radius() < Kind::Gyroid.throat_radius());
        assert!(Kind::Gyroid.throat_radius() < Kind::SchwarzP.throat_radius());
    }

    #[test]
    fn refusals() {
        let field = cube(8.0, 0.25).to_field();
        let mut v = values(Kind::Gyroid, 0.0);
        v.wall = 0.4;
        assert_eq!(
            fill(&field, &v).unwrap_err(),
            Refused::TooThin { least: 0.5 }
        );
        v.wall = 3.0;
        v.cell = 5.0;
        assert_eq!(
            fill(&field, &v).unwrap_err(),
            Refused::CellTooSmall { least: 6.0 }
        );
        let mut v = values(Kind::Gyroid, 0.0);
        v.grading = Some(Grading {
            axis: 0,
            end_wall: 3.0,
            max_rate: 5.0,
        });
        // 1 mm to 3 mm over a 16 mm part is 12.5% per mm; at 5% per mm the
        // wall reaches at most 1 × 1.8.
        let Err(Refused::TooSteep { end_wall }) = fill(&field, &v) else {
            panic!("not refused");
        };
        assert!((end_wall - 1.8).abs() < 0.05, "{end_wall}");
    }

    #[test]
    fn grading_thickens_the_wall_along_its_axis() {
        let g = cube(8.0, 0.2);
        let mut v = values(Kind::SchwarzP, 0.0);
        v.grading = Some(Grading {
            axis: 0,
            end_wall: 1.7,
            max_rate: 5.0,
        });
        let f = fill(&g.to_field(), &v).expect("filled");
        // More material at +X than at -X.
        let side = |sign: f64| {
            let mut inside = 0;
            for i in 0..40 {
                for j in 0..40 {
                    let p = DVec3::new(sign * 6.0, -7.8 + i as f64 * 0.4, -7.8 + j as f64 * 0.4);
                    inside += usize::from(f.grid.sample(p) < 0.0);
                }
            }
            inside
        };
        assert!(
            side(1.0) as f64 > side(-1.0) as f64 * 1.15,
            "{} {}",
            side(1.0),
            side(-1.0)
        );
    }

    /// Held to the profile's maximum wall (0.0.33): `values` with `limit`.
    fn held(kind: Kind, shell: f64, maximum: f64) -> Values {
        Values {
            limit: Some(Limit {
                maximum,
                tolerance: crate::hollow::tests::TOLERANCE,
            }),
            ..values(kind, shell)
        }
    }

    #[test]
    fn a_shelled_lattice_is_held_to_the_maximum() {
        // A shell at the maximum: where the sheets meet it, and at the
        // cube's edges and corners, the sections are wider.
        use crate::hollow::tests::{TOLERANCE, over};
        let field = cube(8.0, 0.4).to_field();
        let free = fill(&field, &values(Kind::Gyroid, 3.0)).expect("filled");
        assert_eq!((free.thinned, free.thickest), (0.0, None));
        let (n, most) = over(&Surface::of(&free.grid).mesh, 3.0, 3.0 + TOLERANCE);
        assert!(n > 0, "unheld, the thickest {most}");
        let f = fill(&field, &held(Kind::Gyroid, 3.0, 3.0)).expect("filled");
        let mesh = Surface::of(&f.grid).mesh;
        closed_manifold(&mesh);
        let (n, most) = over(&mesh, 3.0, 3.0 + TOLERANCE);
        assert_eq!(n, 0, "{n} faces over the maximum, the thickest {most}");
        assert!(f.thinned > 0.0, "{}", f.thinned);
        assert!(f.thickest.expect("held") <= 3.0 + TOLERANCE);
        // The cut, where both networks meet the shell, may join them: at
        // least one void, every channel still draining into it.
        assert!(f.voids >= 1, "{}", f.voids);
        // The outside is untouched.
        let (lo, hi) = mesh.bounds().expect("a surface");
        assert!((f64::from(hi[0]) - 8.0).abs() < 0.2 && (f64::from(lo[0]) + 8.0).abs() < 0.2);
    }

    #[test]
    fn a_section_thinner_than_twice_the_shell_gains_a_pocket() {
        // A slab 5 mm thick behind a 3 mm shell stays solid, over the
        // maximum of 4: held, it gains a pocket to drain.
        use crate::hollow::tests::{TOLERANCE, cuboid, over};
        let half = DVec3::new(10.0, 10.0, 2.5);
        let field = new_field(0.4, cuboid(half), -half, half).to_field();
        let f = fill(&field, &held(Kind::Gyroid, 3.0, 4.0)).expect("filled");
        let mesh = Surface::of(&f.grid).mesh;
        closed_manifold(&mesh);
        let (n, most) = over(&mesh, 4.0, 4.0 + TOLERANCE);
        assert_eq!(n, 0, "{n} faces over the maximum, the thickest {most}");
        assert!(f.thinned > 0.0 && f.voids >= 1, "{} {}", f.thinned, f.voids);
    }

    #[test]
    fn a_lattice_tolerance_under_half_a_voxel_is_refused() {
        let field = cube(8.0, 0.4).to_field();
        let mut v = held(Kind::Gyroid, 3.0, 3.0);
        v.limit = Some(Limit {
            maximum: 3.0,
            tolerance: 0.1,
        });
        assert_eq!(
            fill(&field, &v).unwrap_err(),
            Refused::ToleranceTooFine { least: 0.2 }
        );
    }
}
