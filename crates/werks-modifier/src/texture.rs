//! SculptWerks — Displace's textures | v0.0.39 | Tuesday 1 December 2026
//!
//! A value from 0 to 1 at each point of the surface:
//!
//! * **Noise:** value noise (random values on a unit lattice, blended by
//!   the smooth step) in four octaves, each half as strong and twice as
//!   fine, in the space scaled by the size.
//! * **Voronoi:** the distance to the nearest of points scattered one to a
//!   unit cell, in the scaled space (cells).
//! * **Rings:** rings round the mapping's axis (Z for Box and Triplanar),
//!   one every size.
//! * **Image:** a greyscale image (PNG; colour read as its luminance),
//!   tiled one tile every size, laid on by the mapping: projected along X,
//!   Y or Z; Triplanar, the three projections blended by the normal's
//!   components to the fourth power; or Box, each point taking the one axis
//!   nearest its normal (Overwatch, Tuesday 1 December 2026), which keeps
//!   a pattern crisp on every face of a hard model.
//!
//! Procedural textures are worked out in space and need no mapping.
//! Images are read once and kept, by file and its time of change.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use werks_geom::DVec3;
use werks_mesh::modifier::{DisplaceValues, Mapping, Texture};

/// A greyscale image, values 0 to 1, rows from the top.
#[derive(Debug)]
pub struct Image {
    width: usize,
    height: usize,
    values: Vec<f32>,
}

impl Image {
    /// An image of `width` × `height` `values` (rows from the top).
    pub fn new(width: usize, height: usize, values: Vec<f32>) -> Option<Self> {
        (width > 0 && height > 0 && values.len() == width * height).then_some(Self {
            width,
            height,
            values,
        })
    }

    /// The value at `(u, v)`, tiled (u across, v up), blended between
    /// pixels.
    pub fn at(&self, u: f64, v: f64) -> f64 {
        let x = u.rem_euclid(1.0) * self.width as f64 - 0.5;
        let y = (1.0 - v.rem_euclid(1.0)) * self.height as f64 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let px = |i: f64| (i as i64).rem_euclid(self.width as i64) as usize;
        let py = |j: f64| (j as i64).rem_euclid(self.height as i64) as usize;
        let get = |i: f64, j: f64| f64::from(self.values[py(j) * self.width + px(i)]);
        let a = get(x0, y0) * (1.0 - fx) + get(x0 + 1.0, y0) * fx;
        let b = get(x0, y0 + 1.0) * (1.0 - fx) + get(x0 + 1.0, y0 + 1.0) * fx;
        a * (1.0 - fy) + b * fy
    }
}

/// Images read, by file, with their time of change.
type Cache = HashMap<String, (Option<std::time::SystemTime>, Arc<Image>)>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The image in `path` (PNG), read once and kept until the file changes;
/// `None` when it will not read.
pub fn image(path: &str) -> Option<Arc<Image>> {
    if path.is_empty() {
        return None;
    }
    let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Ok(c) = cache().lock()
        && let Some((when, img)) = c.get(path)
        && *when == changed
    {
        return Some(img.clone());
    }
    let img = Arc::new(read_png(Path::new(path))?);
    if let Ok(mut c) = cache().lock() {
        c.insert(path.to_owned(), (changed, img.clone()));
    }
    Some(img)
}

/// Reads a PNG as greyscale.
fn read_png(path: &Path) -> Option<Image> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let channels = info.color_type.samples();
    let bytes = &buf[..info.buffer_size()];
    let values = (0..w * h)
        .map(|i| {
            let px = &bytes[i * channels..(i + 1) * channels];
            let grey = match channels {
                1 | 2 => f32::from(px[0]),
                _ => {
                    0.2126 * f32::from(px[0])
                        + 0.7152 * f32::from(px[1])
                        + 0.0722 * f32::from(px[2])
                }
            };
            grey / 255.0
        })
        .collect();
    Image::new(w, h, values)
}

/// A hash of a lattice point to 0..1.
fn hash(i: i64, j: i64, k: i64, seed: u64) -> f64 {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ (k as u64).wrapping_mul(0x1656_67B1_9E37_79F9)
        ^ seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    h = h.wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// Value noise at `p`, 0 to 1.
fn value_noise(p: DVec3, seed: u64) -> f64 {
    let f = p.floor();
    let t = p - f;
    let s = t * t * (DVec3::splat(3.0) - t * 2.0);
    let (i, j, k) = (f.x as i64, f.y as i64, f.z as i64);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let c = |di, dj, dk| hash(i + di, j + dj, k + dk, seed);
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), s.x);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), s.x);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), s.x);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), s.x);
    lerp(lerp(x00, x10, s.y), lerp(x01, x11, s.y), s.z)
}

/// Four octaves of value noise, 0 to 1.
fn noise(p: DVec3) -> f64 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut q = p;
    let mut total = 0.0;
    for o in 0..4 {
        sum += value_noise(q, o) * amp;
        total += amp;
        amp *= 0.5;
        q *= 2.0;
    }
    sum / total
}

/// The distance to the nearest of one point a unit cell, clamped to 0..1.
fn voronoi(p: DVec3) -> f64 {
    let f = p.floor();
    let mut best = f64::MAX;
    for di in -1..=1 {
        for dj in -1..=1 {
            for dk in -1..=1 {
                let (i, j, k) = (f.x as i64 + di, f.y as i64 + dj, f.z as i64 + dk);
                let q = DVec3::new(
                    i as f64 + hash(i, j, k, 11),
                    j as f64 + hash(i, j, k, 12),
                    k as f64 + hash(i, j, k, 13),
                );
                best = best.min(q.distance(p));
            }
        }
    }
    best.min(1.0)
}

/// The mapping's axis for rings and planar images.
fn mapping_axis(m: Mapping) -> usize {
    match m {
        Mapping::PlanarX => 0,
        Mapping::PlanarY => 1,
        _ => 2,
    }
}

/// The image's value projected along axis `k` at `q` (the space scaled by
/// the size).
fn planar(img: &Image, q: DVec3, k: usize) -> f64 {
    let (u, v) = match k {
        0 => (q.y, q.z),
        1 => (q.x, q.z),
        _ => (q.x, q.y),
    };
    img.at(u, v)
}

/// The texture's value at `p` (mm) with the surface's normal `n` there.
pub fn value(v: &DisplaceValues, img: Option<&Image>, p: DVec3, n: DVec3) -> f64 {
    let size = v.size.abs().max(1e-6);
    let q = (p - DVec3::from_array(v.offset)) / size;
    match v.texture {
        Texture::Noise => noise(q),
        Texture::Voronoi => voronoi(q),
        Texture::Rings => {
            let k = mapping_axis(v.mapping);
            let mut r = q;
            r[k] = 0.0;
            0.5 + 0.5 * (std::f64::consts::TAU * r.length()).cos()
        }
        Texture::Image => {
            let Some(img) = img else {
                return v.midlevel;
            };
            match v.mapping {
                Mapping::PlanarX => planar(img, q, 0),
                Mapping::PlanarY => planar(img, q, 1),
                Mapping::PlanarZ => planar(img, q, 2),
                Mapping::Box => {
                    let a = n.abs();
                    let k = if a.x >= a.y && a.x >= a.z {
                        0
                    } else if a.y >= a.z {
                        1
                    } else {
                        2
                    };
                    planar(img, q, k)
                }
                Mapping::Triplanar => {
                    let w = n.abs().powf(4.0);
                    let total = w.x + w.y + w.z;
                    if total < 1e-12 {
                        return planar(img, q, 2);
                    }
                    (planar(img, q, 0) * w.x + planar(img, q, 1) * w.y + planar(img, q, 2) * w.z)
                        / total
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_and_cells_stay_within_0_and_1() {
        let v = DisplaceValues::default();
        for i in 0..500 {
            let p = DVec3::new(i as f64 * 0.37, i as f64 * 0.11, -(i as f64) * 0.23);
            let n = value(&v, None, p, DVec3::Z);
            assert!((0.0..=1.0).contains(&n));
            let c = value(
                &DisplaceValues {
                    texture: Texture::Voronoi,
                    ..v.clone()
                },
                None,
                p,
                DVec3::Z,
            );
            assert!((0.0..=1.0).contains(&c));
        }
    }

    #[test]
    fn box_mapping_lays_one_tile_on_each_face() {
        // A 2 × 2 checker: the image's left half 0, right half 1.
        let img = Image::new(2, 1, vec![0.0, 1.0]).unwrap();
        let v = DisplaceValues {
            texture: Texture::Image,
            mapping: Mapping::Box,
            size: 4.0,
            ..DisplaceValues::default()
        };
        // On the top (normal Z) the pattern runs along X; on the side
        // facing X it runs along Y: the same pattern on each face.
        let top_left = value(&v, Some(&img), DVec3::new(0.5, 1.0, 4.0), DVec3::Z);
        let top_right = value(&v, Some(&img), DVec3::new(3.5, 1.0, 4.0), DVec3::Z);
        let side_left = value(&v, Some(&img), DVec3::new(4.0, 0.5, 1.0), DVec3::X);
        let side_right = value(&v, Some(&img), DVec3::new(4.0, 3.5, 1.0), DVec3::X);
        assert!(top_left < 0.3 && top_right > 0.7);
        assert!((top_left - side_left).abs() < 1e-12);
        assert!((top_right - side_right).abs() < 1e-12);
    }
}
