//! # werks-input
//!
//! SculptWerks — pen and tablet input | v0.0.6 | Friday 13 November 2026
//!
//! The pen, read directly (production notes §4.3): winit keeps the window
//! and keyboard, but its pen support has no pressure, tilt or device
//! ranges.
//!
//! * [`x11`] — XInput2 on X11 through `x11rb`: every sample with its
//!   timestamp at sub-pixel position, pressure, tilt, eraser and buttons,
//!   and each device's reported ranges. Axes are found by their labels
//!   (`Abs Pressure`, `Abs Tilt X`, `Abs Tilt Y`, as both the Wacom and the
//!   libinput X drivers name them), so no tablet model is assumed.
//! * Stroke processing between pen and brush, each a small piece with no
//!   I/O: [`curve`] (the pressure curve), [`stabilizer`], [`spacing`] (dabs
//!   from the full sample stream), [`jitter`] (the hover-jitter filter) and
//!   [`calibration`] (per device).
//!
//! The Wayland tablet protocol waits for a build that can be tested on a
//! Wayland session; under XWayland the X11 reader serves.

pub mod calibration;
pub mod curve;
pub mod jitter;
pub mod spacing;
pub mod stabilizer;
#[cfg(target_os = "linux")]
pub mod x11;

/// What made a sample.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tool {
    /// A pen tip.
    #[default]
    Pen,
    /// A pen's eraser end (its own device under both X drivers).
    Eraser,
    /// The mouse, standing in for a pen at full pressure.
    Mouse,
}

/// One pen sample, as the device reported it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    /// The server's time, in milliseconds.
    pub time_ms: u32,
    /// Position in the window, in physical pixels, sub-pixel.
    pub x: f64,
    /// Position in the window, in physical pixels, sub-pixel.
    pub y: f64,
    /// Pressure, 0 to 1 over the device's reported range; 0 when hovering.
    pub pressure: f32,
    /// Tilt, −1 to 1 over the device's reported ranges, X then Y; 0 where
    /// the device has none.
    pub tilt: [f32; 2],
    /// Pen, eraser or mouse.
    pub tool: Tool,
    /// Buttons held, bit `n − 1` for button `n` (1 the tip, 2 and 3 the
    /// side buttons, as the drivers number them).
    pub buttons: u32,
    /// The device's XInput2 id; 0 for the mouse.
    pub device: u16,
}

impl Sample {
    /// A mouse sample at `(x, y)`: full pressure while `down`.
    pub fn mouse(time_ms: u32, x: f64, y: f64, down: bool) -> Self {
        Self {
            time_ms,
            x,
            y,
            pressure: if down { 1.0 } else { 0.0 },
            tool: Tool::Mouse,
            buttons: u32::from(down),
            ..Self::default()
        }
    }

    /// The tip touches.
    pub fn touching(&self) -> bool {
        self.buttons & 1 != 0 || self.pressure > 0.0
    }
}

/// One axis as the device reports it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    /// Lowest value.
    pub min: f64,
    /// Highest value.
    pub max: f64,
    /// Units per metre (positions) or as the driver gives it; 0 if unknown.
    pub resolution: u32,
}

impl Axis {
    /// `v` as 0 to 1 over the range.
    pub fn unit(&self, v: f64) -> f32 {
        if self.max > self.min {
            ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    /// `v` as −1 to 1 over the range, 0 at its middle.
    pub fn signed(&self, v: f64) -> f32 {
        self.unit(v) * 2.0 - 1.0
    }
}

/// A pen device and its reported ranges.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// The XInput2 id.
    pub id: u16,
    /// The name the driver gives it.
    pub name: String,
    /// Pen or eraser, by its name.
    pub tool: Tool,
    /// The valuator numbers and ranges: position X and Y, pressure, tilt X
    /// and Y, where the device has them.
    pub x: Option<(u16, Axis)>,
    /// See [`Device::x`].
    pub y: Option<(u16, Axis)>,
    /// See [`Device::x`].
    pub pressure: Option<(u16, Axis)>,
    /// See [`Device::x`].
    pub tilt_x: Option<(u16, Axis)>,
    /// See [`Device::x`].
    pub tilt_y: Option<(u16, Axis)>,
}

impl Device {
    /// A one-line summary of the ranges, as the Pen window shows it.
    pub fn summary(&self) -> String {
        let range = |a: &Option<(u16, Axis)>| {
            a.map_or_else(
                || "none".to_owned(),
                |(_, a)| format!("{}–{}", a.min, a.max),
            )
        };
        let mut s = format!("Pressure {}", range(&self.pressure));
        if self.tilt_x.is_some() || self.tilt_y.is_some() {
            s += &format!(" · Tilt {} / {}", range(&self.tilt_x), range(&self.tilt_y));
        }
        if let Some((_, x)) = self.x
            && x.resolution > 0
        {
            s += &format!(" · {} Lines/mm", x.resolution / 1000);
        }
        s
    }
}

/// The tool a device's name says: an eraser when it says so.
pub fn tool_of(name: &str) -> Tool {
    if name.to_ascii_lowercase().contains("eraser") {
        Tool::Eraser
    } else {
        Tool::Pen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_and_tools() {
        let a = Axis {
            min: 0.0,
            max: 65535.0,
            resolution: 0,
        };
        assert_eq!(a.unit(65535.0), 1.0);
        assert_eq!(a.unit(-3.0), 0.0);
        let t = Axis {
            min: -64.0,
            max: 63.0,
            resolution: 0,
        };
        assert!((t.signed(-0.5)).abs() < 0.01);
        assert_eq!(tool_of("Wacom Intuos S Pen Eraser (0)"), Tool::Eraser);
        assert_eq!(tool_of("HUION Huion Tablet Pen (0)"), Tool::Pen);
        let m = Sample::mouse(5, 1.5, 2.5, true);
        assert!(m.touching() && m.pressure == 1.0 && m.tool == Tool::Mouse);
        assert!(!Sample::mouse(5, 0.0, 0.0, false).touching());
    }
}
