//! SculptWerks — Export Canvas Image | v0.0.35 | Monday 30 November 2026
//!
//! A picture of the canvas as PNG or JPG (SD-SW-008), kept free of the
//! app. The scene is rendered afresh at the size asked
//! ([`crate::renderer::CanvasRenderer::read_image`]), so 2× and 4× are new
//! renders, not upscales; this module settles the size and the background
//! and writes the file's bytes.
//!
//! | Option | Values |
//! |---|---|
//! | Size | Canvas size, 2×, 4×, Custom (W × H px) |
//! | Background | As on canvas, White, Transparent (PNG only) |
//! | Overlays | Off by default: the selection, hover and sculpt mask left out |
//! | JPG quality | 92 by default |
//!
//! A size beyond the GPU's largest texture is refused, naming the limit.

/// JPG quality to start with.
pub const DEFAULT_QUALITY: u8 = 92;

/// The image's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// The canvas's own size in pixels.
    Canvas,
    /// Twice it each way.
    Double,
    /// Four times it each way.
    Quadruple,
    /// Width and height typed, pixels.
    Custom(u32, u32),
}

impl Size {
    /// The size in pixels for a canvas of `canvas` pixels, or why not: 0
    /// across, or beyond `max` (the GPU's largest texture side).
    pub fn pixels(self, canvas: (u32, u32), max: u32) -> Result<(u32, u32), String> {
        let (w, h) = match self {
            Size::Canvas => canvas,
            Size::Double => (canvas.0 * 2, canvas.1 * 2),
            Size::Quadruple => (canvas.0 * 4, canvas.1 * 4),
            Size::Custom(w, h) => (w, h),
        };
        if w == 0 || h == 0 {
            return Err("The Image Has No Size".into());
        }
        if w > max || h > max {
            return Err(format!(
                "Larger Than This GPU Draws: {max} px A Side At Most"
            ));
        }
        Ok((w, h))
    }
}

/// The image's background.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    /// As the canvas shows it.
    AsCanvas,
    /// White.
    White,
    /// None: alpha 0 where nothing is drawn (PNG only).
    Transparent,
}

impl Background {
    /// The renderer's clear colour (linear RGBA) for the canvas's own
    /// `canvas` background.
    pub fn clear(self, canvas: [f32; 4]) -> [f32; 4] {
        match self {
            Background::AsCanvas => canvas,
            Background::White => [1.0, 1.0, 1.0, 1.0],
            Background::Transparent => [canvas[0], canvas[1], canvas[2], 0.0],
        }
    }
}

/// The file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    /// PNG, lossless, with alpha.
    Png,
    /// JPG at a quality, no alpha.
    Jpg(u8),
}

/// `rgba` (`width × height`, sRGB, rows top first) as the bytes of a file
/// of `format`. JPG drops the alpha, over white.
pub fn encode(
    rgba: &[u8],
    width: u32,
    height: u32,
    format: ImageFormat,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    match format {
        ImageFormat::Png => {
            let mut e = png::Encoder::new(&mut out, width, height);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            let mut w = e.write_header().map_err(|e| e.to_string())?;
            w.write_image_data(rgba).map_err(|e| e.to_string())?;
            w.finish().map_err(|e| e.to_string())?;
        }
        ImageFormat::Jpg(quality) => {
            let rgb: Vec<u8> = rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| {
                    let a = u16::from(p[3]);
                    [0, 1, 2].map(|k| ((u16::from(p[k]) * a + 255 * (255 - a)) / 255) as u8)
                })
                .collect();
            let (w, h) = (
                u16::try_from(width).map_err(|_| "JPG Is At Most 65535 px A Side")?,
                u16::try_from(height).map_err(|_| "JPG Is At Most 65535 px A Side")?,
            );
            jpeg_encoder::Encoder::new(&mut out, quality.clamp(1, 100))
                .encode(&rgb, w, h, jpeg_encoder::ColorType::Rgb)
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_the_limit() {
        assert_eq!(Size::Canvas.pixels((1280, 800), 8192), Ok((1280, 800)));
        assert_eq!(Size::Quadruple.pixels((1280, 800), 8192), Ok((5120, 3200)));
        assert!(Size::Quadruple.pixels((2560, 1600), 8192).is_err());
        assert!(Size::Custom(0, 10).pixels((1, 1), 8192).is_err());
        assert_eq!(Background::Transparent.clear([0.2, 0.3, 0.4, 1.0])[3], 0.0);
    }

    #[test]
    fn png_and_jpg_read_back() {
        // 2 × 2: red, green, blue, and a clear pixel.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 9, 9, 9, 0];
        let bytes = encode(&rgba, 2, 2, ImageFormat::Png).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut back = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut back).unwrap();
        assert_eq!(back, rgba, "lossless, alpha kept");
        let jpg = encode(&rgba, 2, 2, ImageFormat::Jpg(DEFAULT_QUALITY)).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8], "a JPG start");
        assert_eq!(&jpg[jpg.len() - 2..], &[0xFF, 0xD9], "and end");
    }
}
