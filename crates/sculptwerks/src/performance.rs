//! SculptWerks — startup hardware and suggested budgets | v0.0.60 | Tuesday 22 December 2026
//!
//! Use the adapter selected by the painter. A buffer binding limit is
//! not a measurement of video memory. Unknown capacity stays unknown.

use std::{fs, path::Path, process::Command, sync::mpsc, time::Duration};

const MIB: u64 = 1 << 20;
const GIB: u64 = 1024 * MIB;

fn ram_bytes(meminfo: &str) -> Option<u64> {
    let mut parts = meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))?
        .split_whitespace();
    let kb = parts.next()?.parse::<u64>().ok()?;
    (parts.next()? == "kB" && kb > 0)
        .then_some(kb)?
        .checked_mul(1024)
}

// A child may say "max" while its parent slice still limits this process.
fn memory_cap(root: &Path, membership: &str) -> Option<u64> {
    let group = membership.lines().find_map(|l| l.strip_prefix("0::/"))?;
    let dir = root.join(group);
    dir.ancestors()
        .take_while(|p| p.starts_with(root))
        .filter_map(|p| {
            fs::read_to_string(p.join("memory.max"))
                .ok()?
                .trim()
                .parse::<u64>()
                .ok()
        })
        .min()
}

fn pci_id(text: &str) -> Option<String> {
    let (domain, rest) = text.trim().split_once(':')?;
    let domain = u16::from_str_radix(domain, 16).ok()?;
    let (bus, slot) = rest.split_once(':')?;
    let (device, function) = slot.split_once('.')?;
    let hex = |v| u8::from_str_radix(v, 16).ok();
    Some(format!(
        "{domain:04x}:{:02x}:{:02x}.{:x}",
        hex(bus)?,
        hex(device)?,
        hex(function)?
    ))
}

fn nvidia_bytes(csv: &str, bus: &str) -> Option<u64> {
    csv.lines().find_map(|row| {
        let (id, total) = row.split_once(',')?;
        if pci_id(id)? != bus {
            return None;
        }
        total
            .trim()
            .parse::<u64>()
            .ok()?
            .checked_mul(MIB)
            .filter(|&n| n > 0)
    })
}

fn pci_device(info: &wgpu::AdapterInfo) -> Option<String> {
    if let Some(bus) = pci_id(&info.device_pci_bus_id) {
        return Some(bus);
    }
    // Drivers without the PCI bus extension: require a unique match.
    let read = |p: &Path| {
        let text = fs::read_to_string(p).ok()?;
        u32::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
    };
    let mut matches = fs::read_dir("/sys/bus/pci/devices")
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if read(&p.join("vendor"))? != info.vendor || read(&p.join("device"))? != info.device {
                return None;
            }
            pci_id(e.file_name().to_str()?)
        });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn video_bytes(info: &wgpu::AdapterInfo) -> Option<u64> {
    if info.device_type != wgpu::DeviceType::DiscreteGpu {
        return None;
    }
    let bus = pci_device(info)?;
    let path = format!("/sys/bus/pci/devices/{bus}/mem_info_vram_total");
    if let Some(bytes) = fs::read_to_string(path)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|&n| n > 0)
    {
        return Some(bytes);
    }
    if info.vendor != 0x10de {
        return None;
    }
    let output = Command::new("/usr/bin/timeout")
        .args([
            "-k",
            "1s",
            "3s",
            "/usr/bin/nvidia-smi",
            "--query-gpu=pci.bus_id,memory.total",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    nvidia_bytes(std::str::from_utf8(&output.stdout).ok()?, &bus)
}

/// Saved performance preferences. Empty GPU and zero values mean Auto.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// Preferred adapter identity, applied at launch.
    pub gpu: String,
    /// Surface triangle estimate.
    pub surface: u32,
    /// Top detail triangle estimate.
    pub detail: u32,
    /// Samples along one edge of a cubic volume.
    pub volume_edge: u32,
    /// Memory for undo history, in MiB.
    pub undo_mib: u32,
    /// Render size while navigating, as a percent of the canvas (M12
    /// adaptive canvas quality). 0 means Auto (half size); 100 turns it
    /// off (full detail while navigating).
    pub nav_scale: u32,
}

impl Preferences {
    fn reset_budgets(&mut self) {
        *self = Self {
            gpu: std::mem::take(&mut self.gpu),
            ..Default::default()
        };
    }

    fn resolve(&self, auto: &Budgets) -> Budgets {
        let value = |v: u32, a: u64| if v == 0 { a } else { u64::from(v) };
        Budgets {
            surface: value(self.surface, auto.surface),
            detail: value(self.detail, auto.detail),
            volume_edge: value(self.volume_edge, auto.volume_edge),
            undo_mib: value(self.undo_mib, auto.undo_mib),
        }
    }

    /// The render fraction to use while navigating (M12 adaptive canvas
    /// quality). 0 → Auto (0.5); any other value is clamped to 25–100 %.
    /// A factor of 1.0 leaves the full canvas size, turning the feature off.
    pub fn nav_scale_factor(&self) -> f32 {
        let pct = if self.nav_scale == 0 {
            50
        } else {
            self.nav_scale.clamp(25, 100)
        };
        pct as f32 / 100.0
    }
}

/// Resolved budget estimates the shell checks heavy work against before it
/// runs (M12 over-budget warnings).
pub struct Estimates {
    /// Surface-tier triangle budget.
    pub surface: u64,
    /// Top detail-level triangle budget (M08 subdivision).
    pub detail: u64,
    /// Volume samples along one edge of a cubic volume.
    pub volume_edge: u64,
}

#[derive(Debug)]
struct Budgets {
    surface: u64,
    detail: u64,
    volume_edge: u64,
    undo_mib: u64,
}

impl Budgets {
    fn suggest(vulkan: bool, video: Option<u64>, available: u64) -> Self {
        // Planning estimates from §4.10, not measured throughput. Scale
        // linearly down under a constrained process or small memory heap.
        let gpu = if vulkan {
            video.unwrap_or(2 * GIB)
        } else {
            2 * GIB
        };
        let (surface, detail) = if gpu >= 8 * GIB {
            (20_000_000, 50_000_000)
        } else if gpu >= 4 * GIB {
            (5_000_000, 20_000_000)
        } else {
            (2_500_000, 10_000_000)
        };
        let scale = |n: u64| n * (available / MIB).min(12 * 1024) / (12 * 1024);
        // Allow one quarter of effective memory at 32 bytes/sample for
        // field, scratch and extraction. Round down to whole 8³ bricks.
        let samples = available.min(gpu.saturating_mul(4)) / 4 / 32;
        let volume_edge = ((samples as f64).cbrt() as u64 / 8) * 8;
        Self {
            surface: scale(surface),
            detail: scale(detail),
            volume_edge,
            undo_mib: (available / 8 / MIB).min(4096),
        }
    }
}

struct Profile {
    hardware: String,
    budgets: Budgets,
    warning: Option<String>,
}

impl Profile {
    fn detect(info: &wgpu::AdapterInfo) -> Self {
        let ram = fs::read_to_string("/proc/meminfo")
            .ok()
            .as_deref()
            .and_then(ram_bytes);
        let limit = fs::read_to_string("/proc/self/cgroup")
            .ok()
            .and_then(|s| memory_cap(Path::new("/sys/fs/cgroup"), &s));
        let video = video_bytes(info);
        let effective = ram.unwrap_or(6 * GIB).min(limit.unwrap_or(u64::MAX));
        let vulkan =
            info.backend == wgpu::Backend::Vulkan && info.device_type != wgpu::DeviceType::Cpu;
        let warning = if !vulkan {
            Some("Hardware Vulkan Is Not Active. Performance May Be Limited.")
        } else if video.is_some_and(|n| n < 4 * GIB) {
            Some("Less Than 4 GiB Of Video Memory. Large Models May Stall.")
        } else if video.is_none() {
            Some("Dedicated Video Memory Unverified. Using Conservative Estimates.")
        } else {
            None
        };
        let show =
            |n: Option<u64>| n.map_or_else(|| "Unknown".into(), |v| format!("{} MiB", v / MIB));
        let hardware = format!(
            "{} · {:?}\nVRAM {} · System RAM {}\nProcess Limit {}",
            info.name,
            info.backend,
            show(video),
            show(ram),
            limit.map_or_else(|| "No Limit Detected".into(), |v| show(Some(v)))
        );
        let budgets = Budgets::suggest(vulkan, video, effective);
        log::info!("{hardware} · {budgets:?}");
        Self {
            hardware,
            budgets,
            warning: warning.map(str::to_owned),
        }
    }
}

/// Startup probe, kept off the drawing thread.
#[derive(Default)]
pub struct Performance {
    choices: Vec<(String, String)>,
    active: String,
    requested: String,
    pending: Option<mpsc::Receiver<Profile>>,
    profile: Option<Profile>,
    warning: Option<String>,
}

impl Performance {
    /// Query only the adapter the window actually uses.
    pub fn start(state: Option<&egui_wgpu::RenderState>, preferences: &Preferences) -> Self {
        let Some(state) = state else {
            return Self::default();
        };
        let info = state.adapter.get_info();
        let active = crate::gpu::label(&info);
        let fallback =
            !preferences.gpu.is_empty() && crate::gpu::identity(&info) != preferences.gpu;
        let mut choices: Vec<_> = state
            .available_adapters
            .iter()
            .map(|a| a.get_info())
            .filter(|i| i.device_type != wgpu::DeviceType::Cpu)
            .map(|i| (crate::gpu::identity(&i), crate::gpu::label(&i)))
            .collect();
        choices.sort();
        choices.dedup_by(|a, b| a.0 == b.0);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut profile = Profile::detect(&info);
            if fallback {
                let mut warning = format!(
                    "Selected GPU Unavailable. Using {}",
                    crate::gpu::label(&info)
                );
                if let Some(extra) = profile.warning {
                    warning.push('\n');
                    warning.push_str(&extra);
                }
                profile.warning = Some(warning);
            }
            let _ = tx.send(profile);
        });
        Self {
            choices,
            active,
            requested: preferences.gpu.clone(),
            pending: Some(rx),
            ..Default::default()
        }
    }

    /// Show a dismissible warning once per launch.
    pub fn tick(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(mut profile) => {
                    self.warning = profile.warning.take();
                    self.profile = Some(profile);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(200))
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    self.warning = Some("Hardware Detection Failed".into());
                }
            }
        }
        if let Some(text) = &self.warning {
            let mut close = false;
            crate::files::dialog(ctx, "Graphics Hardware", |ui| {
                ui.label(text);
                ui.label("Recommended Minimum: Vulkan And 4 GiB VRAM");
                close = ui.button("Continue").clicked();
            });
            if close {
                self.warning = None;
            }
        }
    }

    /// Edit resources independently. The painter is recreated on restart.
    pub fn preferences(&self, ui: &mut egui::Ui, p: &mut Preferences) -> bool {
        let before = p.clone();
        let selected = if p.gpu.is_empty() {
            "Automatic"
        } else {
            self.choices
                .iter()
                .find(|(id, _)| *id == p.gpu)
                .map_or("Unavailable", |(_, name)| name.as_str())
        };
        ui.label(format!("Active GPU: {}", self.active));
        egui::ComboBox::from_label("GPU On Startup")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut p.gpu, String::new(), "Automatic");
                for (id, name) in &self.choices {
                    ui.selectable_value(&mut p.gpu, id.clone(), name);
                }
            });
        if self.requested != p.gpu {
            ui.weak("Restart SculptWerks To Apply GPU Change");
        }
        ui.separator();
        ui.label("Budget Estimates · Enter 0 For Automatic");
        let auto = self.profile.as_ref().map(|v| &v.budgets);
        egui::Grid::new("performance_overrides")
            .num_columns(3)
            .show(ui, |ui| {
                ui.strong("Resource");
                ui.strong("Override");
                ui.strong("Automatic");
                ui.end_row();
                for (label, value, suggestion) in [
                    ("Surface Triangles", &mut p.surface, auto.map(|a| a.surface)),
                    ("Detail Triangles", &mut p.detail, auto.map(|a| a.detail)),
                    (
                        "Volume Edge (Samples)",
                        &mut p.volume_edge,
                        auto.map(|a| a.volume_edge),
                    ),
                    ("Undo (MiB)", &mut p.undo_mib, auto.map(|a| a.undo_mib)),
                ] {
                    ui.label(label);
                    ui.add(egui::DragValue::new(value).speed(0.0).range(0..=u32::MAX));
                    ui.label(suggestion.map_or_else(|| "—".to_owned(), |n| n.to_string()));
                    ui.end_row();
                }
            });
        if ui.button("Reset Budgets To Automatic").clicked() {
            p.reset_budgets();
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Canvas Quality While Navigating (%)");
            ui.add(
                egui::DragValue::new(&mut p.nav_scale)
                    .speed(1.0)
                    .range(0..=100),
            );
            ui.weak("0 Auto · 100 Off");
        });
        *p != before
    }

    /// The resolved budget estimates (the overrides applied over detection),
    /// for the shell's over-budget warnings (M12). `None` until the hardware
    /// has been probed.
    pub fn estimates(&self, preferences: &Preferences) -> Option<Estimates> {
        let b = preferences.resolve(&self.profile.as_ref()?.budgets);
        Some(Estimates {
            surface: b.surface,
            detail: b.detail,
            volume_edge: b.volume_edge,
        })
    }

    /// Report suggested budgets separately from measured hardware.
    pub fn show(&self, ui: &mut egui::Ui, preferences: &Preferences) {
        ui.separator();
        let Some(p) = &self.profile else {
            ui.label(if self.pending.is_some() {
                "Detecting Hardware…"
            } else {
                "Hardware Information Unavailable"
            });
            return;
        };
        ui.label(&p.hardware);
        ui.strong("Estimated Budgets");
        let b = preferences.resolve(&p.budgets);
        ui.label(format!(
            "Surface {} · Detail {} Triangles",
            b.surface, b.detail
        ));
        ui.label(format!(
            "Volume {}³ Samples · Undo {} MiB",
            b.volume_edge, b.undo_mib
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meminfo_uses_total_kib_and_checks_overflow() {
        assert_eq!(
            ram_bytes("MemFree: 8 kB\nMemTotal: 16777216 kB"),
            Some(16 * GIB)
        );
        for bad in [
            "",
            "MemTotal: 0 kB",
            "MemTotal: 100 MB",
            "MemTotal: 18446744073709551615 kB",
        ] {
            assert_eq!(ram_bytes(bad), None);
        }
    }

    #[test]
    fn strictest_ancestor_limits_the_budget() {
        let root = std::env::temp_dir().join(format!("sculptwerks-cgroup-{}", std::process::id()));
        let leaf = root.join("slice/app");
        fs::create_dir_all(&leaf).unwrap();
        fs::write(root.join("memory.max"), (12 * GIB).to_string()).unwrap();
        fs::write(root.join("slice/memory.max"), (6 * GIB).to_string()).unwrap();
        fs::write(leaf.join("memory.max"), "max\n").unwrap();
        let member = "0::/slice/app\n";
        assert_eq!(memory_cap(&root, member), Some(6 * GIB));
        fs::write(leaf.join("memory.max"), (3 * GIB).to_string()).unwrap();
        assert_eq!(memory_cap(&root, member), Some(3 * GIB));
        assert_eq!(memory_cap(&root, "0::/"), Some(12 * GIB));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn matching_uses_pci_address_even_for_identical_cards() {
        let rows = "00000000:02:00.0, 8192\n00000000:01:00.0, 4096\n";
        assert_eq!(nvidia_bytes(rows, "0000:01:00.0"), Some(4 * GIB));
        assert_eq!(nvidia_bytes(rows, "0000:03:00.0"), None);
        assert_eq!(nvidia_bytes("0000:01:00.0, N/A", "0000:01:00.0"), None);
    }

    #[test]
    fn adaptive_estimates_follow_gpu_and_process_limits() {
        let floor = Budgets::suggest(true, Some(4 * GIB), 16 * GIB);
        let high = Budgets::suggest(true, Some(8 * GIB), 16 * GIB);
        let capped = Budgets::suggest(true, Some(4 * GIB), 6 * GIB);
        assert_eq!((floor.surface, floor.detail), (5_000_000, 20_000_000));
        assert_eq!((high.surface, high.detail), (20_000_000, 50_000_000));
        assert_eq!(capped.undo_mib, 768);
        assert!(capped.surface < floor.surface && capped.volume_edge < floor.volume_edge);
        assert_eq!(capped.volume_edge % 8, 0);
        assert!(capped.volume_edge.pow(3) * 32 <= 6 * GIB / 4);
        assert!(Budgets::suggest(false, Some(8 * GIB), 16 * GIB).surface < floor.surface);
        assert!(Budgets::suggest(true, None, 16 * GIB).detail < floor.detail);
    }

    #[test]
    fn probe_local_vulkan_adapters_when_requested() {
        if std::env::var_os("SCULPTWERKS_TEST_GPU").is_none() {
            return;
        }
        let instance = wgpu::Instance::default();
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        assert!(!adapters.is_empty());
        for adapter in adapters {
            let info = adapter.get_info();
            let profile = Profile::detect(&info);
            println!(
                "{} · {:?} · {:?}",
                profile.hardware, profile.budgets, profile.warning
            );
        }
    }

    #[test]
    fn independent_overrides_follow_new_automatic_values_on_reset() {
        let mut p = Preferences {
            gpu: "card".into(),
            surface: 8_000_000,
            undo_mib: 900,
            ..Default::default()
        };
        let low = Budgets::suggest(true, Some(4 * GIB), 6 * GIB);
        let high = Budgets::suggest(true, Some(8 * GIB), 16 * GIB);
        for auto in [&low, &high] {
            let actual = p.resolve(auto);
            assert_eq!(actual.surface, 8_000_000);
            assert_eq!(actual.undo_mib, 900);
            assert_eq!(actual.detail, auto.detail);
            assert_eq!(actual.volume_edge, auto.volume_edge);
        }
        p.volume_edge = 512;
        p.detail = 7_000_000;
        p.reset_budgets();
        assert_eq!(
            (p.surface, p.detail, p.undo_mib, p.volume_edge),
            (0, 0, 0, 0)
        );
        assert_eq!(p.resolve(&high).surface, high.surface);
        assert_eq!(p.resolve(&low).surface, low.surface);
        assert_eq!(p.gpu, "card");
    }
}
