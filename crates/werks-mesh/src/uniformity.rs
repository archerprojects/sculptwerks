//! SculptWerks — the Uniformity Check | v0.0.29 | Tuesday 24 November 2026
//!
//! The check of production notes §4.7: a part designed out of differential
//! shrinkage, against its material profile (`profile.rs`). Each limit the
//! profile leaves blank is not checked. Thickness is the suite's one
//! measurement (`thickness.rs`, local thickness by inscribed balls).
//!
//! * **Too Thick:** faces whose wall is over the Maximum Wall.
//! * **Too Thin:** under the Minimum Wall.
//! * **Abrupt:** where the wall changes faster than the Maximum Grading
//!   Rate: from a place, to each place within its own wall's thickness of
//!   it (and at least half that away, so the measure's own grain does not
//!   count), the change over the thinner wall, % per mm of distance.
//! * **Uneven:** within a place's own wall's thickness of it, the thickest
//!   wall over the thinnest by more than the Maximum Thickness Variation, %
//!   of the thinner.
//!
//!   Both compare cells about a 150th of the part across (or the
//!   measure's spacing, if finer is not needed), each its points' mean
//!   thickness, so the work follows the surface's area, not its points.
//! * **Tight Corners:** the same ball measurement from outside the part (its
//!   faces turned round): an internal corner, or a gap outside, whose ball is
//!   smaller than the Minimum Internal Corner Radius (Overwatch, Tuesday 24
//!   November 2026: flagged in the check, nothing changed). Each sample
//!   keeps its own tangent ball (no lift), so the band within the radius
//!   of a sharp corner is what is flagged; no ball starts past twice the
//!   radius, so the work stays small.
//!
//! A point's findings mark every face round it. Each finding gives its faces
//! and their share of the surface, to select.

use crate::profile::Profile;
use crate::raw::RawMesh;
use crate::thickness::{Values, thickness};
use werks_geom::DVec3;

/// What the check finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finding {
    /// Over the Maximum Wall.
    TooThick,
    /// Under the Minimum Wall.
    TooThin,
    /// Changing faster than the Maximum Grading Rate.
    Abrupt,
    /// Varying more than the Maximum Thickness Variation.
    Uneven,
    /// Internal corners tighter than the Minimum Internal Corner Radius.
    TightCorner,
}

impl Finding {
    /// Every finding, in the order shown.
    pub const ALL: [Finding; 5] = [
        Finding::TooThick,
        Finding::TooThin,
        Finding::Abrupt,
        Finding::Uneven,
        Finding::TightCorner,
    ];

    /// Its name on screen.
    pub fn name(self) -> &'static str {
        match self {
            Finding::TooThick => "Too Thick",
            Finding::TooThin => "Too Thin",
            Finding::Abrupt => "Abrupt",
            Finding::Uneven => "Uneven",
            Finding::TightCorner => "Tight Corners",
        }
    }

    /// The profile's limit it checks, if set.
    pub fn limit(self, p: &Profile) -> Option<f64> {
        match self {
            Finding::TooThick => p.max_wall_mm,
            Finding::TooThin => p.min_wall_mm,
            Finding::Abrupt => p.max_grading_rate_pct_per_mm,
            Finding::Uneven => p.max_thickness_variation_pct,
            Finding::TightCorner => p.min_corner_radius_mm,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// The check's result.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Each finding's faces (raw numbering), or `None` if its limit is
    /// blank.
    pub faces: [Option<Vec<u32>>; 5],
    /// Each finding's share of the surface's area, 0–1.
    pub share: [f64; 5],
}

impl Report {
    /// A finding's faces, if it was checked.
    pub fn faces_of(&self, f: Finding) -> Option<&[u32]> {
        self.faces[f.index()].as_deref()
    }

    /// A finding's share of the surface.
    pub fn share_of(&self, f: Finding) -> f64 {
        self.share[f.index()]
    }
}

fn pos(mesh: &RawMesh, v: u32) -> DVec3 {
    DVec3::from(mesh.positions()[v as usize].map(f64::from))
}

fn face_area(mesh: &RawMesh, f: usize) -> f64 {
    let c = mesh.face(f);
    (1..c.len() - 1)
        .map(|i| {
            let (a, b, d) = (pos(mesh, c[0]), pos(mesh, c[i]), pos(mesh, c[i + 1]));
            (b - a).cross(d - a).length() / 2.0
        })
        .sum()
}

/// Checks `mesh` against profile `p`; `None` when every limit is blank.
pub fn check(mesh: &RawMesh, p: &Profile) -> Option<Report> {
    if Finding::ALL.iter().all(|f| f.limit(p).is_none()) {
        return None;
    }
    let mut report = Report::default();
    let live: Vec<usize> = (0..mesh.face_count())
        .filter(|&f| mesh.is_live(f))
        .collect();
    let area: Vec<f64> = (0..mesh.face_count())
        .map(|f| {
            if mesh.is_live(f) {
                face_area(mesh, f)
            } else {
                0.0
            }
        })
        .collect();
    let total: f64 = area.iter().sum::<f64>().max(1e-12);
    let mut put = |f: Finding, faces: Vec<u32>| {
        report.share[f.index()] = faces.iter().map(|&k| area[k as usize]).sum::<f64>() / total;
        report.faces[f.index()] = Some(faces);
    };

    let walls = [
        Finding::TooThick,
        Finding::TooThin,
        Finding::Abrupt,
        Finding::Uneven,
    ];
    if walls.iter().any(|f| f.limit(p).is_some()) {
        let mut values = Values::for_walls(mesh, p.min_wall_mm.unwrap_or(0.0), p.max_wall_mm);
        // With no Minimum Wall to read finely against, a 150th of the part
        // is fine enough for the check (a 400th is the measure's own).
        if p.min_wall_mm.is_none() {
            let size = mesh.bounds().map_or(1.0, |(lo, hi)| {
                (DVec3::from(hi.map(f64::from)) - DVec3::from(lo.map(f64::from))).length()
            });
            values.spacing = values.spacing.max(size / 150.0);
        }
        let t = thickness(mesh, &values);
        if let Some(most) = p.max_wall_mm {
            put(Finding::TooThick, t.thick_faces(most));
        }
        if let Some(least) = p.min_wall_mm {
            put(Finding::TooThin, t.thin_faces(least));
        }
        let rate = p.max_grading_rate_pct_per_mm;
        let variation = p.max_thickness_variation_pct;
        if rate.is_some() || variation.is_some() {
            let size = mesh.bounds().map_or(1.0, |(lo, hi)| {
                (DVec3::from(hi.map(f64::from)) - DVec3::from(lo.map(f64::from))).length()
            });
            let (abrupt, uneven) = neighbourhoods(
                mesh,
                &t.points,
                values.spacing.max(size / 150.0),
                rate,
                variation,
            );
            let faces_of = |flag: &[bool]| -> Vec<u32> {
                live.iter()
                    .filter(|&&f| mesh.face(f).iter().any(|&v| flag[v as usize]))
                    .map(|&f| f as u32)
                    .collect()
            };
            if rate.is_some() {
                put(Finding::Abrupt, faces_of(&abrupt));
            }
            if variation.is_some() {
                put(Finding::Uneven, faces_of(&uneven));
            }
        }
    }

    if let Some(radius) = p.min_corner_radius_mm {
        // From outside: at each sample the largest ball outside the part
        // tangent there, its own (no lift), so a sample reads its distance
        // into a corner (a larger ball beside it would otherwise claim it,
        // as it rightly does for a wall). Only whether it is under the
        // radius counts, so no ball starts bigger than twice it.
        use crate::thickness::{ball, parallel, samples};
        let points = mesh.positions();
        let tris = mesh.triangles();
        let tri_face = crate::selection::triangle_faces(mesh);
        let bvh = werks_geom::bvh::TriangleBvh::build(points, &tris);
        let all = samples(points, &tris, (radius / 2.0).max(1e-3));
        let tight_at = parallel(all.len(), |i| {
            let s = &all[i];
            ball(points, &tris, &bvh, s.at, s.normal, 2.0 * radius) < radius
        });
        let mut tight = vec![false; mesh.face_count()];
        for (s, &t) in all.iter().zip(&tight_at) {
            if t {
                tight[tri_face[s.triangle as usize] as usize] = true;
            }
        }
        put(
            Finding::TightCorner,
            (0..tight.len())
                .filter(|&f| tight[f])
                .map(|f| f as u32)
                .collect(),
        );
    }
    Some(report)
}

/// Each point's Abrupt and Uneven flags from the points' thickness,
/// compared cell to cell: the points are gathered into cells `cell` mm
/// across, each cell its points' mean thickness at their mean place, so the
/// work follows the surface's area at the check's grain, not its points.
fn neighbourhoods(
    mesh: &RawMesh,
    t: &[f64],
    cell: f64,
    rate: Option<f64>,
    variation: Option<f64>,
) -> (Vec<bool>, Vec<bool>) {
    use std::collections::HashMap;
    let key = |q: DVec3| {
        let k = (q / cell).floor();
        (k.x as i64, k.y as i64, k.z as i64)
    };
    // Each occupied cell: its place and thickness, summed.
    let mut index: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut sums: Vec<(DVec3, f64, f64)> = Vec::new();
    let mut of_point = vec![usize::MAX; mesh.vertex_count()];
    for (v, &tv) in t.iter().enumerate() {
        if tv.is_nan() || tv <= 0.0 {
            continue;
        }
        let q = pos(mesh, v as u32);
        let c = *index.entry(key(q)).or_insert_with(|| {
            sums.push((DVec3::ZERO, 0.0, 0.0));
            sums.len() - 1
        });
        sums[c].0 += q;
        sums[c].1 += tv;
        sums[c].2 += 1.0;
        of_point[v] = c;
    }
    let cells: Vec<(DVec3, f64)> = sums.iter().map(|&(q, tv, n)| (q / n, tv / n)).collect();
    let keys: Vec<(i64, i64, i64)> = cells.iter().map(|c| key(c.0)).collect();
    let flags = crate::thickness::parallel(cells.len(), |c| {
        let (p, tv) = cells[c];
        // Within its own wall's thickness, and at least a cell.
        let reach = tv.max(cell);
        let span = (reach / cell).ceil() as i64;
        let (x, y, z) = keys[c];
        let (mut lo, mut hi, mut steepest) = (tv, tv, 0.0f64);
        for dx in -span..=span {
            for dy in -span..=span {
                for dz in -span..=span {
                    let Some(&o) = index.get(&(x + dx, y + dy, z + dz)) else {
                        continue;
                    };
                    let (q, tw) = cells[o];
                    let d = (q - p).length();
                    if o == c || d > reach {
                        continue;
                    }
                    lo = lo.min(tw);
                    hi = hi.max(tw);
                    if d >= reach / 2.0 {
                        steepest = steepest.max((tw - tv).abs() / tw.min(tv) * 100.0 / d);
                    }
                }
            }
        }
        (
            rate.is_some_and(|m| steepest > m),
            variation.is_some_and(|m| (hi - lo) / lo * 100.0 > m),
        )
    });
    of_point
        .iter()
        .map(|&c| {
            if c == usize::MAX {
                (false, false)
            } else {
                flags[c]
            }
        })
        .unzip()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box from `lo` to `hi`, each side cut `k` × `k` into quads, facing
    /// out.
    fn add_box(m: &mut RawMesh, lo: [f32; 3], hi: [f32; 3], k: usize) {
        let lo = DVec3::from(lo.map(f64::from));
        let hi = DVec3::from(hi.map(f64::from));
        // Each side: an origin corner and two edges, outward by u × v.
        let sides = [
            (0, 1, 2, false),
            (0, 1, 2, true),
            (1, 2, 0, false),
            (1, 2, 0, true),
            (2, 0, 1, false),
            (2, 0, 1, true),
        ];
        let mut points = std::collections::HashMap::new();
        let mut at = |m: &mut RawMesh, q: DVec3| {
            let key = (q * 1e4).round();
            let key = (key.x as i64, key.y as i64, key.z as i64);
            *points
                .entry(key)
                .or_insert_with(|| m.add_vertex([q.x as f32, q.y as f32, q.z as f32]))
        };
        for (a, b, c, high) in sides {
            let mut corner = lo;
            if high {
                corner[c] = hi[c];
            }
            let span = hi - lo;
            let grid = |i: usize, j: usize| {
                let mut q = corner;
                q[a] += span[a] * i as f64 / k as f64;
                q[b] += span[b] * j as f64 / k as f64;
                q
            };
            for i in 0..k {
                for j in 0..k {
                    let mut f = vec![
                        at(m, grid(i, j)),
                        at(m, grid(i + 1, j)),
                        at(m, grid(i + 1, j + 1)),
                        at(m, grid(i, j + 1)),
                    ];
                    if !high {
                        f.reverse();
                    }
                    m.add_face(&f);
                }
            }
        }
    }

    fn profile() -> Profile {
        Profile::blank("Test")
    }

    #[test]
    fn a_blank_profile_checks_nothing() {
        let mut m = RawMesh::new("b");
        add_box(&mut m, [0.0; 3], [10.0, 10.0, 2.0], 4);
        assert!(check(&m, &profile()).is_none());
    }

    #[test]
    fn walls_over_and_under_the_limits() {
        let mut m = RawMesh::new("plate");
        add_box(&mut m, [0.0; 3], [30.0, 30.0, 4.0], 8);
        let mut p = profile();
        p.max_wall_mm = Some(3.0);
        let r = check(&m, &p).unwrap();
        assert!(r.share_of(Finding::TooThick) > 0.95, "{:?}", r.share);
        assert!(r.faces_of(Finding::TooThin).is_none());
        p.max_wall_mm = Some(5.0);
        p.min_wall_mm = Some(4.5);
        let r = check(&m, &p).unwrap();
        assert_eq!(r.share_of(Finding::TooThick), 0.0);
        assert!(r.share_of(Finding::TooThin) > 0.95);
    }

    #[test]
    fn a_step_is_abrupt_and_uneven_and_a_plate_is_not() {
        let mut p = profile();
        p.max_grading_rate_pct_per_mm = Some(20.0);
        p.max_thickness_variation_pct = Some(50.0);
        let mut plate = RawMesh::new("plate");
        add_box(&mut plate, [0.0; 3], [40.0, 20.0, 2.0], 20);
        let r = check(&plate, &p).unwrap();
        assert!(r.share_of(Finding::Abrupt) < 0.02, "{:?}", r.share);
        assert!(r.share_of(Finding::Uneven) < 0.02, "{:?}", r.share);
        // A 2 mm plate with a 6 mm block standing on half of it: one solid,
        // two walls meeting in a step.
        let mut step = RawMesh::new("step");
        add_box(&mut step, [0.0; 3], [20.0, 20.0, 2.0], 20);
        add_box(&mut step, [20.0, 0.0, 0.0], [40.0, 20.0, 6.0], 20);
        // The two touching sides inside are removed, joined as one part.
        let inside: Vec<usize> = (0..step.face_count())
            .filter(|&f| {
                step.face(f)
                    .iter()
                    .all(|&v| step.positions()[v as usize][0] == 20.0)
            })
            .collect();
        for f in inside {
            step.set_removed(f, true);
        }
        let r = check(&step, &p).unwrap();
        assert!(r.share_of(Finding::Abrupt) > 0.01, "{:?}", r.share);
        assert!(r.share_of(Finding::Uneven) > 0.01, "{:?}", r.share);
    }

    #[test]
    fn a_sharp_inside_corner_is_tight() {
        // An L: two 4 mm blocks meeting at a square inside corner.
        let mut l = RawMesh::new("l");
        add_box(&mut l, [0.0; 3], [20.0, 4.0, 20.0], 10);
        add_box(&mut l, [0.0, 4.0, 0.0], [20.0, 20.0, 4.0], 10);
        let inside: Vec<usize> = (0..l.face_count())
            .filter(|&f| {
                l.face(f).iter().all(|&v| {
                    let q = l.positions()[v as usize];
                    q[1] == 4.0 && q[2] <= 4.0
                })
            })
            .collect();
        for f in inside {
            l.set_removed(f, true);
        }
        let mut p = profile();
        p.min_corner_radius_mm = Some(1.0);
        let r = check(&l, &p).unwrap();
        let tight = r.faces_of(Finding::TightCorner).unwrap();
        assert!(!tight.is_empty());
        // Every face called tight touches the inside corner's line
        // (y = 4, z = 4).
        for &f in tight {
            let near = l.face(f as usize).iter().any(|&v| {
                let q = l.positions()[v as usize];
                (q[1] - 4.0).abs() < 2.5 && (q[2] - 4.0).abs() < 2.5
            });
            assert!(near, "face {f}");
        }
        // A plain box has no inside corner.
        let mut b = RawMesh::new("b");
        add_box(&mut b, [0.0; 3], [10.0; 3], 5);
        assert!(
            check(&b, &p)
                .unwrap()
                .faces_of(Finding::TightCorner)
                .unwrap()
                .is_empty()
        );
    }
}
