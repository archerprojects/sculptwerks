//! SculptWerks — Hollow on the field | v0.0.34 | Monday 30 November 2026
//!
//! The Volume tab's Hollow (production notes §4.6; M07 0.0.24): a volume
//! object made a shell. The outer surface is left as it is and an inner
//! wall is made the Wall Thickness inside it, closing a cavity. The method
//! follows MeshForge's Hollow (reference only, production notes §5 item 8),
//! here on the field:
//!
//! * **Depth.** The field holds distance only within its narrow band, so
//!   an inside sample's depth is its distance to the outer surface, found
//!   by the BVH's nearest search over the surface worked out from the field,
//!   sought only as far as the wall plus the band and a voxel: anything
//!   deeper is cavity whatever its depth, so the cost follows the surface's
//!   area, not the part's volume.
//! * **The shell** is the part intersected with "depth under the wall":
//!   `max(field, depth − wall)`, a sharp intersection, so the inner wall
//!   lies the wall's distance from every point of the outer surface.
//! * **Too thin to hollow.** Wherever the part is thinner than twice the
//!   wall there is no room for a cavity and it stays solid of itself. The
//!   share of the outer surface where that is so ([`Hollowed::thin_share`])
//!   is found by a ray inward from each face: it meets the surface again
//!   within twice the wall.
//! * **Small cavities dropped.** A cavity smaller than a cube one wall
//!   across is filled back: the field as it was, within the band of that
//!   cavity's surface.
//! * **Held to the profile's maximum wall** (M07, 0.0.32; production notes
//!   §4.7): a section's thickness is the widest ball inside it, as the
//!   suite's thickness measurement reads it. Where the shell holds a ball
//!   wider than the maximum (a part too thin to hollow at the wall, a
//!   shell's corners and edges, a cavity filled back), the outer surface
//!   stays and the inside gives way: within each such ball, widened by
//!   [`WIDEN`] voxels so the cut reaches the cavity, everything deeper than
//!   half the maximum below the outer surface is cut away. Outside the
//!   ball the cut rises a millimetre for each millimetre away (0.0.34), so
//!   the inner wall slopes back to the wall with no step and leaves no
//!   knife edge where it meets the cavity. A corner's cavity reaches
//!   toward it; a section too thin to hollow gains a pocket of its own. Measured again and cut again, up to [`PASSES`] times,
//!   until no ball is wider than the maximum and the tolerance.
//! * No drain holes: a hollowed part goes to MeshForge for them
//!   (production notes §4.6, SD-SW-004).
//!
//! Refused: a wall under two voxels (the field cannot hold it), a tolerance
//! under half a voxel (nor can it place a surface finer), and a part with
//! no room for a cavity at the wall. Every computation is `f64`
//! (production notes §2 item 8).

use crate::extract::Surface;
use crate::grid::Grid;
use rayon::prelude::*;
use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_mesh::field::Field;
use werks_mesh::raw::RawMesh;

/// A hollowed field and what was found doing it.
#[derive(Debug, Clone)]
pub struct Hollowed {
    /// The shell's field.
    pub grid: Grid,
    /// The cavities kept.
    pub cavities: usize,
    /// The cavities too small to keep, filled back.
    pub dropped: usize,
    /// The share of the outer surface's area too thin to hollow (0–1).
    pub thin_share: f64,
    /// The share of the shell's volume cut away to hold it to the
    /// profile's maximum wall (0–1); 0 when there is none.
    pub thinned: f64,
    /// The thickest section left, mm (the widest ball inside the shell),
    /// when held to a maximum.
    pub thickest: Option<f64>,
}

/// The profile's maximum wall Hollow holds to (production notes §4.7;
/// 0.0.32).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    /// The maximum wall, mm.
    pub maximum: f64,
    /// How far over it a section may read, mm: at least half a voxel.
    pub tolerance: f64,
}

/// How many times the shell is measured again and cut.
pub const PASSES: usize = 3;

/// How far, in voxels, each ball too wide is widened for the cut, so the
/// cut reaches the cavity beside it.
pub const WIDEN: f64 = 2.0;

/// Why Hollow did nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refused {
    /// The wall is under two voxels; `least` is the thinnest it can be, mm.
    WallTooThin {
        /// The thinnest wall the field can hold, mm.
        least: f64,
    },
    /// No cavity forms at this wall: the part is too thin everywhere.
    NoRoom,
    /// The tolerance is under half a voxel; `least` is the finest it can
    /// be, mm.
    ToleranceTooFine {
        /// The finest tolerance the field can hold, mm.
        least: f64,
    },
}

/// Hollows `field` to a wall `wall` mm thick, held to `limit` when the
/// part's profile sets a maximum wall.
pub fn hollow(field: &Field, wall: f64, limit: Option<Limit>) -> Result<Hollowed, Refused> {
    let original = Grid::from_field(field);
    let voxel = original.voxel;
    if wall < 2.0 * voxel {
        return Err(Refused::WallTooThin { least: 2.0 * voxel });
    }
    if let Some(l) = limit
        && l.tolerance < voxel / 2.0
    {
        return Err(Refused::ToleranceTooFine { least: voxel / 2.0 });
    }
    let band = original.band();
    let depth = Depth::of(&original, wall + band + voxel);

    // The shell: the part where the depth is under the wall.
    let mut grid = original.clone();
    let (lo, hi) = whole(&grid);
    grid.apply(lo, hi, |p, old| {
        if old >= 0.0 {
            return old;
        }
        old.max((depth.at(p) - wall) as f32)
    });

    // Cavities: the shells whose volume is negative (they face inward).
    let inner = Surface::of(&grid).mesh;
    let shells = shells(&inner);
    let cavities: Vec<&Shell> = shells.iter().filter(|s| s.volume < 0.0).collect();
    let (small, kept): (Vec<&Shell>, Vec<&Shell>) =
        cavities.into_iter().partition(|s| -s.volume < wall.powi(3));
    if kept.is_empty() {
        return Err(Refused::NoRoom);
    }
    fill_back(&mut grid, &original, &small, inner.positions());

    let mut cavities = kept.len();
    let (thinned, thickest) = match limit {
        Some(l) => {
            let (thinned, thickest) = hold(&mut grid, &depth, l);
            if thinned > 0.0 {
                cavities = self::shells(&Surface::of(&grid).mesh)
                    .iter()
                    .filter(|s| s.volume < 0.0)
                    .count();
            }
            (thinned, Some(thickest))
        }
        None => (0.0, None),
    };

    Ok(Hollowed {
        grid,
        cavities,
        dropped: small.len(),
        thin_share: thin_share(&depth.points, &depth.triangles, &depth.bvh, 2.0 * wall),
        thinned,
        thickest,
    })
}

/// Holds the shell `grid` to `limit`: measured from its own surface, each
/// ball wider than the maximum and the tolerance has what lies deeper than
/// half the maximum below the outer surface (`outer`) cut away, widened by
/// [`WIDEN`] voxels; again until none is left or [`PASSES`] cuts are made.
/// Returns the share of the shell's volume cut and the thickest section
/// left, mm (twice the widest ball's radius).
pub(crate) fn hold(grid: &mut Grid, outer: &Depth, limit: Limit) -> (f64, f64) {
    let voxel = grid.voxel;
    let half = limit.maximum / 2.0;
    let over = half + limit.tolerance / 2.0;
    let widen = WIDEN * voxel;
    let reach = outer.reach + half;
    let before = inside_count(grid);
    let mut pass = 0;
    loop {
        let shell = Depth::of(grid, reach);
        let (balls, widest) = too_wide(grid, &shell, over);
        if balls.is_empty() || pass == PASSES {
            let after = inside_count(grid);
            let thinned = if before > 0 {
                before.saturating_sub(after) as f64 / before as f64
            } else {
                0.0
            };
            return (thinned, 2.0 * widest);
        }
        cut(grid, outer, half, &balls, widen);
        pass += 1;
    }
}

/// Every brick slot of `grid` not wholly outside.
fn solid_bricks(grid: &Grid) -> Vec<crate::grid::BrickKey> {
    let (lo, hi) = grid.brick_range();
    let mut out = Vec::new();
    for z in lo[2]..hi[2] {
        for y in lo[1]..hi[1] {
            for x in lo[0]..hi[0] {
                let b = [x, y, z];
                if !matches!(grid.slot(b), crate::grid::Slot::Outside) {
                    out.push(b);
                }
            }
        }
    }
    out
}

/// The samples of brick `b`, by index.
fn brick_samples(b: crate::grid::BrickKey) -> impl Iterator<Item = [i64; 3]> {
    let n = crate::grid::BRICK as i64;
    (0..n).flat_map(move |z| {
        (0..n).flat_map(move |y| (0..n).map(move |x| [b[0] * n + x, b[1] * n + y, b[2] * n + z]))
    })
}

/// How many samples of `grid` are inside.
fn inside_count(grid: &Grid) -> usize {
    solid_bricks(grid)
        .par_iter()
        .map(|&b| brick_samples(b).filter(|&g| grid.inside(g)).count())
        .sum()
}

/// The balls inside `grid` wider than twice `over`, measured from its own
/// surface (`shell`), one per cell two voxels across (its widest), as
/// (centre, radius); and the widest ball's radius, mm. The depth is read
/// at the samples, but a ball's centre may fall between them (along a
/// shell's edge, up to half a sample's diagonal deeper), so each sample
/// within that of `over` has its ball measured exactly: shrunk from its
/// nearest surface point, as the suite's thickness measurement does
/// (`werks_mesh::thickness::ball`).
fn too_wide(grid: &Grid, shell: &Depth, over: f64) -> (Vec<(DVec3, f64)>, f64) {
    let cell = 2.0 * grid.voxel;
    let near = over - 3f64.sqrt() / 2.0 * grid.voxel;
    let found: Vec<(Vec<(DVec3, f64)>, f64)> = solid_bricks(grid)
        .par_iter()
        .map(|&b| {
            let mut wide = Vec::new();
            let mut widest = 0.0f64;
            for g in brick_samples(b).filter(|&g| grid.inside(g)) {
                let p = grid.position(g);
                let Some(q) = shell.nearest(p) else {
                    // Deeper than the reach: wider than any wall.
                    widest = widest.max(shell.reach);
                    wide.push((p, shell.reach));
                    continue;
                };
                widest = widest.max(q.distance);
                if q.distance <= near {
                    continue;
                }
                let Some(n) = ((p - q.point) / q.distance).try_normalize() else {
                    continue;
                };
                let r = werks_mesh::thickness::ball(
                    &shell.points,
                    &shell.triangles,
                    &shell.bvh,
                    q.point,
                    n,
                    shell.reach,
                )
                .max(q.distance);
                widest = widest.max(r);
                if r > over {
                    wide.push((q.point + n * r, r));
                }
            }
            (wide, widest)
        })
        .collect();
    let mut widest = 0.0f64;
    let mut by_cell: std::collections::HashMap<[i64; 3], (DVec3, f64)> =
        std::collections::HashMap::new();
    for (wide, w) in found {
        widest = widest.max(w);
        for (c, r) in wide {
            let k = (c / cell).floor();
            let key = [k.x as i64, k.y as i64, k.z as i64];
            let e = by_cell.entry(key).or_insert((c, r));
            if r > e.1 {
                *e = (c, r);
            }
        }
    }
    (by_cell.into_values().collect(), widest)
}

/// Cuts from `grid`, within each of `balls` widened by `widen`, what lies
/// deeper than `half` below the outer surface (`outer`). Outside the balls
/// the depth cut rises a millimetre for each millimetre away (0.0.34), so
/// the inner wall slopes back to where it was with no step: a sphere
/// meeting the cavity at a shallow angle left a knife edge of solid.
fn cut(grid: &mut Grid, outer: &Depth, half: f64, balls: &[(DVec3, f64)], widen: f64) {
    // Past this far from a ball the depth cannot reach the ramp.
    let ramp = (outer.reach - half).max(0.0);
    let most = balls.iter().map(|b| b.1).fold(0.0, f64::max) + widen + ramp;
    let key = |p: DVec3| {
        let k = (p / most).floor();
        [k.x as i64, k.y as i64, k.z as i64]
    };
    let mut by_cell: std::collections::HashMap<[i64; 3], Vec<(DVec3, f64)>> =
        std::collections::HashMap::new();
    let (mut lo, mut hi) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for &(c, r) in balls {
        by_cell.entry(key(c)).or_default().push((c, r));
        lo = lo.min(c - DVec3::splat(r + widen + ramp));
        hi = hi.max(c + DVec3::splat(r + widen + ramp));
    }
    grid.apply(lo, hi, |p, old| {
        if old >= 0.0 {
            return old;
        }
        let k = key(p);
        let mut ball = f64::NEG_INFINITY;
        for dz in -1..=1 {
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let Some(near) = by_cell.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                        continue;
                    };
                    for &(c, r) in near {
                        ball = ball.max(r + widen - (p - c).length());
                    }
                }
            }
        }
        if ball <= -ramp {
            return old;
        }
        let deep = outer.at(p) - half + ball.min(0.0);
        old.max(deep as f32)
    });
}

/// Fills the voids `small` (shells of `grid`'s surface, whose points are
/// `positions`) back with the field as it was in `original`: inside each
/// one (by winding number) and within the band of its surface.
pub(crate) fn fill_back(
    grid: &mut Grid,
    original: &Grid,
    small: &[&Shell],
    positions: &[[f32; 3]],
) {
    let band = original.band();
    let margin = DVec3::splat(band + original.voxel);
    for s in small {
        let tri = &s.triangles;
        let tree = TriangleBvh::build(positions, tri);
        let winding = werks_geom::winding::Winding::build(positions, tri);
        grid.apply(s.lo - margin, s.hi + margin, |p, cur| {
            let near = tree.nearest(positions, tri, p, band).is_some();
            if near || winding.at(p).abs() > 0.5 {
                original.sample(p) as f32
            } else {
                cur
            }
        });
    }
}

/// The box of every brick slot of `grid`.
pub(crate) fn whole(grid: &Grid) -> (DVec3, DVec3) {
    let (blo, bhi) = grid.brick_range();
    let b = crate::grid::BRICK as i64;
    (
        grid.position(blo.map(|x| x * b)),
        grid.position(bhi.map(|x| x * b - 1)),
    )
}

/// Depth below a field's surface: distance to the surface worked out from
/// it, by the BVH's nearest search, sought only as far as `reach`.
pub(crate) struct Depth {
    points: Vec<[f32; 3]>,
    triangles: Vec<u32>,
    bvh: TriangleBvh,
    reach: f64,
}

impl Depth {
    /// The surface of `grid`, ready to measure from.
    pub(crate) fn of(grid: &Grid, reach: f64) -> Self {
        let outer = Surface::of(grid).mesh;
        let points = outer.positions().to_vec();
        let triangles = outer.triangles();
        let bvh = TriangleBvh::build(&points, &triangles);
        Self {
            points,
            triangles,
            bvh,
            reach,
        }
    }

    /// The nearest point of the surface to `p`, if within the reach.
    fn nearest(&self, p: DVec3) -> Option<werks_geom::bvh::Nearest> {
        self.bvh
            .nearest(&self.points, &self.triangles, p, self.reach)
    }

    /// The distance from `p` to the surface, or the reach if farther.
    pub(crate) fn at(&self, p: DVec3) -> f64 {
        self.bvh
            .nearest(&self.points, &self.triangles, p, self.reach)
            .map_or(self.reach, |n| n.distance)
    }
}

/// One connected piece of a surface.
#[derive(Debug, Clone)]
pub(crate) struct Shell {
    /// Its triangles, three point indices each.
    pub(crate) triangles: Vec<u32>,
    /// Its signed volume, mm³: negative when its faces face inward.
    pub(crate) volume: f64,
    /// Its box.
    pub(crate) lo: DVec3,
    pub(crate) hi: DVec3,
}

/// The connected pieces of `mesh`'s triangles, joined through shared
/// points.
pub(crate) fn shells(mesh: &RawMesh) -> Vec<Shell> {
    let tri = mesh.triangles();
    let n = mesh.vertex_count();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn find(parent: &mut [u32], mut x: u32) -> u32 {
        while parent[x as usize] != x {
            parent[x as usize] = parent[parent[x as usize] as usize];
            x = parent[x as usize];
        }
        x
    }
    for t in tri.as_chunks::<3>().0 {
        let a = find(&mut parent, t[0]);
        for &c in &t[1..] {
            let b = find(&mut parent, c);
            if a != b {
                parent[b as usize] = a;
            }
        }
    }
    let at = |i: u32| {
        let p = mesh.positions()[i as usize];
        DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
    };
    let mut by_root: std::collections::HashMap<u32, Shell> = std::collections::HashMap::new();
    for t in tri.as_chunks::<3>().0 {
        let root = find(&mut parent, t[0]);
        let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
        let s = by_root.entry(root).or_insert_with(|| Shell {
            triangles: Vec::new(),
            volume: 0.0,
            lo: DVec3::splat(f64::INFINITY),
            hi: DVec3::splat(f64::NEG_INFINITY),
        });
        s.triangles.extend_from_slice(t);
        s.volume += a.dot(b.cross(c)) / 6.0;
        s.lo = s.lo.min(a).min(b).min(c);
        s.hi = s.hi.max(a).max(b).max(c);
    }
    by_root.into_values().collect()
}

/// The share of the surface's area where a ray inward from a face's
/// centre meets the surface again within `within` mm.
fn thin_share(points: &[[f32; 3]], triangles: &[u32], bvh: &TriangleBvh, within: f64) -> f64 {
    let at = |i: u32| {
        let p = points[i as usize];
        DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
    };
    let (thin, all) = triangles
        .par_chunks_exact(3)
        .map(|t| {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            let n = (b - a).cross(c - a);
            let area = n.length() / 2.0;
            let Some(inward) = (-n).try_normalize() else {
                return (0.0, 0.0);
            };
            let start = (a + b + c) / 3.0 + inward * 1e-4;
            let hit = bvh
                .ray_cast(points, triangles, start, inward)
                .is_some_and(|h| h.t < within);
            (if hit { area } else { 0.0 }, area)
        })
        .reduce(|| (0.0, 0.0), |x, y| (x.0 + y.0, x.1 + y.1));
    if all > 0.0 { thin / all } else { 0.0 }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::construct::{join, new_field};
    use crate::extract::tests::closed_manifold;

    fn ball(r: f64, voxel: f64) -> Grid {
        new_field(
            voxel,
            |p: DVec3| p.length() - r,
            DVec3::splat(-r),
            DVec3::splat(r),
        )
    }

    #[test]
    fn a_ball_hollows_to_a_closed_shell() {
        let field = ball(10.0, 0.4).to_field();
        let h = hollow(&field, 2.0, None).expect("hollowed");
        assert_eq!((h.cavities, h.dropped), (1, 0));
        assert!(h.thin_share < 0.01, "{}", h.thin_share);
        let mesh = Surface::of(&h.grid).mesh;
        closed_manifold(&mesh);
        let sh = shells(&mesh);
        assert_eq!(sh.len(), 2);
        let cavity = sh.iter().find(|s| s.volume < 0.0).expect("a cavity");
        let want = 4.0 / 3.0 * std::f64::consts::PI * 8.0f64.powi(3);
        assert!(
            (-cavity.volume - want).abs() < want * 0.05,
            "{}",
            cavity.volume
        );
        // The outer surface is left as it was.
        let outer = sh.iter().find(|s| s.volume > 0.0).expect("the outside");
        assert!((outer.hi.x - 10.0).abs() < 0.2 && (outer.lo.x + 10.0).abs() < 0.2);
    }

    #[test]
    fn a_wall_under_two_voxels_is_refused() {
        let field = ball(10.0, 0.4).to_field();
        assert_eq!(
            hollow(&field, 0.5, None).unwrap_err(),
            Refused::WallTooThin { least: 0.8 }
        );
    }

    #[test]
    fn a_thin_slab_has_no_room() {
        let slab = |p: DVec3| {
            let q = p.abs() - DVec3::new(10.0, 10.0, 1.5);
            q.max(DVec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0)
        };
        let g = new_field(
            0.4,
            slab,
            DVec3::new(-10.0, -10.0, -1.5),
            DVec3::new(10.0, 10.0, 1.5),
        );
        assert_eq!(
            hollow(&g.to_field(), 2.0, None).unwrap_err(),
            Refused::NoRoom
        );
    }

    #[test]
    fn a_small_cavity_is_filled_back() {
        // A big ball and a small one, joined by a thin neck: at a wall of
        // 3.5 the small ball's cavity is under a cube one wall across.
        let mut g = ball(10.0, 0.4);
        let c = DVec3::new(17.0, 0.0, 0.0);
        join(
            &mut g,
            move |p: DVec3| (p - c).length() - 4.6,
            c - DVec3::splat(4.6),
            c + DVec3::splat(4.6),
            false,
            0.0,
        );
        let neck = |p: DVec3| {
            let x = p.x.clamp(8.0, 14.0);
            (p - DVec3::new(x, 0.0, 0.0)).length() - 1.5
        };
        join(
            &mut g,
            neck,
            DVec3::new(8.0, -1.5, -1.5),
            DVec3::new(14.0, 1.5, 1.5),
            false,
            0.0,
        );
        let h = hollow(&g.to_field(), 3.5, None).expect("hollowed");
        assert_eq!(h.cavities, 1);
        assert!(h.dropped >= 1, "{}", h.dropped);
        let mesh = Surface::of(&h.grid).mesh;
        closed_manifold(&mesh);
        assert_eq!(shells(&mesh).iter().filter(|s| s.volume < 0.0).count(), 1);
        // The neck is solid: a little of the surface too thin to hollow.
        assert!(
            h.thin_share > 0.005 && h.thin_share < 0.1,
            "{}",
            h.thin_share
        );
    }

    /// A box `half` across each way from the centre.
    pub(crate) fn cuboid(half: DVec3) -> impl Fn(DVec3) -> f64 + Sync {
        move |p: DVec3| {
            let q = p.abs() - half;
            q.max(DVec3::ZERO).length() + q.x.max(q.y).max(q.z).min(0.0)
        }
    }

    /// The faces of `mesh` over `most` mm by the suite's thickness
    /// measurement (`thickness.rs`, as the Uniformity Check reads it), and
    /// the thickest face, mm.
    pub(crate) fn over(mesh: &RawMesh, maximum: f64, most: f64) -> (usize, f64) {
        use werks_mesh::thickness::{Values, thickness};
        let t = thickness(mesh, &Values::for_walls(mesh, 0.0, Some(maximum)));
        (t.thick_faces(most).len(), t.range.1)
    }

    /// The thinnest face of `mesh` by the suite's thickness measurement
    /// among those lying deeper than `deeper` mm below the outer surface of
    /// `original` (the inner wall, not the part's own outside), mm.
    pub(crate) fn inner_thinnest(mesh: &RawMesh, original: &Grid, deeper: f64) -> f64 {
        use werks_mesh::thickness::{Values, thickness};
        let t = thickness(mesh, &Values::for_minimum(mesh, 0.0));
        let outer = Depth::of(original, deeper + 1.0);
        let at = |v: u32| DVec3::from(mesh.positions()[v as usize].map(f64::from));
        (0..mesh.face_count())
            .filter(|&f| mesh.is_live(f))
            .filter(|&f| {
                let c = mesh.face(f);
                let centre =
                    c.iter().map(|&v| at(v)).fold(DVec3::ZERO, |a, b| a + b) / c.len() as f64;
                outer.at(centre) > deeper
            })
            .map(|f| t.faces[f])
            .fold(f64::INFINITY, f64::min)
    }

    /// Half a voxel at 0.4 mm.
    pub(crate) const TOLERANCE: f64 = 0.2;

    #[test]
    fn a_part_thinner_than_twice_the_wall_is_held_to_the_maximum() {
        // A ball with a slab 5 mm thick: at a wall of 3 the slab is too
        // thin to hollow, over the maximum of 4 (5.00 mm in 0.0.31).
        let mut g = ball(10.0, 0.4);
        let half = DVec3::new(7.0, 6.0, 2.5);
        let c = DVec3::new(15.0, 0.0, 0.0);
        let slab = cuboid(half);
        join(&mut g, move |p| slab(p - c), c - half, c + half, false, 0.0);
        let limit = Limit {
            maximum: 4.0,
            tolerance: TOLERANCE,
        };
        let h = hollow(&g.to_field(), 3.0, Some(limit)).expect("hollowed");
        let mesh = Surface::of(&h.grid).mesh;
        closed_manifold(&mesh);
        let (n, most) = over(&mesh, 4.0, 4.0 + TOLERANCE);
        assert_eq!(n, 0, "{n} faces over the maximum, the thickest {most}");
        assert!(h.thinned > 0.0, "{}", h.thinned);
        let thickest = h.thickest.expect("held");
        assert!(thickest <= 4.0 + TOLERANCE, "{thickest}");
        // The cut leaves no knife edge on the inner wall (0.0.34).
        let thinnest = inner_thinnest(&mesh, &g, 1.0);
        assert!(thinnest >= 2.0 - 0.4, "{thinnest}");
    }

    #[test]
    fn a_box_hollowed_at_the_maximum_has_no_corner_over_it() {
        // At a wall of 3, a box's corners read 3.82 mm in 0.0.31.
        let g = new_field(
            0.4,
            cuboid(DVec3::splat(10.0)),
            DVec3::splat(-10.0),
            DVec3::splat(10.0),
        );
        let limit = Limit {
            maximum: 3.0,
            tolerance: TOLERANCE,
        };
        let h = hollow(&g.to_field(), 3.0, Some(limit)).expect("hollowed");
        let mesh = Surface::of(&h.grid).mesh;
        closed_manifold(&mesh);
        let (n, most) = over(&mesh, 3.0, 3.0 + TOLERANCE);
        assert_eq!(n, 0, "{n} faces over the maximum, the thickest {most}");
        // The cut leaves no knife edge on the inner wall (0.0.34).
        let thinnest = inner_thinnest(&mesh, &g, 1.0);
        assert!(thinnest >= 1.5 - 0.4, "{thinnest}");
        // The outer surface is left as it was.
        let sh = shells(&mesh);
        let outside = sh.iter().find(|s| s.volume > 0.0).expect("the outside");
        assert!((outside.hi.x - 10.0).abs() < 0.2 && (outside.lo.x + 10.0).abs() < 0.2);
    }

    #[test]
    fn a_tolerance_under_half_a_voxel_is_refused() {
        let field = ball(10.0, 0.4).to_field();
        let limit = Limit {
            maximum: 4.0,
            tolerance: 0.1,
        };
        assert_eq!(
            hollow(&field, 2.0, Some(limit)).unwrap_err(),
            Refused::ToleranceTooFine { least: 0.2 }
        );
    }
}
