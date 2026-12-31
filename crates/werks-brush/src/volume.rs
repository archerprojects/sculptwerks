//! SculptWerks — the volume brushes | v0.0.16 | Monday 16 November 2026
//!
//! Brushes on a volume object's field (production notes §4.1, §4.2; the
//! tools as Overwatch defined them, Sunday 15 November 2026). A stroke runs
//! as the surface brushes' do (`engine.rs`): the pen's samples through the
//! stabilizer, dabs laid at the brush's spacing, each dab's radius and
//! strength by the pressure, and each dab applied at every mirrored and
//! turned copy of its place (`symmetry.rs`). What differs is what a dab
//! does:
//!
//! * **It finds the surface by the field**, a ray traced through the grid
//!   (`werks_volume::grid::Grid::ray`);
//!   the area's normal and centre are the field's direction and the
//!   surface's middle within the radius. With Accumulate off (the default,
//!   as the surface brushes') both are found in the field as it was when
//!   the stroke began, the bricks it changed read as they stood
//!   (`werks_volume::grid::Grid::ray_over`), so going over a place again in
//!   one stroke does not stack the shape on itself; on, in the field as it
//!   is under each dab.
//! * **It edits the field**, a shape joined to it by the smooth union (or
//!   cut from it by the smooth subtraction) over the blend radius, so every
//!   addition is rounded in, with no faces stretched: the surface is worked
//!   out again round the bricks the edit changed
//!   (`werks_volume::extract::Surface::update`), closed and manifold.
//!
//! The brushes:
//!
//! * **Build** — a rounded bead along the stroke: a capsule from the last
//!   dab to this one, half the radius thick, sunk into the surface by one
//!   less twice the strength. Ctrl digs it in instead.
//! * **Muddy** — Build in rough, flattened daubs: a flattened ellipsoid per
//!   dab lying on the surface, turned at random about the normal, its
//!   surface roughened by value noise. Ctrl digs.
//! * **Voxel Clay** — a slab within the brush: a disc of the radius from
//!   under the area's plane up to a quarter of the radius, by the strength,
//!   above it, so it fills toward the plane and builds as it goes.
//! * **Volume Fill** — only what lies below the area's plane, within the
//!   brush, filled toward it by the strength and falloff: hollows fill and
//!   nothing rises above the plane.
//! * **Extrude** — the field pushed outward along the area normal by up to
//!   a tenth of the radius each dab, by the strength and falloff.
//! * **Spikes** — a cone per dab along the normal, its base half the radius
//!   wide and its height twice the radius by the strength. Ctrl cuts it in.
//! * **Snake** — a tube pulled out along the pointer's move across the
//!   plane facing the camera, from where the stroke began; it tapers by the
//!   strength. Ctrl cuts a channel.
//!
//! Each stroke keeps every brick it changed as it was before its first
//! change, and [`VolumeStroke::finish`] gives them with how they became: one
//! undo step ([`werks_volume::grid::BrickEdit`]).

use std::collections::HashMap;

use werks_geom::{DMat3, DQuat, DVec3};
use werks_input::Sample;
use werks_input::spacing::{Dab, Spacer};
use werks_input::stabilizer::Stabilizer;
use werks_volume::extract::Surface;
use werks_volume::grid::{
    BrickEdit, BrickKey, BrickState, Grid, Overlay, smooth_subtract, smooth_union,
};

use crate::engine::{StrokeSetup, View, dab_radius, dab_rate, dab_strength, plane_move};
use crate::settings::{BrushKind, BrushSettings, RadiusUnit};

/// A volume stroke under way.
pub struct VolumeStroke {
    kind: BrushKind,
    settings: BrushSettings,
    invert: bool,
    stabilizer: Stabilizer,
    spacer: Spacer,
    transforms: Vec<DMat3>,
    /// Each brick changed, as it was before the stroke.
    before: HashMap<BrickKey, BrickState>,
    order: Vec<BrickKey>,
    /// Where the last dab was and its radius, mm.
    last: Option<(DVec3, f64)>,
    /// Per symmetric place, the last shape's centre and radius (Build's
    /// bead and Snake's tube run on from it).
    prev: Vec<Option<(DVec3, f64)>>,
    /// Snake: the tube's end, at the first place.
    head: Option<DVec3>,
    /// Snake: the tube's radius so far.
    tube: Option<f64>,
    seed: u32,
    dabs: Vec<Dab>,
    applied: usize,
}

impl VolumeStroke {
    /// Starts a stroke of volume brush `kind` at sample `first`, if the
    /// field's surface is under it. `invert` is Ctrl held.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        grid: &mut Grid,
        surface: &mut Surface,
        view: &dyn View,
        kind: BrushKind,
        settings: &BrushSettings,
        invert: bool,
        setup: &StrokeSetup,
        first: Sample,
    ) -> Option<Self> {
        let (o, d) = view.ray(first.x, first.y);
        let hit = grid.ray(o, d)?;
        let px = match settings.unit {
            RadiusUnit::Screen => f64::from(settings.radius_px),
            RadiusUnit::Scene => f64::from(settings.radius_mm) / view.mm_per_pixel(hit).max(1e-12),
        };
        let spacing = (px * f64::from(settings.spacing) / 100.0).max(0.5);
        let transforms = setup.symmetry.transforms();
        let mut stroke = Self {
            kind,
            settings: settings.clone(),
            invert,
            stabilizer: Stabilizer::new(setup.stabilizer),
            spacer: Spacer::new(spacing),
            prev: vec![None; transforms.len()],
            transforms,
            before: HashMap::new(),
            order: Vec::new(),
            last: None,
            head: None,
            tube: None,
            seed: (first.x.to_bits() ^ first.y.to_bits().rotate_left(17)) as u32,
            dabs: Vec::new(),
            applied: 0,
        };
        stroke.stabilizer.start([first.x, first.y]);
        stroke.push(grid, surface, view, first);
        Some(stroke)
    }

    /// The brush.
    pub fn kind(&self) -> BrushKind {
        self.kind
    }

    /// Where the last dab was and its radius, mm.
    pub fn last(&self) -> Option<(DVec3, f64)> {
        self.last
    }

    /// Dabs applied so far.
    pub fn applied(&self) -> usize {
        self.applied
    }

    /// Takes sample `s` (pressure calibrated and curved).
    pub fn push(&mut self, grid: &mut Grid, surface: &mut Surface, view: &dyn View, s: Sample) {
        let steady = self.stabilizer.follow([s.x, s.y]);
        let mut s = s;
        s.x = steady[0];
        s.y = steady[1];
        let mut dabs = std::mem::take(&mut self.dabs);
        dabs.clear();
        self.spacer.push(s, &mut dabs);
        for d in &dabs {
            self.dab(grid, surface, view, d);
        }
        self.dabs = dabs;
    }

    /// The stroke's end: its undo step, every brick it changed as it was and
    /// as it became.
    pub fn finish(self, grid: &Grid) -> BrickEdit {
        let mut before = self.before;
        BrickEdit {
            bricks: self
                .order
                .into_iter()
                .filter_map(|b| before.remove(&b).map(|was| (b, was, grid.snapshot(b))))
                .collect(),
        }
    }

    /// One dab.
    fn dab(&mut self, grid: &mut Grid, surface: &mut Surface, view: &dyn View, d: &Dab) {
        // Where: the surface under the pointer, or for Snake once begun the
        // pointer's move across the plane facing the camera.
        let at = match (self.kind, self.head) {
            (BrushKind::Snake, Some(head)) => match plane_move(view, head, d.x, d.y) {
                Some(m) => head + m,
                None => return,
            },
            _ => {
                let (o, dir) = view.ray(d.x, d.y);
                let over = (!self.settings.accumulate).then_some(&self.before);
                match grid.ray_over(o, dir, over) {
                    Some(h) => h,
                    None => return,
                }
            }
        };
        let radius = dab_radius(&self.settings, view, at, d.pressure);
        let strength = dab_strength(&self.settings, d.pressure);
        self.last = Some((at, radius));
        if radius <= 0.0 || (strength <= 0.0 && self.kind != BrushKind::Snake) {
            return;
        }
        let first_snake = self.kind == BrushKind::Snake && self.head.is_none();
        let mut changed: Vec<BrickKey> = Vec::new();
        for place in 0..self.transforms.len() {
            let t = self.transforms[place];
            let c = t * at;
            let over = (!self.settings.accumulate).then_some(&self.before);
            let found = area(grid, c, radius, over);
            let edits = self.place(grid, place, c, radius, strength, first_snake, found);
            for (b, vals, slot) in edits {
                if let std::collections::hash_map::Entry::Vacant(e) = self.before.entry(b) {
                    e.insert((vals, slot));
                    self.order.push(b);
                }
                changed.push(b);
            }
        }
        if self.kind == BrushKind::Snake {
            self.head = Some(at);
        }
        changed.sort_unstable();
        changed.dedup();
        if !changed.is_empty() {
            surface.update(grid, &changed);
        }
        self.applied += 1;
    }

    /// The dab at one symmetric place `c`, the area there `found` (normal,
    /// centre): its edit of the field.
    #[allow(clippy::too_many_arguments)]
    fn place(
        &mut self,
        grid: &mut Grid,
        place: usize,
        c: DVec3,
        r: f64,
        strength: f64,
        first_snake: bool,
        found: (DVec3, DVec3),
    ) -> Vec<werks_volume::grid::Changed> {
        let s = &self.settings;
        let k = (f64::from(s.blend) / 100.0 * r).max(0.0);
        let k32 = k as f32;
        let reach = grid.band() + k;
        let invert = self.invert;
        let join = move |old: f32, shape: f64| {
            if invert {
                smooth_subtract(old, shape as f32, k32)
            } else {
                smooth_union(old, shape as f32, k32)
            }
        };
        let rate = dab_rate(s).min(1.0);
        match self.kind {
            BrushKind::Build => {
                let (n, _) = found;
                let rho = r * 0.5;
                let depth = rho * (2.0 * strength.min(1.0) - 1.0);
                let centre = if invert { c - n * depth } else { c + n * depth };
                let from = self.prev[place].map_or(centre, |(p, _)| p);
                self.prev[place] = Some((centre, rho));
                let (lo, hi) = boxed(&[from, centre], rho + reach);
                grid.apply(lo, hi, |p, old| join(old, capsule(p, from, centre, rho)))
            }
            BrushKind::Muddy => {
                let (n, _) = found;
                let rho = r * 0.6;
                let thin = rho * 0.35;
                let centre = if invert {
                    c - n * thin * (2.0 * strength.min(1.0) - 1.0)
                } else {
                    c + n * thin * (2.0 * strength.min(1.0) - 1.0)
                };
                self.seed = self
                    .seed
                    .wrapping_mul(747_796_405)
                    .wrapping_add(2_891_336_453);
                let seed = self.seed;
                let turn = f64::from(seed % 6283) / 1000.0;
                let x = DQuat::from_axis_angle(n, turn) * n.any_orthonormal_vector();
                let y = n.cross(x);
                let stretch = 1.0 + f64::from((seed >> 13) % 400) / 1000.0;
                let axes = DVec3::new(rho * stretch, rho / stretch, thin);
                let rough = rho * 0.12;
                let freq = 1.0 / (rho * 0.35);
                let (lo, hi) = boxed(&[centre], rho * 1.5 + rough + reach);
                grid.apply(lo, hi, move |p, old| {
                    let q = p - centre;
                    let local = DVec3::new(q.dot(x), q.dot(y), q.dot(n));
                    let e = ellipsoid(local, axes) + rough * (noise(p * freq, seed) - 0.5) * 2.0;
                    join(old, e)
                })
            }
            BrushKind::VoxelClay => {
                let (n, centre) = found;
                let up = centre + n * (strength.min(1.0) * r * 0.25);
                let down = centre - n * (r * 0.3);
                let (lo, hi) = boxed(&[up, down], r + reach);
                grid.apply(lo, hi, |p, old| {
                    smooth_union(old, capped_cylinder(p, down, up, r) as f32, k32)
                })
            }
            BrushKind::VolumeFill => {
                let (n, centre) = found;
                let settings = s.clone();
                let (lo, hi) = boxed(&[centre], r + reach);
                grid.apply(lo, hi, move |p, old| {
                    let d = p.distance(centre);
                    let w = (strength * settings.fade(d / r) * rate).clamp(0.0, 1.0);
                    if w <= 0.0 {
                        return old;
                    }
                    let fill = n.dot(p - centre).max(d - r);
                    let u = smooth_union(old, fill as f32, k32);
                    old + (u - old) * w as f32
                })
            }
            BrushKind::Extrude => {
                let (n, centre) = found;
                let push = strength * r * 0.1 * rate;
                let settings = s.clone();
                let (lo, hi) = boxed(&[centre, centre + n * push], r + reach);
                grid.apply_reading(lo, hi, move |old_grid, p, old| {
                    let w = settings.fade(p.distance(centre) / r);
                    if w <= 0.0 {
                        return old;
                    }
                    old.min(old_grid.sample(p - n * push * w) as f32)
                })
            }
            BrushKind::Spikes => {
                let (n, _) = found;
                let height = 2.0 * r * strength.min(1.0);
                let base_r = r * 0.5;
                let (a, b) = if invert {
                    (c + n * (r * 0.1), c - n * height)
                } else {
                    (c - n * (r * 0.1), c + n * height)
                };
                let tip = r * 0.02;
                let (lo, hi) = boxed(&[a, b], base_r + reach);
                grid.apply(lo, hi, |p, old| {
                    join(old, capped_cone(p, a, b, base_r, tip))
                })
            }
            BrushKind::Snake => {
                let rho = match self.tube {
                    Some(t) if !first_snake => t,
                    _ => r * 0.5,
                };
                let next = (rho * (1.0 - 0.03 * strength.min(1.0))).max(r * 0.02);
                if place + 1 == self.transforms.len() {
                    self.tube = Some(next);
                }
                if first_snake {
                    // The tube starts inside the surface, so it joins.
                    let (n, _) = found;
                    let start = c - n * rho * 0.5;
                    self.prev[place] = Some((start, rho));
                    return Vec::new();
                }
                let Some((from, from_r)) = self.prev[place] else {
                    return Vec::new();
                };
                self.prev[place] = Some((c, next));
                let (lo, hi) = boxed(&[from, c], from_r.max(next) + reach);
                grid.apply(lo, hi, |p, old| {
                    join(old, round_cone(p, from, c, from_r, next))
                })
            }
            _ => Vec::new(),
        }
    }
}

/// The area under a dab at `c`, radius `r`: the field's direction and the
/// surface's middle there, from samples on a lattice through the ball.
/// With `over`, the field with those bricks as they stood.
pub fn area(grid: &Grid, c: DVec3, r: f64, over: Option<&Overlay>) -> (DVec3, DVec3) {
    let step = (r / 6.0).max(grid.voxel);
    let n = (r / step).ceil() as i64;
    let (mut sum_p, mut sum_n, mut count) = (DVec3::ZERO, DVec3::ZERO, 0.0);
    for z in -n..=n {
        for y in -n..=n {
            for x in -n..=n {
                let q = c + DVec3::new(x as f64, y as f64, z as f64) * step;
                if q.distance(c) > r {
                    continue;
                }
                let v = grid.sample_over(q, over);
                if v.abs() > step {
                    continue;
                }
                let g = grid.normal_over(q, over);
                if g == DVec3::ZERO {
                    continue;
                }
                sum_p += q - g * v;
                sum_n += g;
                count += 1.0;
            }
        }
    }
    let normal = sum_n.normalize_or_zero();
    if count == 0.0 || normal == DVec3::ZERO {
        let g = grid.normal_over(c, over);
        return (if g == DVec3::ZERO { DVec3::Z } else { g }, c);
    }
    (normal, sum_p / count)
}

/// The box round `points`, `margin` wider on every side.
fn boxed(points: &[DVec3], margin: f64) -> (DVec3, DVec3) {
    let mut lo = DVec3::splat(f64::INFINITY);
    let mut hi = DVec3::splat(f64::NEG_INFINITY);
    for &p in points {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo - DVec3::splat(margin), hi + DVec3::splat(margin))
}

/// Distance to the capsule from `a` to `b`, radius `r`.
fn capsule(p: DVec3, a: DVec3, b: DVec3, r: f64) -> f64 {
    let ba = b - a;
    let len2 = ba.length_squared();
    let h = if len2 > 0.0 {
        ((p - a).dot(ba) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - ba * h).length() - r
}

/// Nearly the distance to the tube from `a` (radius `ra`) to `b` (radius
/// `rb`), its radius changing evenly along it.
fn round_cone(p: DVec3, a: DVec3, b: DVec3, ra: f64, rb: f64) -> f64 {
    let ba = b - a;
    let len2 = ba.length_squared();
    let h = if len2 > 0.0 {
        ((p - a).dot(ba) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p - a - ba * h).length() - (ra + (rb - ra) * h)
}

/// Nearly the distance to the ellipsoid of semi-axes `axes` at the origin
/// (Quilez's bound).
fn ellipsoid(p: DVec3, axes: DVec3) -> f64 {
    let k0 = (p / axes).length();
    let k1 = (p / (axes * axes)).length();
    if k1 <= 0.0 {
        return -axes.min_element();
    }
    k0 * (k0 - 1.0) / k1
}

/// Distance to the cylinder from `a` to `b`, radius `r`, its ends flat
/// (Quilez's).
fn capped_cylinder(p: DVec3, a: DVec3, b: DVec3, r: f64) -> f64 {
    let ba = b - a;
    let pa = p - a;
    let baba = ba.dot(ba);
    if baba <= 0.0 {
        return pa.length() - r;
    }
    let paba = pa.dot(ba);
    let x = (pa * baba - ba * paba).length() - r * baba;
    let y = (paba - baba * 0.5).abs() - baba * 0.5;
    let (x2, y2) = (x * x, y * y * baba);
    let d = if x.max(y) < 0.0 {
        -x2.min(y2)
    } else {
        (if x > 0.0 { x2 } else { 0.0 }) + (if y > 0.0 { y2 } else { 0.0 })
    };
    d.signum() * d.abs().sqrt() / baba
}

/// Distance to the cone from base `a` (radius `ra`) to `b` (radius `rb`),
/// its ends flat (Quilez's).
fn capped_cone(p: DVec3, a: DVec3, b: DVec3, ra: f64, rb: f64) -> f64 {
    let rba = rb - ra;
    let baba = (b - a).dot(b - a);
    if baba <= 0.0 {
        return (p - a).length() - ra;
    }
    let papa = (p - a).dot(p - a);
    let paba = (p - a).dot(b - a) / baba;
    let x = (papa - paba * paba * baba).max(0.0).sqrt();
    let cax = (x - if paba < 0.5 { ra } else { rb }).max(0.0);
    let cay = (paba - 0.5).abs() - 0.5;
    let k = rba * rba + baba;
    let f = ((rba * (x - ra) + paba * baba) / k).clamp(0.0, 1.0);
    let cbx = x - ra - f * rba;
    let cby = paba - f;
    let s = if cbx < 0.0 && cay < 0.0 { -1.0 } else { 1.0 };
    s * (cax * cax + cay * cay * baba)
        .min(cbx * cbx + cby * cby * baba)
        .sqrt()
}

/// Smooth value noise in 0–1 at `p`, by `seed`.
fn noise(p: DVec3, seed: u32) -> f64 {
    let hash = |x: i64, y: i64, z: i64| {
        let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
            ^ (z as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
            ^ u64::from(seed);
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        (h >> 11) as f64 / (1u64 << 53) as f64
    };
    let f = p.floor();
    let t = p - f;
    let s = t * t * (DVec3::splat(3.0) - t * 2.0);
    let (x, y, z) = (f.x as i64, f.y as i64, f.z as i64);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(hash(x, y, z), hash(x + 1, y, z), s.x);
    let x10 = lerp(hash(x, y + 1, z), hash(x + 1, y + 1, z), s.x);
    let x01 = lerp(hash(x, y, z + 1), hash(x + 1, y, z + 1), s.x);
    let x11 = lerp(hash(x, y + 1, z + 1), hash(x + 1, y + 1, z + 1), s.x);
    lerp(lerp(x00, x10, s.y), lerp(x01, x11, s.y), s.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::symmetry::{Axis, SymmetrySettings};
    use std::collections::HashMap as Map;
    use werks_mesh::raw::RawMesh;

    /// A view straight down the −Z axis, 0.1 mm a pixel, pixel (0, 0) over
    /// the origin, y down the screen toward −Y.
    struct Down;

    impl View for Down {
        fn ray(&self, x: f64, y: f64) -> (DVec3, DVec3) {
            (DVec3::new(x * 0.1, -y * 0.1, 100.0), DVec3::NEG_Z)
        }
        fn mm_per_pixel(&self, _: DVec3) -> f64 {
            0.1
        }
        fn forward(&self) -> DVec3 {
            DVec3::NEG_Z
        }
    }

    /// A ball of radius 8 at the origin, 0.4 mm voxels, and its surface.
    fn ball() -> (Grid, Surface) {
        let mut g = Grid::new(0.4, DVec3::splat(-10.0), DVec3::splat(10.0));
        g.apply(DVec3::splat(-10.0), DVec3::splat(10.0), |p, _| {
            (p.length() - 8.0) as f32
        });
        let s = Surface::of(&g);
        (g, s)
    }

    /// Every edge used once each way and the faces round each point one fan.
    fn closed_manifold(m: &RawMesh) {
        let mut edge: Map<(u32, u32), usize> = Map::new();
        for f in (0..m.face_count()).filter(|&f| m.is_live(f)) {
            let c = m.face(f);
            for i in 0..c.len() {
                *edge.entry((c[i], c[(i + 1) % c.len()])).or_insert(0) += 1;
            }
        }
        assert!(!edge.is_empty());
        for (&(a, b), &n) in &edge {
            assert_eq!(n, 1, "edge {a}–{b} used {n} times one way");
            assert_eq!(edge.get(&(b, a)), Some(&1), "edge {a}–{b} open");
        }
    }

    /// Samples inside, a measure of the volume.
    fn inside(g: &Grid) -> usize {
        let mut n = 0;
        for z in -40..40 {
            for y in -40..40 {
                for x in -40..40 {
                    if g.inside([x, y, z]) {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn settings(kind: BrushKind) -> BrushSettings {
        BrushSettings {
            unit: RadiusUnit::Scene,
            radius_mm: 3.0,
            strength: 1.0,
            ..BrushSettings::for_kind(kind)
        }
    }

    /// A stroke of `kind` across the ball's top, x from −40 px to 40 px.
    fn stroke(
        g: &mut Grid,
        s: &mut Surface,
        kind: BrushKind,
        invert: bool,
        setup: &StrokeSetup,
    ) -> BrickEdit {
        let set = settings(kind);
        let at = |x: f64| Sample::mouse(0, x, 0.0, true);
        let mut st =
            VolumeStroke::start(g, s, &Down, kind, &set, invert, setup, at(-40.0)).expect("on");
        for i in 1..=40 {
            st.push(g, s, &Down, at(-40.0 + f64::from(i) * 2.0));
        }
        assert!(st.applied() > 1);
        st.finish(g)
    }

    #[test]
    fn each_brush_adds_or_takes_away_and_stays_manifold() {
        let setup = StrokeSetup::default();
        for kind in [
            BrushKind::Build,
            BrushKind::Muddy,
            BrushKind::VoxelClay,
            BrushKind::VolumeFill,
            BrushKind::Extrude,
            BrushKind::Spikes,
            BrushKind::Snake,
        ] {
            let (mut g, mut s) = ball();
            let before = inside(&g);
            let edit = stroke(&mut g, &mut s, kind, false, &setup);
            let after = inside(&g);
            assert!(!edit.is_empty(), "{kind:?} changed nothing");
            // Volume Fill on a ball's top fills little: the dome is above its
            // plane; it must not take any away.
            if kind == BrushKind::VolumeFill {
                assert!(after >= before, "{kind:?}: {before} → {after}");
            } else {
                assert!(after > before, "{kind:?}: {before} → {after}");
            }
            closed_manifold(&s.mesh);
            // A stroke along the top does not stack on itself.
            if kind != BrushKind::Snake {
                let (lo, hi) = g.brick_range();
                assert!(hi[2] - lo[2] <= 10, "{kind:?} grew to {lo:?}–{hi:?}");
            }
            // The surface worked out by brick matches one worked out whole.
            assert_eq!(
                s.mesh.live_face_count(),
                Surface::of(&g).mesh.live_face_count(),
                "{kind:?}"
            );
            // Undo puts the field back exactly.
            let keys = edit.undo(&mut g);
            s.update(&g, &keys);
            assert_eq!(inside(&g), before, "{kind:?} undo");
            closed_manifold(&s.mesh);
            let keys = edit.redo(&mut g);
            s.update(&g, &keys);
            assert_eq!(inside(&g), after, "{kind:?} redo");
        }
    }

    #[test]
    fn ctrl_takes_away() {
        let setup = StrokeSetup::default();
        for kind in [BrushKind::Build, BrushKind::Muddy, BrushKind::Spikes] {
            let (mut g, mut s) = ball();
            let before = inside(&g);
            stroke(&mut g, &mut s, kind, true, &setup);
            assert!(inside(&g) < before, "{kind:?}");
            closed_manifold(&s.mesh);
        }
    }

    #[test]
    fn build_is_mirrored_and_turned() {
        let setup = StrokeSetup {
            symmetry: SymmetrySettings {
                mirror: [true, false, false],
                ..SymmetrySettings::default()
            },
            ..StrokeSetup::default()
        };
        let (mut g, mut s) = ball();
        // A stroke on the +x side only, y from −20 to 20 px at x = 40 px.
        let set = settings(BrushKind::Build);
        let at = |y: f64| Sample::mouse(0, 40.0, y, true);
        let mut st = VolumeStroke::start(
            &mut g,
            &mut s,
            &Down,
            BrushKind::Build,
            &set,
            false,
            &setup,
            at(-20.0),
        )
        .expect("on");
        for i in 1..=20 {
            st.push(&mut g, &mut s, &Down, at(-20.0 + f64::from(i) * 2.0));
        }
        st.finish(&g);
        // The bead stands as high at −x as at +x.
        let top = |x: f64| {
            g.ray(DVec3::new(x, 0.0, 100.0), DVec3::NEG_Z)
                .expect("a hit")
                .z
        };
        let plain = (64.0f64 - 16.0).sqrt();
        assert!(top(4.0) > plain + 0.5, "{}", top(4.0));
        assert!(
            (top(4.0) - top(-4.0)).abs() < 0.1,
            "{} {}",
            top(4.0),
            top(-4.0)
        );
        closed_manifold(&s.mesh);
        // Radial 12 about Z: twelve beads round the top.
        let setup = StrokeSetup {
            symmetry: SymmetrySettings {
                radial: true,
                axis: Axis::Z,
                count: 12,
                ..SymmetrySettings::default()
            },
            ..StrokeSetup::default()
        };
        let (mut g, mut s) = ball();
        let edit = stroke(&mut g, &mut s, BrushKind::Spikes, false, &setup);
        assert!(!edit.is_empty());
        closed_manifold(&s.mesh);
    }

    #[test]
    fn pressure_sets_size_and_strength() {
        let setup = StrokeSetup::default();
        let mut grown = Vec::new();
        for pressure in [0.3f32, 1.0] {
            let (mut g, mut s) = ball();
            let before = inside(&g);
            let mut set = settings(BrushKind::Build);
            set.pressure_size = true;
            set.pressure_strength = true;
            let at = |x: f64| {
                let mut s = Sample::mouse(0, x, 0.0, true);
                s.pressure = pressure;
                s
            };
            let mut st = VolumeStroke::start(
                &mut g,
                &mut s,
                &Down,
                BrushKind::Build,
                &set,
                false,
                &setup,
                at(-30.0),
            )
            .expect("on");
            for i in 1..=30 {
                st.push(&mut g, &mut s, &Down, at(-30.0 + f64::from(i) * 2.0));
            }
            grown.push(inside(&g) - before);
        }
        assert!(grown[0] * 3 < grown[1], "{grown:?}");
    }

    #[test]
    fn shapes_measure_their_distance() {
        let (a, b) = (DVec3::ZERO, DVec3::new(0.0, 0.0, 4.0));
        assert!((capsule(DVec3::new(3.0, 0.0, 2.0), a, b, 1.0) - 2.0).abs() < 1e-9);
        assert!((capped_cylinder(DVec3::new(3.0, 0.0, 2.0), a, b, 1.0) - 2.0).abs() < 1e-9);
        assert!((capped_cylinder(DVec3::new(0.0, 0.0, 6.0), a, b, 1.0) - 2.0).abs() < 1e-9);
        assert!(capped_cone(DVec3::new(0.0, 0.0, 1.0), a, b, 2.0, 0.0) < 0.0);
        assert!(capped_cone(DVec3::new(0.0, 0.0, 5.0), a, b, 2.0, 0.0) > 0.0);
        assert!(
            (ellipsoid(DVec3::new(3.0, 0.0, 0.0), DVec3::new(2.0, 1.0, 1.0)) - 1.0).abs() < 0.3
        );
        for i in 0..50 {
            let v = noise(DVec3::splat(f64::from(i) * 0.37), 7);
            assert!((0.0..=1.0).contains(&v));
        }
    }
}
