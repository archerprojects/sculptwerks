//! SculptWerks — the Pen window | v0.0.7 | Friday 13 November 2026
//!
//! Edit → Pen… (production notes §4.3, M02): the pen devices found and
//! their reported ranges, each device's calibration, the pressure curve, the
//! stabilizer, the hover-jitter filter, and a test pad.
//!
//! * The **test pad** draws every sample the pen sent at its sub-pixel
//!   position (small dots), and the dabs a brush would get (circles sized by
//!   the response: calibration, then the pressure curve), spaced along the
//!   stabilized stroke (`werks_input::spacing`). A change to the curve shows
//!   on the next stroke, and the readout gives the last sample's figures.
//! * **No pen:** the mouse draws on the pad at full pressure.
//! * Samples come from `werks_input::x11` in the window's physical pixels;
//!   the pad works in egui points, so they are divided by the pixels per
//!   point.
//!
//! Pen buttons are shown in the readout; remapping them comes with the key
//! remap (M13).
//!
//! **To the canvas** (0.0.7): while the window is closed, the reader's
//! samples go to the canvas for brush strokes ([`PenPanel::poll`]), each
//! through the hover-jitter filter and with its pressure calibrated and
//! curved, as the pad's dabs get it. The curve editor serves the brushes'
//! falloff too ([`curve_editor`]).

use std::time::{Duration, Instant};

use egui::{Color32, Pos2, Rect, Sense, Stroke as Line, Ui, Vec2};
use werks_input::calibration::Calibration;
use werks_input::curve::PressureCurve;
use werks_input::jitter::HoverFilter;
use werks_input::spacing::{Dab, Spacer};
use werks_input::stabilizer::Stabilizer;
#[cfg(target_os = "linux")]
use werks_input::x11::{Message, Reader};
use werks_input::{Device, Sample, Tool};

use crate::settings::PenSettings;

/// How long after a pen sample the mouse is ignored on the pad: the pen
/// moves the pointer too.
const PEN_HOLDS_POINTER: Duration = Duration::from_millis(250);

/// One stroke on the pad: its samples and its dabs, in points.
#[derive(Debug, Default)]
struct PadStroke {
    samples: Vec<Pos2>,
    dabs: Vec<(Pos2, f32)>,
}

/// The stroke being drawn.
struct Drawing {
    stabilizer: Stabilizer,
    spacer: Spacer,
}

/// The Pen window's state, and the pen reader's end.
#[derive(Default)]
pub struct PenPanel {
    #[cfg(target_os = "linux")]
    reader: Option<Reader>,
    /// Why there is no pen reader, if there is none.
    failed: Option<String>,
    devices: Vec<Device>,
    /// Samples not yet taken by the pad.
    pending: Vec<Sample>,
    last: Option<(Sample, f32)>,
    last_pen: Option<Instant>,
    /// The device whose calibration is shown, by name.
    chosen: Option<String>,
    strokes: Vec<PadStroke>,
    drawing: Option<Drawing>,
    hover: HoverFilter,
    /// The hover-jitter filter for samples going to the canvas.
    canvas_hover: HoverFilter,
    canvas_threshold: f64,
    hovering: Option<Pos2>,
    /// The pad's dab size, in points.
    size: f32,
}

impl PenPanel {
    /// Takes the reader started on the window (none off X11).
    #[cfg(target_os = "linux")]
    pub fn set_reader(&mut self, reader: Option<Reader>) {
        if reader.is_none() {
            self.failed = Some("No X11 Window: The Pen Is Read On X11 Only".into());
        }
        self.reader = reader;
    }

    /// Takes what the reader sent. `keep` is whether the pad wants the
    /// samples (the window is open); the last is kept either way. Samples
    /// the pad does not take are returned for the canvas, through the
    /// hover-jitter filter, their pressure calibrated and curved.
    pub fn poll(&mut self, keep: bool, settings: &PenSettings, ppp: f32) -> Vec<Sample> {
        let mut out = Vec::new();
        #[cfg(target_os = "linux")]
        if let Some(reader) = &self.reader {
            for m in reader.drain() {
                match m {
                    Message::Devices(d) => {
                        self.devices = d;
                        self.failed = None;
                    }
                    Message::Sample(s) => {
                        self.last_pen = Some(Instant::now());
                        if keep {
                            self.pending.push(s);
                        } else {
                            let t = f64::from(settings.hover_jitter) * f64::from(ppp);
                            if self.canvas_threshold != t {
                                self.canvas_hover = HoverFilter::new(t);
                                self.canvas_threshold = t;
                            }
                            let mut s = self.canvas_hover.filter(s);
                            let r = self.pressure_of(&s, settings);
                            self.last = Some((s, r));
                            s.pressure = r;
                            out.push(s);
                        }
                    }
                    Message::Failed(why) => self.failed = Some(why),
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (settings, ppp);
        if !keep {
            self.pending.clear();
            self.drawing = None;
        }
        out
    }

    /// The response a brush gets from pen sample `s`: its device's
    /// calibration, then the curve.
    pub fn pressure_of(&self, s: &Sample, settings: &PenSettings) -> f32 {
        let calibration = self
            .devices
            .iter()
            .find(|d| d.id == s.device)
            .and_then(|d| settings.calibrations.get(&d.name))
            .copied()
            .unwrap_or_default();
        response_of(s, &calibration, &settings.curve)
    }

    /// The window. Returns whether a setting changed.
    pub fn window(&mut self, ui: &mut Ui, open: &mut bool, settings: &mut PenSettings) -> bool {
        let mut changed = false;
        if self.size == 0.0 {
            self.size = 24.0;
        }
        egui::Window::new("Pen")
            .open(open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ui.ctx().content_rect().center() - Vec2::new(330.0, 260.0))
            .show(ui.ctx(), |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(300.0);
                        changed |= self.devices_box(ui, settings);
                        ui.separator();
                        changed |=
                            curve_editor(ui, "Pressure Curve", &mut settings.curve, 200.0, true);
                        ui.separator();
                        changed |= stroke_controls(ui, settings, &mut self.size);
                    });
                    ui.separator();
                    ui.vertical(|ui| self.pad(ui, settings));
                });
            });
        changed
    }

    /// The devices and the chosen one's calibration.
    fn devices_box(&mut self, ui: &mut Ui, settings: &mut PenSettings) -> bool {
        ui.strong("Devices");
        if let Some(why) = &self.failed {
            ui.weak(why.as_str());
        }
        if self.devices.is_empty() {
            ui.weak("No Pen Found · The Mouse Draws At Full Pressure");
            return false;
        }
        for d in &self.devices {
            ui.label(&d.name)
                .on_hover_text(format!("XInput Device {}", d.id));
            ui.weak(d.summary());
        }
        let names: Vec<String> = self.devices.iter().map(|d| d.name.clone()).collect();
        let chosen = self
            .chosen
            .clone()
            .filter(|c| names.contains(c))
            .unwrap_or_else(|| names[0].clone());
        let mut pick = chosen.clone();
        egui::ComboBox::from_label("Calibrate")
            .selected_text(&pick)
            .width(200.0)
            .show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut pick, n.clone(), n);
                }
            });
        self.chosen = Some(pick.clone());
        let mut c = settings
            .calibrations
            .get(&pick)
            .copied()
            .unwrap_or_default();
        let before = c;
        ui.add(egui::Slider::new(&mut c.start, 0.0..=0.5).text("Response Starts"));
        ui.add(egui::Slider::new(&mut c.full, 0.3..=1.0).text("Full At"));
        ui.checkbox(&mut c.tilt, "Read Tilt");
        if c != before {
            settings.calibrations.insert(pick, c);
            return true;
        }
        false
    }

    /// The test pad, its readout and Clear.
    fn pad(&mut self, ui: &mut Ui, settings: &PenSettings) {
        ui.horizontal(|ui| {
            ui.strong("Test Pad");
            if ui.button("Clear").clicked() {
                self.strokes.clear();
            }
        });
        let (rect, response) = ui.allocate_exact_size(Vec2::new(360.0, 300.0), Sense::drag());
        let ppp = ui.ctx().pixels_per_point();
        let mut samples = std::mem::take(&mut self.pending);
        let pen_recent = self
            .last_pen
            .is_some_and(|t| t.elapsed() < PEN_HOLDS_POINTER);
        if !pen_recent && let Some(p) = response.interact_pointer_pos().or(response.hover_pos()) {
            let down = response.is_pointer_button_down_on();
            samples.push(Sample::mouse(
                0,
                f64::from(p.x * ppp),
                f64::from(p.y * ppp),
                down,
            ));
        }
        self.hover = HoverFilter::new(f64::from(settings.hover_jitter) * f64::from(ppp));
        for s in samples {
            self.take(s, rect, ppp, settings);
        }
        if !response.hovered() && !response.dragged() && !pen_recent {
            self.hovering = None;
        }
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
        painter.rect_stroke(
            rect,
            4.0,
            Line::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
            egui::StrokeKind::Inside,
        );
        let ink = visuals.text_color();
        for stroke in &self.strokes {
            for &(p, r) in &stroke.dabs {
                painter.circle_filled(p, (self.size * 0.5 * r).max(0.3), ink.gamma_multiply(0.18));
            }
            for &p in &stroke.samples {
                painter.circle_filled(p, 1.0, Color32::from_rgb(230, 120, 30));
            }
        }
        if let Some(p) = self.hovering {
            painter.circle_stroke(p, self.size * 0.5, Line::new(1.0, ink.gamma_multiply(0.6)));
        }
        let readout = match &self.last {
            Some((s, r)) => format!(
                "x {:.2} · y {:.2} · Pressure {:.3} → {:.3}\nTilt {:+.2} / {:+.2} · {} · Buttons {:03b}",
                s.x,
                s.y,
                s.pressure,
                r,
                s.tilt[0],
                s.tilt[1],
                match s.tool {
                    Tool::Pen => "Pen",
                    Tool::Eraser => "Eraser",
                    Tool::Mouse => "Mouse",
                },
                s.buttons
            ),
            None => "Draw On The Pad".to_owned(),
        };
        ui.monospace(readout);
        if self.drawing.is_some() || pen_recent {
            ui.ctx().request_repaint();
        }
    }

    /// One sample onto the pad: a stroke starts, goes on or ends.
    fn take(&mut self, s: Sample, rect: Rect, ppp: f32, settings: &PenSettings) {
        let calibration = self
            .devices
            .iter()
            .find(|d| d.id == s.device)
            .and_then(|d| settings.calibrations.get(&d.name))
            .copied()
            .unwrap_or_default();
        let s = self.hover.filter(s);
        let response = response_of(&s, &calibration, &settings.curve);
        let mut shown = s;
        shown.tilt = calibration.tilt(s.tilt);
        self.last = Some((shown, response));
        let at = Pos2::new((s.x / f64::from(ppp)) as f32, (s.y / f64::from(ppp)) as f32);
        let inside = rect.contains(at);
        self.hovering = inside.then_some(at);
        if !s.touching() || (!inside && self.drawing.is_none()) {
            self.drawing = None;
            return;
        }
        let px = [s.x, s.y];
        let mut dabs = Vec::new();
        let drawing = match &mut self.drawing {
            Some(d) => d,
            None => {
                let mut d = Drawing {
                    stabilizer: Stabilizer::new(settings.stabilizer),
                    spacer: Spacer::new(
                        f64::from(self.size * ppp * settings.spacing / 100.0).max(0.25),
                    ),
                };
                d.stabilizer.start(px);
                self.strokes.push(PadStroke::default());
                self.drawing.insert(d)
            }
        };
        let steady = drawing.stabilizer.follow(px);
        let mut dab_sample = s;
        dab_sample.x = steady[0];
        dab_sample.y = steady[1];
        dab_sample.pressure = response;
        drawing.spacer.push(dab_sample, &mut dabs);
        if let Some(stroke) = self.strokes.last_mut() {
            stroke.samples.push(at);
            stroke.dabs.extend(dabs.iter().map(|d: &Dab| {
                (
                    Pos2::new((d.x / f64::from(ppp)) as f32, (d.y / f64::from(ppp)) as f32),
                    d.pressure,
                )
            }));
        }
    }
}

/// The response a brush gets from sample `s`: calibrated, then curved.
pub fn response_of(s: &Sample, calibration: &Calibration, curve: &PressureCurve) -> f32 {
    if s.tool == Tool::Mouse {
        return if s.touching() { curve.eval(1.0) } else { 0.0 };
    }
    curve.eval(calibration.pressure(s.pressure))
}

/// The stabilizer, hover-jitter, spacing and pad size controls.
fn stroke_controls(ui: &mut Ui, settings: &mut PenSettings, size: &mut f32) -> bool {
    let before = (settings.stabilizer, settings.hover_jitter, settings.spacing);
    ui.strong("Stroke");
    ui.checkbox(&mut settings.stabilizer.on, "Stabilizer");
    ui.add_enabled(
        settings.stabilizer.on,
        egui::Slider::new(&mut settings.stabilizer.strength, 0.0..=0.95).text("Strength"),
    );
    ui.add_enabled(
        settings.stabilizer.on,
        egui::Slider::new(&mut settings.stabilizer.distance, 0.0..=60.0)
            .text("Distance")
            .suffix(" px"),
    );
    ui.add(
        egui::Slider::new(&mut settings.hover_jitter, 0.0..=5.0)
            .text("Hover Jitter")
            .suffix(" px"),
    );
    ui.add(
        egui::Slider::new(&mut settings.spacing, 2.0..=100.0)
            .text("Dab Spacing")
            .suffix(" %"),
    );
    ui.add(egui::Slider::new(size, 4.0..=80.0).text("Pad Dab Size"));
    before != (settings.stabilizer, settings.hover_jitter, settings.spacing)
}

/// The pressure-curve editor: drag a point to move it, double-click to add
/// one, right-click a point to remove it (the ends stay). Returns whether
/// the curve changed.
pub fn curve_editor(
    ui: &mut Ui,
    title: &str,
    curve: &mut PressureCurve,
    size: f32,
    pressure_presets: bool,
) -> bool {
    ui.horizontal_wrapped(|ui| {
        ui.strong(title);
        ui.weak("Drag · Double-Click Adds · Right-Click Removes");
    });
    let mut changed = false;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let to_screen = |p: [f32; 2]| {
        Pos2::new(
            rect.left() + p[0] * rect.width(),
            rect.bottom() - p[1] * rect.height(),
        )
    };
    let from_screen = |q: Pos2| {
        [
            ((q.x - rect.left()) / rect.width()).clamp(0.0, 1.0),
            ((rect.bottom() - q.y) / rect.height()).clamp(0.0, 1.0),
        ]
    };
    let n = curve.points.len();
    let mut remove = None;
    for i in 0..n {
        let at = to_screen(curve.points[i]);
        let handle = Rect::from_center_size(at, Vec2::splat(12.0));
        let r = ui.interact(handle, response.id.with(i), Sense::click_and_drag());
        if r.dragged()
            && let Some(q) = r.interact_pointer_pos()
        {
            let mut p = from_screen(q);
            if i == 0 {
                p[0] = 0.0;
            } else if i == n - 1 {
                p[0] = 1.0;
            } else {
                let lo = curve.points[i - 1][0] + 0.01;
                let hi = curve.points[i + 1][0] - 0.01;
                p[0] = p[0].clamp(lo, hi.max(lo));
            }
            curve.points[i] = p;
            changed = true;
        }
        if r.secondary_clicked() && i > 0 && i < n - 1 {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        curve.points.remove(i);
        changed = true;
    }
    if response.double_clicked()
        && let Some(q) = response.interact_pointer_pos()
    {
        curve.points.push(from_screen(q));
        changed = true;
    }
    if changed {
        curve.tidy();
    }
    let painter = ui.painter_at(rect.expand(6.0));
    let visuals = ui.visuals();
    painter.rect_filled(rect, 2.0, visuals.extreme_bg_color);
    let grid = Line::new(1.0, visuals.widgets.noninteractive.bg_stroke.color);
    for k in 1..4 {
        let t = k as f32 / 4.0;
        painter.line_segment([to_screen([t, 0.0]), to_screen([t, 1.0])], grid);
        painter.line_segment([to_screen([0.0, t]), to_screen([1.0, t])], grid);
    }
    let line: Vec<Pos2> = (0..=64)
        .map(|k| {
            let x = k as f32 / 64.0;
            to_screen([x, curve.eval(x)])
        })
        .collect();
    painter.add(egui::Shape::line(
        line,
        Line::new(2.0, visuals.selection.bg_fill),
    ));
    for p in &curve.points {
        painter.circle_filled(to_screen(*p), 4.5, visuals.text_color());
    }
    if !pressure_presets {
        return changed;
    }
    ui.horizontal(|ui| {
        if ui.button("Straight").clicked() {
            *curve = PressureCurve::default();
            changed = true;
        }
        if ui.button("Soft").clicked() {
            curve.points = vec![[0.0, 0.0], [0.3, 0.55], [1.0, 1.0]];
            changed = true;
        }
        if ui.button("Firm").clicked() {
            curve.points = vec![[0.0, 0.0], [0.6, 0.35], [1.0, 1.0]];
            changed = true;
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_changes_the_response() {
        let pen = Sample {
            pressure: 0.3,
            buttons: 1,
            ..Sample::default()
        };
        let straight = PressureCurve::default();
        let soft = PressureCurve {
            points: vec![[0.0, 0.0], [0.3, 0.55], [1.0, 1.0]],
        };
        let c = Calibration::default();
        assert!((response_of(&pen, &c, &straight) - 0.3).abs() < 1e-6);
        assert!((response_of(&pen, &c, &soft) - 0.55).abs() < 1e-6);
        let stiff = Calibration {
            start: 0.0,
            full: 0.6,
            tilt: true,
        };
        assert!((response_of(&pen, &stiff, &straight) - 0.5).abs() < 1e-6);
        let mouse = Sample::mouse(0, 1.0, 1.0, true);
        assert_eq!(response_of(&mouse, &c, &straight), 1.0);
    }

    #[test]
    fn the_pad_keeps_every_sample_and_spaces_dabs() {
        let ctx = egui::Context::default();
        let mut panel = PenPanel {
            size: 20.0,
            ..PenPanel::default()
        };
        let settings = PenSettings::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0));
        let _ = ctx;
        // Six samples, sub-pixel, unevenly apart, the tip down.
        for (i, x) in [10.25, 10.75, 13.5, 13.6, 20.0, 31.125].iter().enumerate() {
            let s = Sample {
                time_ms: i as u32,
                x: *x,
                y: 50.5,
                pressure: 0.5,
                buttons: 1,
                device: 12,
                ..Sample::default()
            };
            panel.take(s, rect, 1.0, &settings);
        }
        let stroke = &panel.strokes[0];
        assert_eq!(stroke.samples.len(), 6, "every sample kept");
        assert_eq!(stroke.samples[5], Pos2::new(31.125, 50.5), "sub-pixel");
        // Spacing 10 % of 20 points: a dab every 2 px over 20.875 px.
        assert_eq!(stroke.dabs.len(), 11);
        // Lifting the tip ends the stroke; the next touch starts another.
        let lift = Sample {
            x: 32.0,
            y: 50.5,
            ..Sample::default()
        };
        panel.take(lift, rect, 1.0, &settings);
        assert!(panel.drawing.is_none());
        let again = Sample {
            x: 40.0,
            y: 60.0,
            pressure: 0.2,
            buttons: 1,
            ..Sample::default()
        };
        panel.take(again, rect, 1.0, &settings);
        assert_eq!(panel.strokes.len(), 2);
    }
}
