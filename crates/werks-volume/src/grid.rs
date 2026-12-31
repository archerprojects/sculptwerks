//! SculptWerks — the sparse distance grid | v0.0.16 | Monday 16 November 2026
//!
//! The volume tier's field (production notes §4.1): signed distance to the
//! surface, in mm, sampled on a regular grid `voxel` mm apart, negative
//! inside. Only a narrow band round the surface is kept: values are held to
//! ±[`BAND`] voxels, and only the bricks of [`BRICK`]³ samples that the band
//! reaches exist. Every other brick is wholly inside or wholly outside, and
//! its slot says which, so a sample there reads as −band or +band.
//!
//! Samples are numbered by whole grid coordinates `g`; sample `g` lies at
//! `origin + g × voxel`. The slots cover a box of bricks that grows when an
//! edit reaches past it ([`Grid::ensure`]); a sample past the slots reads as
//! outside.
//!
//! **Edits** ([`Grid::apply`]) set new values over a box of samples from
//! the old ones, making bricks where the band arrives and letting go of
//! bricks it leaves, and report the bricks they changed, so the surface is
//! extracted again only there. The smooth set operations
//! ([`smooth_union`], [`smooth_subtract`], [`smooth_intersect`]) are
//! Quilez's polynomial smooth minimum: within the blend radius `k` the two
//! fields round into each other, a fillet with no cleanup (§4.1).
//! [`Grid::apply_reading`] lets an edit read the old field anywhere, not
//! only at the sample it sets (Extrude moves the field along a direction).
//!
//! **Between samples** (0.0.16): [`Grid::sample`] reads the field anywhere by
//! trilinear interpolation and [`Grid::normal`] its direction; [`Grid::ray`]
//! finds where a ray first meets the surface by sphere tracing (each step the
//! distance the field gives, which the band's clamp only shortens) and then
//! halving the last step, so a brush finds the surface as it is mid-stroke.

use rayon::prelude::*;
use werks_geom::DVec3;

/// Samples per brick side.
pub const BRICK: usize = 8;
/// Samples per brick.
pub const BRICK_SAMPLES: usize = BRICK * BRICK * BRICK;
/// The band's half-width, in voxels.
pub const BAND: f64 = 3.0;

/// What a brick slot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// No brick: wholly outside.
    Outside,
    /// No brick: wholly inside.
    Inside,
    /// A brick, by its place.
    Brick(u32),
}

/// The sparse grid.
#[derive(Debug, Clone)]
pub struct Grid {
    /// The spacing, mm.
    pub voxel: f64,
    /// Sample (0, 0, 0)'s position.
    origin: DVec3,
    /// The slots' first brick coordinates (may be negative after growing).
    base: [i64; 3],
    /// Slots along each axis.
    dims: [usize; 3],
    slots: Vec<Slot>,
    bricks: Vec<[f32; BRICK_SAMPLES]>,
    /// Bricks let go, to be used again.
    free: Vec<u32>,
}

/// A brick's coordinates: its first sample divided by [`BRICK`].
pub type BrickKey = [i64; 3];

/// Bricks as they stood, by key: a stroke's bricks before it changed them,
/// to read the field as it was ([`Grid::value_over`]).
pub type Overlay = std::collections::HashMap<BrickKey, BrickState>;

/// A brick an edit changed: its key, and its values (if it was a brick)
/// and slot before.
pub type Changed = (BrickKey, Option<Box<[f32; BRICK_SAMPLES]>>, Slot);

impl Grid {
    /// An empty grid (everything outside) of spacing `voxel`, its slots
    /// covering `lo`–`hi` and a band's margin.
    pub fn new(voxel: f64, lo: DVec3, hi: DVec3) -> Self {
        let mut g = Self {
            voxel,
            origin: DVec3::ZERO,
            base: [0; 3],
            dims: [0; 3],
            slots: Vec::new(),
            bricks: Vec::new(),
            free: Vec::new(),
        };
        g.ensure(lo, hi);
        g
    }

    /// The band's half-width, mm.
    pub fn band(&self) -> f64 {
        BAND * self.voxel
    }

    /// Sample `g`'s position.
    pub fn position(&self, g: [i64; 3]) -> DVec3 {
        self.origin + DVec3::new(g[0] as f64, g[1] as f64, g[2] as f64) * self.voxel
    }

    /// The sample at or just below position `p` on each axis.
    pub fn sample_below(&self, p: DVec3) -> [i64; 3] {
        let q = (p - self.origin) / self.voxel;
        [q.x.floor() as i64, q.y.floor() as i64, q.z.floor() as i64]
    }

    /// The brick holding sample `g`.
    pub fn brick_key(g: [i64; 3]) -> BrickKey {
        g.map(|x| x.div_euclid(BRICK as i64))
    }

    /// Slot index of brick `b`, if inside the slots.
    fn slot_index(&self, b: BrickKey) -> Option<usize> {
        let mut idx = 0usize;
        let mut stride = 1usize;
        for (k, &bk) in b.iter().enumerate() {
            let x = bk - self.base[k];
            if x < 0 || x as usize >= self.dims[k] {
                return None;
            }
            idx += x as usize * stride;
            stride *= self.dims[k];
        }
        Some(idx)
    }

    /// Brick `b`'s slot (outside past the slots).
    pub fn slot(&self, b: BrickKey) -> Slot {
        self.slot_index(b).map_or(Slot::Outside, |i| self.slots[i])
    }

    /// Every brick that exists, by key.
    pub fn bricks(&self) -> Vec<BrickKey> {
        let mut out = Vec::new();
        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                for x in 0..self.dims[0] {
                    let b = [
                        self.base[0] + x as i64,
                        self.base[1] + y as i64,
                        self.base[2] + z as i64,
                    ];
                    if matches!(self.slot(b), Slot::Brick(_)) {
                        out.push(b);
                    }
                }
            }
        }
        out
    }

    /// How many bricks exist.
    pub fn brick_count(&self) -> usize {
        self.bricks.len() - self.free.len()
    }

    /// The slots' box of bricks: first and one past the last, per axis.
    pub fn brick_range(&self) -> ([i64; 3], [i64; 3]) {
        let end = [0, 1, 2].map(|k| self.base[k] + self.dims[k] as i64);
        (self.base, end)
    }

    /// Sample `g`'s value, mm.
    pub fn value(&self, g: [i64; 3]) -> f32 {
        let b = Self::brick_key(g);
        match self.slot(b) {
            Slot::Outside => self.band() as f32,
            Slot::Inside => -self.band() as f32,
            Slot::Brick(i) => {
                let l = g.map(|x| x.rem_euclid(BRICK as i64) as usize);
                self.bricks[i as usize][l[0] + BRICK * (l[1] + BRICK * l[2])]
            }
        }
    }

    /// Sample `g`'s value with the bricks in `over` read as they stood
    /// there (the field before a stroke, its changed bricks kept as they
    /// were).
    pub fn value_over(&self, g: [i64; 3], over: Option<&Overlay>) -> f32 {
        let Some(over) = over else {
            return self.value(g);
        };
        let b = Self::brick_key(g);
        match over.get(&b) {
            None => self.value(g),
            Some((Some(vals), _)) => {
                let l = g.map(|x| x.rem_euclid(BRICK as i64) as usize);
                vals[l[0] + BRICK * (l[1] + BRICK * l[2])]
            }
            Some((None, Slot::Inside)) => -self.band() as f32,
            Some((None, _)) => self.band() as f32,
        }
    }

    /// Whether sample `g` is inside (negative).
    pub fn inside(&self, g: [i64; 3]) -> bool {
        self.value(g) < 0.0
    }

    /// The field's gradient at sample `g` by central differences, unit
    /// (zero where flat).
    pub fn gradient(&self, g: [i64; 3]) -> DVec3 {
        let d = |k: usize| {
            let (mut a, mut b) = (g, g);
            a[k] += 1;
            b[k] -= 1;
            f64::from(self.value(a)) - f64::from(self.value(b))
        };
        DVec3::new(d(0), d(1), d(2)).normalize_or_zero()
    }

    /// Grows the slots to cover `lo`–`hi` and a band's margin, keeping what
    /// is there.
    pub fn ensure(&mut self, lo: DVec3, hi: DVec3) {
        let margin = (BAND + 1.0) * self.voxel;
        let lo_b = Self::brick_key(self.sample_below(lo - DVec3::splat(margin)));
        let hi_b = Self::brick_key(self.sample_below(hi + DVec3::splat(margin)));
        let (old_base, old_dims) = (self.base, self.dims);
        let empty = self.slots.is_empty();
        let new_base = if empty {
            lo_b
        } else {
            [0, 1, 2].map(|k| lo_b[k].min(old_base[k]))
        };
        let new_end = if empty {
            hi_b.map(|x| x + 1)
        } else {
            [0, 1, 2].map(|k| (hi_b[k] + 1).max(old_base[k] + old_dims[k] as i64))
        };
        let new_dims = [0, 1, 2].map(|k| (new_end[k] - new_base[k]) as usize);
        if !empty && new_base == old_base && new_dims == old_dims {
            return;
        }
        let mut slots = vec![Slot::Outside; new_dims[0] * new_dims[1] * new_dims[2]];
        for z in 0..old_dims[2] {
            for y in 0..old_dims[1] {
                for x in 0..old_dims[0] {
                    let from = x + old_dims[0] * (y + old_dims[1] * z);
                    let b = [
                        old_base[0] + x as i64 - new_base[0],
                        old_base[1] + y as i64 - new_base[1],
                        old_base[2] + z as i64 - new_base[2],
                    ];
                    let to =
                        b[0] as usize + new_dims[0] * (b[1] as usize + new_dims[1] * b[2] as usize);
                    slots[to] = self.slots[from];
                }
            }
        }
        self.slots = slots;
        self.base = new_base;
        self.dims = new_dims;
    }

    /// Sets brick `b`'s slot, making room first if it lies past the slots.
    fn put_slot(&mut self, b: BrickKey, slot: Slot) {
        if self.slot_index(b).is_none() {
            let p = self.position(b.map(|x| x * BRICK as i64));
            self.ensure(p, p + DVec3::splat(BRICK as f64 * self.voxel));
        }
        if let Some(i) = self.slot_index(b) {
            self.slots[i] = slot;
        }
    }

    /// Makes brick `b` if it does not exist, filled from its slot's side;
    /// returns its place.
    fn make_brick(&mut self, b: BrickKey) -> u32 {
        match self.slot(b) {
            Slot::Brick(i) => i,
            side => {
                let v = if side == Slot::Inside {
                    -self.band() as f32
                } else {
                    self.band() as f32
                };
                let i = match self.free.pop() {
                    Some(i) => {
                        self.bricks[i as usize].fill(v);
                        i
                    }
                    None => {
                        self.bricks.push([v; BRICK_SAMPLES]);
                        (self.bricks.len() - 1) as u32
                    }
                };
                self.put_slot(b, Slot::Brick(i));
                i
            }
        }
    }

    /// Brick `b`'s values, if it exists.
    pub fn brick(&self, b: BrickKey) -> Option<&[f32; BRICK_SAMPLES]> {
        match self.slot(b) {
            Slot::Brick(i) => Some(&self.bricks[i as usize]),
            _ => None,
        }
    }

    /// Puts back brick `b` as it was (`Some` values) or its slot (`None`),
    /// for undo.
    pub fn restore(&mut self, b: BrickKey, values: Option<Box<[f32; BRICK_SAMPLES]>>, slot: Slot) {
        if let Slot::Brick(i) = self.slot(b) {
            self.free.push(i);
            self.put_slot(b, Slot::Outside);
        }
        match values {
            Some(v) => {
                let i = self.make_brick(b);
                self.bricks[i as usize] = *v;
            }
            None => self.put_slot(b, slot),
        }
    }

    /// The bricks whose samples lie within the box `lo`–`hi`.
    pub fn bricks_in(&self, lo: DVec3, hi: DVec3) -> Vec<BrickKey> {
        let (a, b) = (
            Self::brick_key(self.sample_below(lo)),
            Self::brick_key(self.sample_below(hi)),
        );
        let mut out = Vec::new();
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                for x in a[0]..=b[0] {
                    out.push([x, y, z]);
                }
            }
        }
        out
    }

    /// Sets every sample within `lo`–`hi` to `f(position, old value)`
    /// (held to the band), in parallel; makes bricks where the band
    /// arrives and lets go of bricks left wholly inside or outside. Returns
    /// the bricks changed, each with its values and slot before (for undo).
    pub fn apply(
        &mut self,
        lo: DVec3,
        hi: DVec3,
        f: impl Fn(DVec3, f32) -> f32 + Sync,
    ) -> Vec<Changed> {
        self.apply_reading(lo, hi, |_, p, old| f(p, old))
    }

    /// As [`Grid::apply`], but `f` is also given the field as it was before
    /// the edit, to read anywhere.
    pub fn apply_reading(
        &mut self,
        lo: DVec3,
        hi: DVec3,
        f: impl Fn(&Grid, DVec3, f32) -> f32 + Sync,
    ) -> Vec<Changed> {
        self.ensure(lo, hi);
        let band = self.band() as f32;
        let keys = self.bricks_in(lo, hi);
        // Work out each brick's new values from the old, in parallel.
        let me = &*self;
        let (glo, ghi) = (self.sample_below(lo), self.sample_below(hi).map(|x| x + 1));
        let worked: Vec<(BrickKey, Option<[f32; BRICK_SAMPLES]>)> = keys
            .par_iter()
            .map(|&b| {
                let mut vals = [0.0f32; BRICK_SAMPLES];
                let mut changed = false;
                for z in 0..BRICK {
                    for y in 0..BRICK {
                        for x in 0..BRICK {
                            let g = [
                                b[0] * BRICK as i64 + x as i64,
                                b[1] * BRICK as i64 + y as i64,
                                b[2] * BRICK as i64 + z as i64,
                            ];
                            let old = me.value(g);
                            let inside_box = (0..3).all(|k| g[k] >= glo[k] && g[k] <= ghi[k]);
                            let new = if inside_box {
                                f(me, me.position(g), old).clamp(-band, band)
                            } else {
                                old
                            };
                            changed |= new != old;
                            vals[x + BRICK * (y + BRICK * z)] = new;
                        }
                    }
                }
                (b, changed.then_some(vals))
            })
            .collect();
        let mut out = Vec::new();
        for (b, vals) in worked {
            let Some(vals) = vals else { continue };
            let slot = self.slot(b);
            let before = self.brick(b).map(|v| Box::new(*v));
            out.push((b, before, slot));
            let all_out = vals.iter().all(|&v| v >= band);
            let all_in = vals.iter().all(|&v| v <= -band);
            if all_out || all_in {
                if let Slot::Brick(i) = slot {
                    self.free.push(i);
                }
                self.put_slot(b, if all_in { Slot::Inside } else { Slot::Outside });
            } else {
                let i = self.make_brick(b);
                self.bricks[i as usize] = vals;
            }
        }
        out
    }

    /// Brick `b` as it is now: its values if it exists, and its slot (for
    /// redo).
    pub fn snapshot(&self, b: BrickKey) -> (Option<Box<[f32; BRICK_SAMPLES]>>, Slot) {
        (self.brick(b).map(|v| Box::new(*v)), self.slot(b))
    }

    /// The field at any point `p`, by trilinear interpolation of the
    /// samples round it, mm.
    pub fn sample(&self, p: DVec3) -> f64 {
        self.sample_over(p, None)
    }

    /// [`Grid::sample`] of the field with `over`'s bricks as they stood.
    pub fn sample_over(&self, p: DVec3, over: Option<&Overlay>) -> f64 {
        let q = (p - self.origin) / self.voxel;
        let g = [q.x.floor(), q.y.floor(), q.z.floor()];
        let t = DVec3::new(q.x - g[0], q.y - g[1], q.z - g[2]);
        let g = g.map(|x| x as i64);
        let v = |dx: i64, dy: i64, dz: i64| {
            f64::from(self.value_over([g[0] + dx, g[1] + dy, g[2] + dz], over))
        };
        let x00 = v(0, 0, 0) + (v(1, 0, 0) - v(0, 0, 0)) * t.x;
        let x10 = v(0, 1, 0) + (v(1, 1, 0) - v(0, 1, 0)) * t.x;
        let x01 = v(0, 0, 1) + (v(1, 0, 1) - v(0, 0, 1)) * t.x;
        let x11 = v(0, 1, 1) + (v(1, 1, 1) - v(0, 1, 1)) * t.x;
        let y0 = x00 + (x10 - x00) * t.y;
        let y1 = x01 + (x11 - x01) * t.y;
        y0 + (y1 - y0) * t.z
    }

    /// The field's direction at any point `p` (outward), unit; zero where
    /// flat.
    pub fn normal(&self, p: DVec3) -> DVec3 {
        self.normal_over(p, None)
    }

    /// [`Grid::normal`] of the field with `over`'s bricks as they stood.
    pub fn normal_over(&self, p: DVec3, over: Option<&Overlay>) -> DVec3 {
        let h = self.voxel * 0.5;
        let d = |e: DVec3| self.sample_over(p + e * h, over) - self.sample_over(p - e * h, over);
        DVec3::new(d(DVec3::X), d(DVec3::Y), d(DVec3::Z)).normalize_or_zero()
    }

    /// Where the ray from `o` along unit `d` first passes from outside to
    /// inside, within the slots; `None` if it does not.
    pub fn ray(&self, o: DVec3, d: DVec3) -> Option<DVec3> {
        self.ray_over(o, d, None)
    }

    /// [`Grid::ray`] through the field with `over`'s bricks as they stood.
    pub fn ray_over(&self, o: DVec3, d: DVec3, over: Option<&Overlay>) -> Option<DVec3> {
        // Clip the ray to the slots' box.
        let lo = self.position(self.base.map(|x| x * BRICK as i64));
        let end = [0, 1, 2].map(|k| (self.base[k] + self.dims[k] as i64) * BRICK as i64);
        let hi = self.position(end);
        let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
        for k in 0..3 {
            if d[k].abs() < 1e-15 {
                if o[k] < lo[k] || o[k] > hi[k] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
        if t0 > t1 {
            return None;
        }
        let least = self.voxel * 0.1;
        let mut t = t0;
        let mut prev = self.sample_over(o + d * t, over);
        if prev < 0.0 {
            // Starting inside: walk out first.
            while t < t1 && prev < 0.0 {
                t += prev.abs().max(least);
                prev = self.sample_over(o + d * t, over);
            }
        }
        let mut last = t;
        while t < t1 {
            let v = self.sample_over(o + d * t, over);
            if v < 0.0 {
                // Halve the last step to the zero.
                let (mut a, mut b) = (last, t);
                for _ in 0..30 {
                    let m = (a + b) * 0.5;
                    if self.sample_over(o + d * m, over) < 0.0 {
                        b = m;
                    } else {
                        a = m;
                    }
                }
                return Some(o + d * b);
            }
            last = t;
            // Interpolation can read a little more than the distance: step
            // short of it.
            t += (v * 0.8).max(least);
        }
        None
    }

    /// Sets brick `b` to `vals` outright (a conversion fills bricks this
    /// way), or its slot when every value is at the band on one side.
    pub fn set_brick(&mut self, b: BrickKey, vals: &[f32; BRICK_SAMPLES]) {
        let band = self.band() as f32;
        if vals.iter().all(|&v| v >= band) {
            self.put_slot(b, Slot::Outside);
        } else if vals.iter().all(|&v| v <= -band) {
            self.put_slot(b, Slot::Inside);
        } else {
            let i = self.make_brick(b);
            self.bricks[i as usize] = *vals;
        }
    }

    /// Sets brick `b`'s slot to wholly inside or outside.
    pub fn set_side(&mut self, b: BrickKey, inside: bool) {
        if let Slot::Brick(i) = self.slot(b) {
            self.free.push(i);
        }
        self.put_slot(b, if inside { Slot::Inside } else { Slot::Outside });
    }
}

impl Grid {
    /// The grid of `field` (an object's, as saved).
    pub fn from_field(field: &werks_mesh::field::Field) -> Self {
        use werks_mesh::field::{FIRST_BRICK, INSIDE};
        let mut bricks = Vec::new();
        let mut slots = Vec::with_capacity(field.slots.len());
        for &code in &field.slots {
            slots.push(match code {
                c if c >= FIRST_BRICK => {
                    bricks.push(field.bricks[(c - FIRST_BRICK) as usize]);
                    Slot::Brick((bricks.len() - 1) as u32)
                }
                INSIDE => Slot::Inside,
                _ => Slot::Outside,
            });
        }
        Self {
            voxel: field.voxel,
            origin: DVec3::from_array(field.origin),
            base: field.base,
            dims: field.dims,
            slots,
            bricks,
            free: Vec::new(),
        }
    }

    /// The grid as data, its bricks packed.
    pub fn to_field(&self) -> werks_mesh::field::Field {
        use werks_mesh::field::{FIRST_BRICK, INSIDE, OUTSIDE};
        let mut bricks = Vec::with_capacity(self.brick_count());
        let slots = self
            .slots
            .iter()
            .map(|s| match s {
                Slot::Outside => OUTSIDE,
                Slot::Inside => INSIDE,
                Slot::Brick(i) => {
                    bricks.push(self.bricks[*i as usize]);
                    FIRST_BRICK + (bricks.len() - 1) as u32
                }
            })
            .collect();
        werks_mesh::field::Field {
            voxel: self.voxel,
            origin: self.origin.to_array(),
            base: self.base,
            dims: self.dims,
            slots,
            bricks,
        }
    }
}

/// A brick as it stood: its values, if it was a brick, and its slot.
pub type BrickState = (Option<Box<[f32; BRICK_SAMPLES]>>, Slot);

/// The bricks one stroke changed, before and after: one undo step.
#[derive(Debug, Clone, Default)]
pub struct BrickEdit {
    /// Each brick changed, as it was and as it became.
    pub bricks: Vec<(BrickKey, BrickState, BrickState)>,
}

impl BrickEdit {
    /// Whether it changed nothing.
    pub fn is_empty(&self) -> bool {
        self.bricks.is_empty()
    }

    /// Puts the bricks back as they were; returns their keys.
    pub fn undo(&self, grid: &mut Grid) -> Vec<BrickKey> {
        for (b, (vals, slot), _) in self.bricks.iter().rev() {
            grid.restore(*b, vals.clone(), *slot);
        }
        self.keys()
    }

    /// Sets the bricks as they became; returns their keys.
    pub fn redo(&self, grid: &mut Grid) -> Vec<BrickKey> {
        for (b, _, (vals, slot)) in &self.bricks {
            grid.restore(*b, vals.clone(), *slot);
        }
        self.keys()
    }

    /// The bricks' keys.
    pub fn keys(&self) -> Vec<BrickKey> {
        self.bricks.iter().map(|(b, ..)| *b).collect()
    }

    /// Roughly how many bytes it holds.
    pub fn bytes(&self) -> usize {
        self.bricks
            .iter()
            .map(|(_, a, b)| {
                64 + (usize::from(a.0.is_some()) + usize::from(b.0.is_some())) * BRICK_SAMPLES * 4
            })
            .sum()
    }
}

/// Quilez's polynomial smooth minimum of `a` and `b` over blend radius `k`
/// (mm; 0 is the plain minimum).
pub fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Union of fields `a` and `b`, filleted over `k`.
pub fn smooth_union(a: f32, b: f32, k: f32) -> f32 {
    smooth_min(a, b, k)
}

/// `a` less `b`, filleted over `k`.
pub fn smooth_subtract(a: f32, b: f32, k: f32) -> f32 {
    -smooth_min(-a, b, k)
}

/// Where `a` and `b` overlap, filleted over `k`.
pub fn smooth_intersect(a: f32, b: f32, k: f32) -> f32 {
    -smooth_min(-a, -b, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sphere_lives_in_its_band() {
        let mut g = Grid::new(0.5, DVec3::splat(-13.0), DVec3::splat(13.0));
        assert_eq!(g.value([0, 0, 0]), g.band() as f32);
        let changed = g.apply(DVec3::splat(-12.0), DVec3::splat(12.0), |p, old| {
            smooth_union(old, (p.length() - 9.0) as f32, 0.0)
        });
        assert!(!changed.is_empty());
        // Inside reads negative, outside positive, near the surface its
        // distance.
        let at = |g: &Grid, p: DVec3| g.value(g.sample_below(p + DVec3::splat(1e-9)));
        assert!(at(&g, DVec3::ZERO) < 0.0);
        assert!(at(&g, DVec3::new(0.0, 0.0, 11.0)) > 0.0);
        assert!((at(&g, DVec3::new(9.5, 0.0, 0.0)) - 0.5).abs() < 1e-5);
        // The core is no bricks: wholly inside.
        let core = Grid::brick_key(g.sample_below(DVec3::ZERO));
        assert_eq!(g.slot(core), Slot::Inside);
        let n = g.brick_count();
        assert!(n > 0 && n < g.bricks_in(DVec3::splat(-12.0), DVec3::splat(12.0)).len());
        // Undo puts every brick back.
        for (b, before, slot) in changed.into_iter().rev() {
            g.restore(b, before, slot);
        }
        assert_eq!(g.brick_count(), 0);
        assert!(at(&g, DVec3::ZERO) > 0.0);
    }

    #[test]
    fn a_grid_goes_to_data_and_back() {
        let mut g = Grid::new(0.5, DVec3::splat(-13.0), DVec3::splat(13.0));
        g.apply(DVec3::splat(-12.0), DVec3::splat(12.0), |p, _| {
            (p.length() - 9.0) as f32
        });
        let f = g.to_field();
        assert_eq!(f.bricks.len(), g.brick_count());
        let back = Grid::from_field(&f);
        for p in [DVec3::ZERO, DVec3::new(9.2, 0.1, 0.0), DVec3::splat(20.0)] {
            let s = g.sample_below(p);
            assert_eq!(back.value(s), g.value(s));
        }
        assert_eq!(back.to_field(), f);
    }

    #[test]
    fn the_grid_grows_to_hold_an_edit() {
        let mut g = Grid::new(1.0, DVec3::ZERO, DVec3::splat(4.0));
        g.apply(DVec3::splat(40.0), DVec3::splat(48.0), |p, old| {
            old.min((p - DVec3::splat(44.0)).length() as f32 - 2.0)
        });
        assert!(g.value(g.sample_below(DVec3::splat(44.0))) < 0.0);
        let (lo, hi) = g.brick_range();
        assert!(lo[0] <= 0 && hi[0] as f64 * BRICK as f64 >= 44.0);
    }

    #[test]
    fn rays_meet_the_surface_and_samples_read_between() {
        let mut g = Grid::new(0.5, DVec3::splat(-13.0), DVec3::splat(13.0));
        g.apply(DVec3::splat(-12.0), DVec3::splat(12.0), |p, _| {
            (p.length() - 9.0) as f32
        });
        let p = DVec3::new(9.3, 0.17, -0.2);
        assert!((g.sample(p) - (p.length() - 9.0)).abs() < 0.01);
        let n = g.normal(DVec3::new(0.0, 9.0, 0.0));
        assert!(n.dot(DVec3::Y) > 0.999, "{n}");
        // From far off, along an axis and slanting.
        let hit = g
            .ray(DVec3::new(0.0, 0.0, 100.0), DVec3::NEG_Z)
            .expect("a hit");
        assert!((hit.z - 9.0).abs() < 0.01, "{hit}");
        let d = DVec3::new(-1.0, -0.5, -0.2).normalize();
        let hit = g.ray(DVec3::new(50.0, 20.0, 5.0), d).expect("a hit");
        assert!((hit.length() - 9.0).abs() < 0.02, "{hit}");
        assert!(g.ray(DVec3::new(0.0, 20.0, 100.0), DVec3::NEG_Z).is_none());
        assert!(g.ray(DVec3::new(0.0, 0.0, 100.0), DVec3::Z).is_none());
    }

    #[test]
    fn an_edit_can_read_the_old_field() {
        let mut g = Grid::new(0.5, DVec3::splat(-13.0), DVec3::splat(13.0));
        g.apply(DVec3::splat(-12.0), DVec3::splat(12.0), |p, _| {
            (p.length() - 5.0) as f32
        });
        // Move the ball 2 mm along x by reading the field behind.
        let shift = DVec3::new(2.0, 0.0, 0.0);
        g.apply_reading(DVec3::splat(-12.0), DVec3::splat(12.0), |old, p, _| {
            old.sample(p - shift) as f32
        });
        assert!(g.sample(DVec3::new(6.5, 0.0, 0.0)) < 0.0);
        assert!(g.sample(DVec3::new(-4.5, 0.0, 0.0)) > 0.0);
    }

    #[test]
    fn smooth_operations_round_their_joins() {
        assert_eq!(smooth_union(1.0, 2.0, 0.0), 1.0);
        assert!(smooth_union(1.0, 1.0, 1.0) < 1.0, "a fillet adds");
        assert_eq!(smooth_union(0.0, 5.0, 1.0), 0.0, "far apart: plain");
        assert_eq!(smooth_subtract(-1.0, -2.0, 0.0), 2.0);
        assert_eq!(smooth_intersect(-1.0, 2.0, 0.0), 2.0);
    }
}
