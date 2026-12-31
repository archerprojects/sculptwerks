//! SculptWerks — the pen on X11 | v0.0.6 | Friday 13 November 2026
//!
//! XInput2 through `x11rb`, pure Rust (production notes §4.3). A thread of
//! its own opens its own connection to the X server, finds the pen devices
//! and listens for their events on the SculptWerks window, sending each
//! sample back as it comes ([`Reader::drain`]), every one kept.
//!
//! * **Pens** are the slave pointer devices with a valuator labelled
//!   `Abs Pressure`; `Abs X`, `Abs Y`, `Abs Tilt X` and `Abs Tilt Y` are
//!   found the same way. These are the labels both the Wacom and the
//!   libinput X drivers give, so no tablet model is assumed; each axis's
//!   range and resolution are the device's own. A device whose name says
//!   "eraser" is the eraser end. Devices plugged in or taken out are found
//!   again (the hierarchy event).
//! * **Samples** take the window position from the event's 16.16
//!   fixed-point coordinates, so sub-pixel; an event lists only the
//!   valuators that changed, so the others keep their last values.
//! * **Buttons:** X lets one client at a time select button events on a
//!   window, and the window's own toolkit may hold them; the reader asks,
//!   and when refused reads the buttons held from the motion events, which
//!   carry them.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{
    self, ButtonPressEvent, ConnectionExt as _, DeviceClassData, DeviceType, EventMask, Fp3232,
    XIEventMask,
};
use x11rb::protocol::xproto::ConnectionExt as _;

use crate::{Axis, Device, Sample, tool_of};

/// XInput2's "every device".
const ALL_DEVICES: u16 = 0;

/// What the reader sends back.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The pen devices found, again whenever they change.
    Devices(Vec<Device>),
    /// One sample.
    Sample(Sample),
    /// The reader stopped, and why (no X server, no XInput2).
    Failed(String),
}

/// The reader's end in the application.
pub struct Reader {
    receive: Receiver<Message>,
}

impl Reader {
    /// Everything sent since the last call, in order.
    pub fn drain(&self) -> Vec<Message> {
        self.receive.try_iter().collect()
    }
}

/// Starts reading the pen on X11 window `window`; `wake` is called after
/// each message is sent, to wake the event loop.
pub fn start(window: u32, wake: impl Fn() + Send + 'static) -> Reader {
    let (send, receive) = channel();
    let spawned = std::thread::Builder::new()
        .name("pen".into())
        .spawn(move || {
            if let Err(why) = run(window, &send, &wake) {
                log::warn!("pen: {why}");
                let _ = send.send(Message::Failed(why));
                wake();
            }
        });
    if let Err(e) = spawned {
        log::warn!("pen: no thread: {e}");
    }
    Reader { receive }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// The reader's loop: never returns while the connection holds.
fn run(window: u32, send: &Sender<Message>, wake: &dyn Fn()) -> Result<(), String> {
    let (conn, screen) = x11rb::connect(None).map_err(text)?;
    if conn
        .extension_information(xinput::X11_EXTENSION_NAME)
        .map_err(text)?
        .is_none()
    {
        return Err("the X server has no XInput extension".into());
    }
    let v = conn
        .xinput_xi_query_version(2, 2)
        .map_err(text)?
        .reply()
        .map_err(text)?;
    if v.major_version < 2 {
        return Err(format!(
            "XInput {}.{}: XInput 2 is needed",
            v.major_version, v.minor_version
        ));
    }
    let root = conn.setup().roots[screen].root;
    conn.xinput_xi_select_events(
        root,
        &[EventMask {
            deviceid: ALL_DEVICES,
            mask: vec![XIEventMask::HIERARCHY],
        }],
    )
    .map_err(text)?
    .check()
    .map_err(text)?;
    let mut decoder = Decoder::default();
    let mut names = HashMap::new();
    let mut buttons_refused = false;
    scan(
        &conn,
        window,
        &mut decoder,
        &mut names,
        &mut buttons_refused,
    )?;
    let _ = send.send(Message::Devices(decoder.devices()));
    wake();
    loop {
        let event = conn.wait_for_event().map_err(text)?;
        let sample = match &event {
            Event::XinputMotion(e) => decoder.decode(e, Kind::Motion),
            Event::XinputButtonPress(e) => decoder.decode(e, Kind::Press),
            Event::XinputButtonRelease(e) => decoder.decode(e, Kind::Release),
            Event::XinputHierarchy(_) | Event::XinputDeviceChanged(_) => {
                scan(
                    &conn,
                    window,
                    &mut decoder,
                    &mut names,
                    &mut buttons_refused,
                )?;
                let _ = send.send(Message::Devices(decoder.devices()));
                wake();
                None
            }
            _ => None,
        };
        if let Some(s) = sample {
            if send.send(Message::Sample(s)).is_err() {
                return Ok(());
            }
            wake();
        }
    }
}

/// Finds the pen devices and selects their events on `window`.
fn scan(
    conn: &impl Connection,
    window: u32,
    decoder: &mut Decoder,
    names: &mut HashMap<u32, String>,
    buttons_refused: &mut bool,
) -> Result<(), String> {
    let reply = conn
        .xinput_xi_query_device(ALL_DEVICES)
        .map_err(text)?
        .reply()
        .map_err(text)?;
    let mut found = Vec::new();
    for info in &reply.infos {
        if info.type_ != DeviceType::SLAVE_POINTER || !info.enabled {
            continue;
        }
        let mut valuators = Vec::new();
        for class in &info.classes {
            if let DeviceClassData::Valuator(v) = &class.data {
                let label = match names.get(&v.label) {
                    Some(l) => l.clone(),
                    None => {
                        let l = atom_name(conn, v.label);
                        names.insert(v.label, l.clone());
                        l
                    }
                };
                valuators.push(Valuator {
                    number: v.number,
                    label,
                    axis: Axis {
                        min: fp3232(v.min),
                        max: fp3232(v.max),
                        resolution: v.resolution,
                    },
                });
            }
        }
        let name = String::from_utf8_lossy(&info.name).into_owned();
        if let Some(d) = device_from(info.deviceid, &name, &valuators) {
            found.push(d);
        }
    }
    let ids: Vec<u16> = found.iter().map(|d| d.id).collect();
    log::info!(
        "pen: {} device(s): {}",
        found.len(),
        found
            .iter()
            .map(|d| format!("{} ({})", d.name, d.summary()))
            .collect::<Vec<_>>()
            .join("; ")
    );
    decoder.set_devices(found);
    if ids.is_empty() {
        return Ok(());
    }
    let select = |mask: XIEventMask| {
        let masks: Vec<EventMask> = ids
            .iter()
            .map(|&id| EventMask {
                deviceid: id,
                mask: vec![mask],
            })
            .collect();
        conn.xinput_xi_select_events(window, &masks)
            .map_err(text)
            .and_then(|c| c.check().map_err(text))
    };
    let motion = XIEventMask::MOTION;
    if !*buttons_refused {
        let all = motion | XIEventMask::BUTTON_PRESS | XIEventMask::BUTTON_RELEASE;
        if let Err(why) = select(all) {
            log::info!("pen: button events held by another client ({why}); read from motion");
            *buttons_refused = true;
        }
    }
    if *buttons_refused {
        select(motion)?;
    }
    Ok(())
}

/// An atom's name, empty if the server will not say.
fn atom_name(conn: &impl Connection, atom: u32) -> String {
    if atom == 0 {
        return String::new();
    }
    conn.get_atom_name(atom)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|r| String::from_utf8_lossy(&r.name).into_owned())
        .unwrap_or_default()
}

/// An XInput2 32.32 fixed-point number.
fn fp3232(v: Fp3232) -> f64 {
    f64::from(v.integral) + f64::from(v.frac) / 4_294_967_296.0
}

/// A valuator as the server describes it.
#[derive(Debug, Clone)]
struct Valuator {
    number: u16,
    label: String,
    axis: Axis,
}

/// The pen device `id` called `name` with `valuators`, or `None` for a
/// device with no pressure (a mouse, a touchpad).
fn device_from(id: u16, name: &str, valuators: &[Valuator]) -> Option<Device> {
    let find = |label: &str| {
        valuators
            .iter()
            .find(|v| v.label == label)
            .map(|v| (v.number, v.axis))
    };
    let pressure = find("Abs Pressure")?;
    Some(Device {
        id,
        name: name.to_owned(),
        tool: tool_of(name),
        x: find("Abs X"),
        y: find("Abs Y"),
        pressure: Some(pressure),
        tilt_x: find("Abs Tilt X"),
        tilt_y: find("Abs Tilt Y"),
    })
}

/// Which event a sample came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Motion,
    Press,
    Release,
}

/// Turns events into samples, keeping each device's last valuator values.
#[derive(Debug, Default)]
struct Decoder {
    devices: Vec<Device>,
    last: HashMap<u16, HashMap<u16, f64>>,
}

impl Decoder {
    /// The pen devices now; values of devices still there are kept.
    fn set_devices(&mut self, devices: Vec<Device>) {
        self.last
            .retain(|id, _| devices.iter().any(|d| d.id == *id));
        self.devices = devices;
    }

    fn devices(&self) -> Vec<Device> {
        self.devices.clone()
    }

    /// The sample event `e` gives, if it came from a pen device itself (not
    /// its master's copy).
    fn decode(&mut self, e: &ButtonPressEvent, kind: Kind) -> Option<Sample> {
        if e.deviceid != e.sourceid {
            return None;
        }
        let device = self.devices.iter().find(|d| d.id == e.sourceid)?;
        let last = self.last.entry(device.id).or_default();
        let mut values = e.axisvalues.iter();
        for (w, word) in e.valuator_mask.iter().enumerate() {
            for bit in 0..32 {
                if word & (1 << bit) != 0
                    && let Some(v) = values.next()
                {
                    last.insert((w * 32 + bit) as u16, fp3232(*v));
                }
            }
        }
        let read = |a: &Option<(u16, Axis)>, signed: bool| {
            a.and_then(|(n, axis)| {
                last.get(&n)
                    .map(|&v| if signed { axis.signed(v) } else { axis.unit(v) })
            })
            .unwrap_or(0.0)
        };
        // The mask holds button n at bit n, as before the event.
        let mut held = e.button_mask.first().copied().unwrap_or(0) >> 1;
        let bit = 1u32.checked_shl(e.detail.saturating_sub(1)).unwrap_or(0);
        match kind {
            Kind::Press => held |= bit,
            Kind::Release => held &= !bit,
            Kind::Motion => {}
        }
        Some(Sample {
            time_ms: e.time,
            x: f64::from(e.event_x) / 65536.0,
            y: f64::from(e.event_y) / 65536.0,
            pressure: read(&device.pressure, false),
            tilt: [read(&device.tilt_x, true), read(&device.tilt_y, true)],
            tool: device.tool,
            buttons: held,
            device: device.id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tablet pen as the libinput driver describes it.
    fn intuos() -> Device {
        let v = |number, label: &str, min, max, resolution| Valuator {
            number,
            label: label.into(),
            axis: Axis {
                min,
                max,
                resolution,
            },
        };
        device_from(
            12,
            "Wacom Intuos S Pen (0)",
            &[
                v(0, "Abs X", 0.0, 15200.0, 100_000),
                v(1, "Abs Y", 0.0, 9500.0, 100_000),
                v(2, "Abs Pressure", 0.0, 65535.0, 0),
                v(3, "Abs Tilt X", -64.0, 63.0, 57),
                v(4, "Abs Tilt Y", -64.0, 63.0, 57),
            ],
        )
        .unwrap()
    }

    fn fp(v: f64) -> Fp3232 {
        let integral = v.floor();
        Fp3232 {
            integral: integral as i32,
            frac: ((v - integral) * 4_294_967_296.0) as u32,
        }
    }

    #[test]
    fn a_pen_is_found_by_its_labels_and_its_ranges_read() {
        let d = intuos();
        assert_eq!(d.pressure.unwrap().1.max, 65535.0, "the reported range");
        assert_eq!(d.tilt_x.unwrap().1.min, -64.0);
        assert_eq!(d.tool, crate::Tool::Pen);
        assert!(d.summary().starts_with("Pressure 0–65535 · Tilt"));
        let mouse = device_from(
            9,
            "PixArt USB Optical Mouse",
            &[Valuator {
                number: 0,
                label: "Rel X".into(),
                axis: Axis {
                    min: -1.0,
                    max: -1.0,
                    resolution: 0,
                },
            }],
        );
        assert!(mouse.is_none());
        assert_eq!(fp3232(fp(-3.25)), -3.25);
    }

    #[test]
    fn samples_keep_sub_pixel_positions_and_unchanged_valuators() {
        let mut dec = Decoder::default();
        dec.set_devices(vec![intuos()]);
        let mut e = ButtonPressEvent {
            deviceid: 12,
            sourceid: 12,
            time: 1000,
            // 100.25, 40.5 in 16.16 fixed point.
            event_x: 100 * 65536 + 16384,
            event_y: 40 * 65536 + 32768,
            // Pressure and tilt X changed: valuators 2 and 3.
            valuator_mask: vec![0b1100],
            axisvalues: vec![fp(32767.5), fp(-0.5)],
            button_mask: vec![0b10],
            ..ButtonPressEvent::default()
        };
        let s = dec.decode(&e, Kind::Motion).unwrap();
        assert_eq!((s.x, s.y), (100.25, 40.5));
        assert!((s.pressure - 0.5).abs() < 1e-4);
        assert!(s.tilt[0].abs() < 0.01);
        assert_eq!(s.buttons, 1, "the tip, button 1");
        assert_eq!(s.time_ms, 1000);
        // Next event: only X moved; pressure keeps its last value.
        e.event_x = 101 * 65536;
        e.valuator_mask = vec![0b1];
        e.axisvalues = vec![fp(5000.0)];
        let s = dec.decode(&e, Kind::Motion).unwrap();
        assert_eq!(s.x, 101.0);
        assert!((s.pressure - 0.5).abs() < 1e-4);
        // The side button pressed: detail 2 joins the held buttons.
        e.detail = 2;
        assert_eq!(dec.decode(&e, Kind::Press).unwrap().buttons, 0b11);
        e.button_mask = vec![0b110];
        assert_eq!(dec.decode(&e, Kind::Release).unwrap().buttons, 0b01);
        // The master's copy of the event, and other devices, are skipped.
        e.deviceid = 2;
        assert!(dec.decode(&e, Kind::Motion).is_none());
        e.deviceid = 9;
        e.sourceid = 9;
        assert!(dec.decode(&e, Kind::Motion).is_none());
    }
}
