//! SculptWerks — alphas and vector displacement | v0.0.48 | Monday 14 December 2026
//!
//! A brush's tip shape (production notes §4.2): a height-map **alpha**,
//! one value 0–1 per pixel, multiplying each point's share; or a **vector
//! displacement map** (VDM), a vector per pixel, stamped as a shape (the
//! Draw brush then moves each point by its pixel's vector instead of along
//! the normal).
//!
//! * Alphas are read from PNG (grey or colour, 8 or 16 bits; colour by its
//!   luminance, alpha channel ignored) through the `png` crate.
//! * VDMs are read from OpenEXR, as Blender writes them (RGB floats: X
//!   along the brush's right, Y along its up, Z out of the surface, in
//!   radii), through the `exr` crate. Both are pure Rust.
//! * Three alphas are made in code, as no images are shipped (clean-room,
//!   production notes §2 item 4): Noise, Rings and Cross-Hatch; and two
//!   vector maps (0.0.48): Horn, a spike curving toward the tip's right,
//!   and Cap, a mushroom whose cap overhangs its stem.
//! * A vector map is written as OpenEXR ([`write_exr`], 0.0.48), as it is
//!   read: Make VDM saves one.
//!
//! The image covers the brush's square, `u` and `v` from −1 to 1 across it
//! (`u` to the right, `v` up); outside it a sample is 0. Samples are
//! bilinear.

use std::path::Path;

use werks_geom::DVec3;

/// A brush tip image.
#[derive(Debug, Clone, PartialEq)]
pub enum Tip {
    /// A height map, 0–1.
    Alpha(Image<f32>),
    /// A vector displacement map, radii.
    Vector(Image<[f32; 3]>),
}

/// An image, row by row from the top.
#[derive(Debug, Clone, PartialEq)]
pub struct Image<T> {
    /// Pixels across.
    pub width: usize,
    /// Pixels down.
    pub height: usize,
    /// The pixels.
    pub data: Vec<T>,
}

/// Bilinear sample of `img` at `(u, v)` in −1…1 (`v` up); `zero` outside.
fn sample<T: Copy>(img: &Image<T>, u: f64, v: f64, zero: T, mix: impl Fn(T, T, f64) -> T) -> T {
    if !(-1.0..=1.0).contains(&u) || !(-1.0..=1.0).contains(&v) || img.width == 0 || img.height == 0
    {
        return zero;
    }
    let x = (u + 1.0) * 0.5 * (img.width - 1) as f64;
    let y = (1.0 - v) * 0.5 * (img.height - 1) as f64;
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(img.width - 1), (y0 + 1).min(img.height - 1));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let at = |x: usize, y: usize| img.data[y * img.width + x];
    let top = mix(at(x0, y0), at(x1, y0), fx);
    let bottom = mix(at(x0, y1), at(x1, y1), fx);
    mix(top, bottom, fy)
}

impl Tip {
    /// The height at `(u, v)`: the alpha's value; for a VDM, 1 inside.
    pub fn height(&self, u: f64, v: f64) -> f64 {
        match self {
            Tip::Alpha(img) => f64::from(sample(img, u, v, 0.0, |a, b, t| a + (b - a) * t as f32)),
            Tip::Vector(_) => {
                if (-1.0..=1.0).contains(&u) && (-1.0..=1.0).contains(&v) {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    /// The vector at `(u, v)` in the brush's frame (right, up, out), radii;
    /// zero for an alpha.
    pub fn vector(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Tip::Alpha(_) => DVec3::ZERO,
            Tip::Vector(img) => {
                let s = sample(img, u, v, [0.0; 3], |a, b, t| {
                    let t = t as f32;
                    [
                        a[0] + (b[0] - a[0]) * t,
                        a[1] + (b[1] - a[1]) * t,
                        a[2] + (b[2] - a[2]) * t,
                    ]
                });
                DVec3::new(f64::from(s[0]), f64::from(s[1]), f64::from(s[2]))
            }
        }
    }

    /// Whether this is a vector displacement map.
    pub fn is_vector(&self) -> bool {
        matches!(self, Tip::Vector(_))
    }
}

/// Reads a PNG as an alpha.
pub fn read_png(path: &Path) -> Result<Tip, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let size = reader.output_buffer_size().ok_or("an image too large")?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let (w, h) = (info.width as usize, info.height as usize);
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err("an indexed image".into()),
    };
    let wide = info.bit_depth == png::BitDepth::Sixteen;
    let value = |i: usize| -> f32 {
        if wide {
            f32::from(u16::from_be_bytes([buf[i * 2], buf[i * 2 + 1]])) / 65535.0
        } else {
            f32::from(buf[i]) / 255.0
        }
    };
    let mut data = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let base = (y * w + x) * channels;
            let v = if channels >= 3 {
                0.2126 * value(base) + 0.7152 * value(base + 1) + 0.0722 * value(base + 2)
            } else {
                value(base)
            };
            data.push(v);
        }
    }
    Ok(Tip::Alpha(Image {
        width: w,
        height: h,
        data,
    }))
}

/// Reads an OpenEXR as a vector displacement map.
pub fn read_exr(path: &Path) -> Result<Tip, String> {
    let image = exr::prelude::read_first_rgba_layer_from_file(
        path,
        |res, _| self::Image {
            width: res.width(),
            height: res.height(),
            data: vec![[0.0f32; 3]; res.width() * res.height()],
        },
        |img: &mut self::Image<[f32; 3]>,
         pos: exr::prelude::Vec2<usize>,
         (r, g, b, _a): (f32, f32, f32, f32)| {
            let w = img.width;
            img.data[pos.y() * w + pos.x()] = [r, g, b];
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(Tip::Vector(image.layer_data.channel_data.pixels))
}

/// Reads a tip image by its extension: PNG or EXR.
pub fn read(path: &Path) -> Result<Tip, String> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => read_png(path),
        Some("exr") => read_exr(path),
        _ => Err("not a PNG or EXR".into()),
    }
}

/// The alphas made in code, by name.
pub const MADE: [&str; 3] = ["Noise", "Rings", "Cross-Hatch"];

/// The vector maps made in code, by name (0.0.48).
pub const MADE_VECTOR: [&str; 2] = ["Horn", "Cap"];

/// Whether tip `name` is a vector map: made in code or an EXR file.
pub fn is_vector_name(name: &str) -> bool {
    MADE_VECTOR.contains(&name)
        || Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exr"))
}

/// Writes vector map `img` to `path` as OpenEXR (RGB floats, as read).
pub fn write_exr(path: &Path, img: &Image<[f32; 3]>) -> Result<(), String> {
    exr::prelude::write_rgb_file(path, img.width, img.height, |x, y| {
        let p = img.data[y * img.width + x];
        (p[0], p[1], p[2])
    })
    .map_err(|e| e.to_string())
}

/// A profile (radius, height) from its top's middle to where it meets
/// the surface, every point `t` (0 to 1) of its length.
fn along(profile: &[(f64, f64)], t: f64) -> (f64, f64) {
    let lengths: Vec<f64> = profile
        .windows(2)
        .map(|w| ((w[1].0 - w[0].0).powi(2) + (w[1].1 - w[0].1).powi(2)).sqrt())
        .collect();
    let total: f64 = lengths.iter().sum();
    let mut s = t.clamp(0.0, 1.0) * total;
    for (k, l) in lengths.iter().enumerate() {
        if s <= *l || k == lengths.len() - 1 {
            let f = if *l > 0.0 { (s / l).min(1.0) } else { 0.0 };
            let (a, b) = (profile[k], profile[k + 1]);
            return (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
        }
        s -= l;
    }
    profile[profile.len() - 1]
}

/// Vector map `name` of [`MADE_VECTOR`], 256 pixels square, in radii.
fn made_vector(name: &str) -> Option<Tip> {
    const N: usize = 256;
    // Cap: from the cap's top over its rim, back under it, down the stem
    // and out to the surface.
    const CAP: [(f64, f64); 7] = [
        (0.0, 1.0),
        (0.45, 0.85),
        (0.55, 0.65),
        (0.2, 0.6),
        (0.15, 0.5),
        (0.15, 0.1),
        (0.6, 0.0),
    ];
    let f: fn(f64, f64) -> [f64; 3] = match name {
        "Horn" => |u, v| {
            // A cone of base radius 0.5 and height 1.5, its tip bent 0.6
            // toward +u, the bend growing with the square of the height.
            let rho = (u * u + v * v).sqrt();
            if rho >= 0.5 {
                return [0.0; 3];
            }
            let t = 1.0 - rho / 0.5;
            [0.6 * t * t, 0.0, 1.5 * t]
        },
        "Cap" => |u, v| {
            let rho = (u * u + v * v).sqrt();
            if rho >= 0.6 {
                return [0.0; 3];
            }
            let (r, z) = along(&CAP, rho / 0.6);
            let (du, dv) = if rho > 1e-9 {
                (u / rho, v / rho)
            } else {
                (0.0, 0.0)
            };
            [du * (r - rho), dv * (r - rho), z]
        },
        _ => return None,
    };
    let mut data = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let u = x as f64 / (N - 1) as f64 * 2.0 - 1.0;
            let v = 1.0 - y as f64 / (N - 1) as f64 * 2.0;
            data.push(f(u, v).map(|c| c as f32));
        }
    }
    Some(Tip::Vector(Image {
        width: N,
        height: N,
        data,
    }))
}

/// Alpha `name` of [`MADE`], 256 pixels square.
pub fn made(name: &str) -> Option<Tip> {
    if MADE_VECTOR.contains(&name) {
        return made_vector(name);
    }
    const N: usize = 256;
    let f: fn(f64, f64) -> f64 = match name {
        "Noise" => |u, v| {
            // Value noise over a few octaves, from a hashed lattice.
            let hash = |x: i64, y: i64| {
                let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) as u64;
                h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
                ((h ^ (h >> 16)) & 0xffff) as f64 / 65535.0
            };
            let noise = |x: f64, y: f64| {
                let (x0, y0) = (x.floor(), y.floor());
                let (fx, fy) = (x - x0, y - y0);
                let s = |t: f64| t * t * (3.0 - 2.0 * t);
                let (a, b) = (x0 as i64, y0 as i64);
                let top = hash(a, b) + (hash(a + 1, b) - hash(a, b)) * s(fx);
                let low = hash(a, b + 1) + (hash(a + 1, b + 1) - hash(a, b + 1)) * s(fx);
                top + (low - top) * s(fy)
            };
            (0..4)
                .map(|o| {
                    noise(u * 4.0 * f64::from(1 << o), v * 4.0 * f64::from(1 << o))
                        / f64::from(1 << o)
                })
                .sum::<f64>()
                / 1.875
        },
        "Rings" => |u, v| 0.5 + 0.5 * ((u * u + v * v).sqrt() * std::f64::consts::TAU * 4.0).cos(),
        "Cross-Hatch" => |u, v| {
            let line = |t: f64| (1.0 - ((t * 6.0).fract() - 0.5).abs() * 4.0).clamp(0.0, 1.0);
            line(u + v + 4.0).max(line(u - v + 4.0))
        },
        _ => return None,
    };
    let mut data = Vec::with_capacity(N * N);
    for y in 0..N {
        for x in 0..N {
            let u = x as f64 / (N - 1) as f64 * 2.0 - 1.0;
            let v = 1.0 - y as f64 / (N - 1) as f64 * 2.0;
            data.push(f(u, v).clamp(0.0, 1.0) as f32);
        }
    }
    Some(Tip::Alpha(Image {
        width: N,
        height: N,
        data,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_are_bilinear_and_zero_outside() {
        let t = Tip::Alpha(Image {
            width: 2,
            height: 2,
            data: vec![0.0, 1.0, 0.0, 1.0],
        });
        assert!((t.height(0.0, 0.0) - 0.5).abs() < 1e-6);
        assert!((t.height(1.0, 1.0) - 1.0).abs() < 1e-6);
        assert_eq!(t.height(1.5, 0.0), 0.0);
        let v = Tip::Vector(Image {
            width: 1,
            height: 1,
            data: vec![[0.5, 0.0, 1.0]],
        });
        assert_eq!(v.vector(0.0, 0.0), DVec3::new(0.5, 0.0, 1.0));
        assert_eq!(v.height(0.3, -0.2), 1.0);
    }

    #[test]
    fn made_alphas_and_files_read_back() {
        for name in MADE {
            let Some(Tip::Alpha(img)) = made(name) else {
                panic!("{name}");
            };
            assert!(img.data.iter().all(|x| (0.0..=1.0).contains(x)));
            assert!(
                img.data.iter().any(|&x| x > 0.5) && img.data.iter().any(|&x| x < 0.5),
                "{name}"
            );
        }
        // A PNG written here reads back.
        let dir = std::env::temp_dir().join(format!("sculptwerks-alpha-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ramp.png");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 4, 1);
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[0, 85, 170, 255])
                .unwrap();
        }
        let Tip::Alpha(img) = read(&path).unwrap() else {
            panic!("an alpha");
        };
        assert_eq!((img.width, img.height), (4, 1));
        assert!((img.data[3] - 1.0).abs() < 1e-6 && img.data[0] == 0.0);
        // An EXR written here reads back as vectors.
        let exr_path = dir.join("bump.exr");
        exr::prelude::write_rgb_file(&exr_path, 2, 2, |x, y| {
            (x as f32 * 0.5, y as f32 * 0.25, 1.0f32)
        })
        .unwrap();
        let Tip::Vector(img) = read(&exr_path).unwrap() else {
            panic!("a vector map");
        };
        assert_eq!(img.data[3], [0.5, 0.25, 1.0]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(read(Path::new("x.jpg")).is_err());
    }

    #[test]
    fn the_made_vector_maps_rise_overhang_and_write_and_read_back() {
        let Some(Tip::Vector(horn)) = made("Horn") else {
            panic!("Horn is a vector map");
        };
        let h = Tip::Vector(horn.clone());
        // The middle rises 1.5 radii and leans 0.6 toward +u; the rim and
        // beyond stay put.
        let mid = h.vector(0.0, 0.0);
        assert!(
            (mid.z - 1.5).abs() < 0.02 && (mid.x - 0.6).abs() < 0.02,
            "{mid}"
        );
        assert_eq!(h.vector(0.7, 0.0), DVec3::ZERO);
        let Some(cap) = made("Cap") else {
            panic!("Cap");
        };
        // Under the cap's rim a point lies inside of one on top of it,
        // higher up the stem: the overhang a height map cannot make.
        let at = |rho: f64| {
            let d = cap.vector(rho, 0.0);
            (rho + d.x, d.z)
        };
        let rim = at(0.6 * 0.33);
        let under = at(0.6 * 0.45);
        assert!(under.0 < rim.0 && under.1 > 0.4, "{rim:?} {under:?}");
        assert_eq!(cap.vector(0.0, 0.9), DVec3::ZERO);
        assert!(is_vector_name("Cap") && is_vector_name("mine.EXR"));
        assert!(!is_vector_name("Rings") && !is_vector_name("a.png"));
        let dir = std::env::temp_dir().join(format!("sculptwerks-vdm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("horn.exr");
        write_exr(&path, &horn).unwrap();
        let Tip::Vector(back) = read(&path).unwrap() else {
            panic!("a vector map");
        };
        assert_eq!(back, horn);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
