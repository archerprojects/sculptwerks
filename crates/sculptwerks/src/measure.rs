//! SculptWerks — Distance and Caliper | v0.0.49 | Monday 14 December 2026
//!
//! Two measurement tools, live while sculpting (production notes §2 item 10,
//! §4.2, M11):
//!
//! * **Distance:** the straight-line distance (mm) between two points picked
//!   on the surface.
//! * **Caliper:** the wall thickness at a picked point — a ray cast straight
//!   into the form along the inward surface normal to the next surface
//!   crossing (Overwatch, Monday 14 December 2026).
//!
//! A placed point is anchored to the active object's surface as a triangle
//! and its barycentric shares ([`Anchor`]); [`Measurement::resolve`] works out
//! the world point from the triangle's current corners each time the surface
//! changes, so the readout follows the sculpt. When a stroke changes the
//! topology and the triangle is gone, the anchor re-finds the nearest surface
//! point. Measurements persist on the canvas after the user switches back to
//! a brush.
//!
//! The geometry lives here, away from the canvas's egui code, so it is
//! unit-tested. Nothing is persisted: measurements belong to the live scene.

use werks_geom::DVec3;
use werks_geom::bvh::TriangleBvh;
use werks_geom::closest::closest_on_triangle;

/// A caliper ray starts this far inside the surface, mm, so the entry
/// triangle is not read as the far wall.
const SKIN: f64 = 1e-3;
/// The reach of the re-anchor's nearest-point search, mm (effectively any).
const REANCHOR_REACH: f64 = 1e12;

/// The two measurement tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureKind {
    /// The straight line between two surface points.
    Distance,
    /// The wall thickness at a surface point.
    Caliper,
}

impl MeasureKind {
    /// Both tools, in the panel's order.
    pub const ALL: [MeasureKind; 2] = [Self::Distance, Self::Caliper];

    /// The tool's name, as on its button.
    pub fn name(self) -> &'static str {
        match self {
            Self::Distance => "Distance",
            Self::Caliper => "Caliper",
        }
    }

    /// The tool of a button's name.
    pub fn of(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// The hint for the bottom line; `pending` is set while a Distance
    /// measurement waits for its second point.
    pub fn hint(self, pending: bool) -> &'static str {
        match self {
            Self::Distance if pending => {
                "Click The Second Point · Esc Clears · The Distance Stays While You Sculpt"
            }
            Self::Distance => {
                "Click Two Points On The Surface To Measure The Distance · Esc Clears"
            }
            Self::Caliper => {
                "Click A Point On The Surface For Its Wall Thickness · The Reading Stays While You Sculpt"
            }
        }
    }
}

/// Triangle `t`'s three corners, mm.
fn corners(positions: &[[f32; 3]], triangles: &[u32], t: u32) -> [DVec3; 3] {
    let k = t as usize * 3;
    let p = |i: usize| {
        let q = positions[triangles[i] as usize];
        DVec3::new(f64::from(q[0]), f64::from(q[1]), f64::from(q[2]))
    };
    [p(k), p(k + 1), p(k + 2)]
}

/// Triangle `t`'s outward unit normal (its winding is anticlockwise seen
/// from outside, so the cross product faces out).
fn triangle_normal(positions: &[[f32; 3]], triangles: &[u32], t: u32) -> Option<DVec3> {
    let [a, b, c] = corners(positions, triangles, t);
    (b - a).cross(c - a).try_normalize()
}

/// A point held on the surface: the triangle it lies on, its barycentric
/// shares of the triangle's three corners, and the last world point it
/// resolved to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    triangle: u32,
    shares: [f64; 3],
    world: DVec3,
}

impl Anchor {
    /// An anchor at `point`, which lies on triangle `tri` of the mesh.
    pub fn new(point: DVec3, tri: u32, positions: &[[f32; 3]], triangles: &[u32]) -> Self {
        let [a, b, c] = corners(positions, triangles, tri);
        let (_, shares) = closest_on_triangle(point, a, b, c);
        Self {
            triangle: tri,
            shares,
            world: point,
        }
    }

    /// Where the anchor is now, mm.
    pub fn world(self) -> DVec3 {
        self.world
    }

    /// Follows the surface: the triangle's current corners weighted by the
    /// shares, or — when the triangle is gone (the topology changed) — the
    /// nearest point of the mesh to where it last was.
    pub fn resolve(&mut self, positions: &[[f32; 3]], triangles: &[u32], bvh: &TriangleBvh) {
        let count = (triangles.len() / 3) as u32;
        if self.triangle < count {
            let [a, b, c] = corners(positions, triangles, self.triangle);
            self.world = a * self.shares[0] + b * self.shares[1] + c * self.shares[2];
        } else if let Some(near) = bvh.nearest(positions, triangles, self.world, REANCHOR_REACH) {
            self.triangle = near.triangle;
            self.shares = near.shares;
            self.world = near.point;
        }
    }
}

/// A measurement in place: its two anchors (Caliper uses only the first) and,
/// after [`Self::resolve`], the jaws to draw and the value in mm.
#[derive(Debug, Clone)]
pub struct Measurement {
    kind: MeasureKind,
    a: Anchor,
    b: Option<Anchor>,
    /// The points to join with a line: the two ends for Distance, the entry
    /// and far wall for Caliper.
    jaws: Vec<DVec3>,
    /// The reading, mm; `None` when a Caliper found no far wall.
    value: Option<f64>,
}

impl Measurement {
    /// A Distance between two anchored points.
    pub fn distance(a: Anchor, b: Anchor) -> Self {
        Self {
            kind: MeasureKind::Distance,
            a,
            b: Some(b),
            jaws: vec![a.world, b.world],
            value: Some((a.world - b.world).length()),
        }
    }

    /// A Caliper at one anchored point (its far wall is found on resolve).
    pub fn caliper(a: Anchor) -> Self {
        Self {
            kind: MeasureKind::Caliper,
            a,
            b: None,
            jaws: vec![a.world],
            value: None,
        }
    }

    /// The tool that made it.
    pub fn kind(&self) -> MeasureKind {
        self.kind
    }

    /// The reading, mm; `None` for a Caliper with no far wall.
    pub fn value(&self) -> Option<f64> {
        self.value
    }

    /// The points to join with a line, world mm.
    pub fn jaws(&self) -> &[DVec3] {
        &self.jaws
    }

    /// Where the reading's label sits, world mm (the jaws' middle).
    pub fn label_at(&self) -> DVec3 {
        match self.jaws.as_slice() {
            [p, .., q] => (*p + *q) * 0.5,
            [p] => *p,
            _ => self.a.world,
        }
    }

    /// Follows the surface after it has changed: the anchors re-resolve and
    /// the jaws and value are worked out again.
    pub fn resolve(&mut self, positions: &[[f32; 3]], triangles: &[u32], bvh: &TriangleBvh) {
        self.a.resolve(positions, triangles, bvh);
        match self.kind {
            MeasureKind::Distance => {
                if let Some(b) = &mut self.b {
                    b.resolve(positions, triangles, bvh);
                    self.jaws = vec![self.a.world, b.world];
                    self.value = Some((self.a.world - b.world).length());
                }
            }
            MeasureKind::Caliper => match wall_thickness(self.a, positions, triangles, bvh) {
                Some((far, thickness)) => {
                    self.jaws = vec![self.a.world, far];
                    self.value = Some(thickness);
                }
                None => {
                    self.jaws = vec![self.a.world];
                    self.value = None;
                }
            },
        }
    }
}

/// From the anchored point, a ray straight into the form along the inward
/// surface normal: the far wall it meets and the thickness between, mm.
/// `None` when the normal is degenerate or no far wall is found.
fn wall_thickness(
    anchor: Anchor,
    positions: &[[f32; 3]],
    triangles: &[u32],
    bvh: &TriangleBvh,
) -> Option<(DVec3, f64)> {
    let count = (triangles.len() / 3) as u32;
    if anchor.triangle >= count {
        return None;
    }
    let inward = -triangle_normal(positions, triangles, anchor.triangle)?;
    let origin = anchor.world + inward * SKIN;
    // The nearest crossing in front of the ray past the skin is the far wall.
    let d = bvh
        .ray_hits(positions, triangles, origin, inward)
        .into_iter()
        .map(|(d, _)| d)
        .filter(|&d| d > SKIN * 0.5)
        .fold(f64::INFINITY, f64::min);
    if d.is_finite() {
        let far = origin + inward * d;
        Some((far, (far - anchor.world).length()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An axis-aligned box from `lo` to `hi`, faces out.
    fn boxed(lo: [f32; 3], hi: [f32; 3]) -> (Vec<[f32; 3]>, Vec<u32>) {
        let v = vec![
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ];
        // Six faces, each two triangles, wound anticlockwise seen from
        // outside.
        let quads = [
            [0, 3, 2, 1], // bottom (−Z), out is −Z
            [4, 5, 6, 7], // top (+Z)
            [0, 1, 5, 4], // −Y
            [2, 3, 7, 6], // +Y
            [1, 2, 6, 5], // +X
            [0, 4, 7, 3], // −X
        ];
        let mut t = Vec::new();
        for q in quads {
            t.extend_from_slice(&[q[0], q[1], q[2], q[0], q[2], q[3]]);
        }
        (v, t)
    }

    #[test]
    fn names_and_lookup() {
        for k in MeasureKind::ALL {
            assert_eq!(MeasureKind::of(k.name()), Some(k));
        }
        assert_eq!(MeasureKind::of("Nope"), None);
    }

    #[test]
    fn an_anchor_follows_its_triangle_and_re_anchors_when_it_is_gone() {
        // One triangle in the z = 0 plane.
        let mut pos = vec![[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]];
        let tris = vec![0u32, 1, 2];
        let bvh = TriangleBvh::build(&pos, &tris);
        let mut a = Anchor::new(DVec3::new(1.0, 1.0, 0.0), 0, &pos, &tris);
        // Lift the triangle by 2 in z: the anchor follows exactly.
        for p in &mut pos {
            p[2] += 2.0;
        }
        let bvh2 = TriangleBvh::build(&pos, &tris);
        a.resolve(&pos, &tris, &bvh2);
        assert!((a.world() - DVec3::new(1.0, 1.0, 2.0)).length() < 1e-9);
        // The triangle vanishes (empty mesh): the anchor re-finds the nearest
        // point of a mesh offset in z, so z snaps to the new surface.
        let shifted: Vec<[f32; 3]> = pos.iter().map(|p| [p[0], p[1], p[2] + 5.0]).collect();
        let bvh3 = TriangleBvh::build(&shifted, &tris);
        let mut gone = Anchor { triangle: 99, ..a };
        gone.resolve(&shifted, &tris, &bvh3);
        assert!((gone.world().z - 7.0).abs() < 1e-6, "{:?}", gone.world());
        // keep `bvh` used
        let _ = bvh;
    }

    #[test]
    fn distance_measures_the_straight_line() {
        let (pos, tris) = boxed([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        let bvh = TriangleBvh::build(&pos, &tris);
        // Two points on the top face (z = 10), 6-8-10 apart.
        let a = place(DVec3::new(1.0, 1.0, 10.0), &pos, &tris, &bvh);
        let b = place(DVec3::new(7.0, 9.0, 10.0), &pos, &tris, &bvh);
        let mut m = Measurement::distance(a, b);
        m.resolve(&pos, &tris, &bvh);
        assert!((m.value().unwrap() - 10.0).abs() < 1e-6, "{:?}", m.value());
        assert_eq!(m.jaws().len(), 2);
    }

    #[test]
    fn caliper_reads_the_wall_thickness_and_reports_a_missing_wall() {
        let (pos, tris) = boxed([0.0, 0.0, 0.0], [10.0, 10.0, 3.0]);
        let bvh = TriangleBvh::build(&pos, &tris);
        // On the top face (+Z, z = 3): inward is −Z, the far wall is z = 0.
        let a = place(DVec3::new(4.0, 2.0, 3.0), &pos, &tris, &bvh);
        let mut m = Measurement::caliper(a);
        m.resolve(&pos, &tris, &bvh);
        assert!((m.value().unwrap() - 3.0).abs() < 1e-3, "{:?}", m.value());
        assert_eq!(m.jaws().len(), 2);

        // A lone outward triangle has no far wall.
        let open_pos = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let open_tris = vec![0u32, 1, 2];
        let obvh = TriangleBvh::build(&open_pos, &open_tris);
        let oa = Anchor::new(DVec3::new(0.2, 0.2, 0.0), 0, &open_pos, &open_tris);
        let mut om = Measurement::caliper(oa);
        om.resolve(&open_pos, &open_tris, &obvh);
        assert_eq!(om.value(), None);
        assert_eq!(om.jaws().len(), 1);
    }

    /// An anchor at the nearest surface point to `p`, on the triangle that
    /// point lies on — as a ray-cast placement gives it.
    fn place(p: DVec3, pos: &[[f32; 3]], tris: &[u32], bvh: &TriangleBvh) -> Anchor {
        let n = bvh.nearest(pos, tris, p, 1.0).expect("a surface point");
        Anchor::new(n.point, n.triangle, pos, tris)
    }
}
