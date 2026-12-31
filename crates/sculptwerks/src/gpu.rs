//! SculptWerks — GPU setup | v0.0.57 | Monday 21 December 2026
//!
//! Builds the [`egui_wgpu::WgpuConfiguration`] used by the egui-wgpu painter.
//!
//! Backend policy: Vulkan preferred, OpenGL ES fallback. wgpu is given
//! both backends (`PRIMARY | GL`, overridable with `WGPU_BACKEND`), and a custom
//! selector honors an available user choice. In Auto, hardware always beats a
//! software renderer (llvmpipe), then Vulkan beats OpenGL ES, then discrete beats
//! integrated. Every adapter found is logged, so a missing GPU driver is obvious
//! from the start-up log.
//!
//! The display handle is supplied at instance creation because Wayland with the GL
//! backend requires it.
//!
//! Limits: off OpenGL, the device asks for the adapter's largest buffer and
//! storage-buffer sizes, so a scan of ten million triangles and more fits in
//! one buffer for the canvas's shader-drawn edges (the defaults stop at
//! 128 MiB). [`full_display`] says whether the canvas can draw that way.

use std::sync::Arc;

use egui_wgpu::{WgpuConfiguration, WgpuSetupCreateNew};
use winit::event_loop::OwnedDisplayHandle;

/// Returns the painter configuration for the given display.
pub fn painter_configuration(
    display: OwnedDisplayHandle,
    preferred: String,
    retry: bool,
) -> WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::from_display_handle(display);
    setup.native_adapter_selector = Some(Arc::new(move |adapters, surface| {
        select_adapter(adapters, surface, &preferred, retry)
    }));
    setup.device_descriptor = Arc::new(device_descriptor);
    WgpuConfiguration {
        wgpu_setup: setup.into(),
        ..Default::default()
    }
}

/// Stable across enumeration order. Include the backend to allow a
/// working GL adapter to replace a failing Vulkan device on the same card.
pub fn identity(info: &wgpu::AdapterInfo) -> String {
    let location = if info.device_pci_bus_id.is_empty() {
        &info.name
    } else {
        &info.device_pci_bus_id
    };
    format!(
        "{:?}/{:04x}:{:04x}/{}",
        info.backend, info.vendor, info.device, location
    )
}

/// Human-readable choice, with PCI location to distinguish identical cards.
pub fn label(info: &wgpu::AdapterInfo) -> String {
    format!(
        "{} · {:?} {}",
        info.name, info.backend, info.device_pci_bus_id
    )
    .trim()
    .to_owned()
}

fn rank(info: &wgpu::AdapterInfo, preferred: &str, retry: bool) -> (bool, bool, bool, u8, u8) {
    let matches = !preferred.is_empty() && identity(info) == preferred;
    let software = info.device_type == wgpu::DeviceType::Cpu;
    (
        // On a failed initialization try every usable alternative first.
        retry && matches,
        software,
        !matches,
        backend_rank(info.backend),
        device_rank(info.device_type),
    )
}

/// Picks the best adapter: hardware before software, then Vulkan before GL, then
/// discrete before integrated before virtual. Adapters that cannot present to
/// `surface` are skipped.
fn select_adapter(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
    preferred: &str,
    retry: bool,
) -> Result<wgpu::Adapter, String> {
    for a in adapters {
        let info = a.get_info();
        log::info!(
            "GPU found: {} ({:?}, {:?}){}",
            info.name,
            info.backend,
            info.device_type,
            if surface.is_none_or(|s| a.is_surface_supported(s)) {
                ""
            } else {
                " — cannot present to this window"
            }
        );
    }
    let chosen = adapters
        .iter()
        .filter(|adapter| surface.is_none_or(|s| adapter.is_surface_supported(s)))
        .min_by_key(|adapter| rank(&adapter.get_info(), preferred, retry))
        .cloned()
        .ok_or_else(|| {
            format!(
                "no GPU can draw to this window ({} found); install the Vulkan \
                 loader (libvulkan1) and the GPU's Vulkan driver",
                adapters.len()
            )
        })?;

    let info = chosen.get_info();
    log::info!(
        "GPU adapter: {} ({:?}, {:?}, driver: {} {})",
        info.name,
        info.backend,
        info.device_type,
        info.driver,
        info.driver_info
    );
    Ok(chosen)
}

/// The device asked for on `adapter`: egui's texture size, and off OpenGL
/// the adapter's largest buffers.
fn device_descriptor(adapter: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    let most = adapter.limits();
    let base = if adapter.get_info().backend == wgpu::Backend::Gl {
        wgpu::Limits::downlevel_webgl2_defaults()
    } else {
        wgpu::Limits {
            max_buffer_size: most.max_buffer_size,
            max_storage_buffer_binding_size: most.max_storage_buffer_binding_size,
            ..wgpu::Limits::default()
        }
    };
    wgpu::DeviceDescriptor {
        label: Some("SculptWerks device"),
        required_limits: wgpu::Limits {
            // A depth buffer the size of a 4K+ window, as egui asks.
            max_texture_dimension_2d: 8192,
            ..base
        },
        ..Default::default()
    }
}

/// Whether the canvas can draw edges and smooth shading in the shader: it
/// reads the mesh from six storage buffers in the vertex stage (points,
/// normals, triangles, edges, selection, groups), which some OpenGL drivers
/// cannot.
pub fn full_display(adapter: &wgpu::Adapter, device: &wgpu::Device) -> bool {
    adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::VERTEX_STORAGE)
        && device.limits().max_storage_buffers_per_shader_stage >= 6
}

/// Lower is better. Vulkan is the primary backend; GL ES is the fallback.
fn backend_rank(backend: wgpu::Backend) -> u8 {
    match backend {
        wgpu::Backend::Vulkan => 0,
        wgpu::Backend::Gl => 1,
        _ => 2,
    }
}

/// Lower is better.
fn device_rank(device_type: wgpu::DeviceType) -> u8 {
    match device_type {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Cpu => 3,
        wgpu::DeviceType::Other => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vulkan_outranks_gl() {
        assert!(backend_rank(wgpu::Backend::Vulkan) < backend_rank(wgpu::Backend::Gl));
        assert!(backend_rank(wgpu::Backend::Gl) < backend_rank(wgpu::Backend::Noop));
    }

    #[test]
    fn software_vulkan_never_beats_hardware_gl() {
        // The ranking key: (is_software, backend, device type). Lower wins.
        let soft_vulkan = (
            true,
            backend_rank(wgpu::Backend::Vulkan),
            device_rank(wgpu::DeviceType::Cpu),
        );
        let hard_gl = (
            false,
            backend_rank(wgpu::Backend::Gl),
            device_rank(wgpu::DeviceType::DiscreteGpu),
        );
        assert!(hard_gl < soft_vulkan);
    }

    #[test]
    fn hardware_outranks_software() {
        assert!(
            device_rank(wgpu::DeviceType::DiscreteGpu)
                < device_rank(wgpu::DeviceType::IntegratedGpu)
        );
        assert!(device_rank(wgpu::DeviceType::IntegratedGpu) < device_rank(wgpu::DeviceType::Cpu));
    }

    #[test]
    fn automatic_preferred_and_unavailable_adapters() {
        let mut discrete =
            wgpu::AdapterInfo::new(wgpu::DeviceType::DiscreteGpu, wgpu::Backend::Vulkan);
        discrete.device_pci_bus_id = "0000:01:00.0".into();
        let mut integrated =
            wgpu::AdapterInfo::new(wgpu::DeviceType::IntegratedGpu, wgpu::Backend::Vulkan);
        integrated.device_pci_bus_id = "0000:00:02.0".into();
        let key = identity(&integrated);
        assert!(rank(&discrete, "", false) < rank(&integrated, "", false));
        assert!(rank(&integrated, &key, false) < rank(&discrete, &key, false));
        assert!(rank(&discrete, &key, true) < rank(&integrated, &key, true));
        assert!(rank(&discrete, "missing", false) < rank(&integrated, "missing", false));
        let cpu = wgpu::AdapterInfo::new(wgpu::DeviceType::Cpu, wgpu::Backend::Vulkan);
        assert!(rank(&cpu, &key, true) < rank(&integrated, &key, true));
        let mut second = discrete.clone();
        second.device_pci_bus_id = "0000:02:00.0".into();
        assert_ne!(identity(&second), identity(&discrete));
        let software = wgpu::AdapterInfo::new(wgpu::DeviceType::Cpu, wgpu::Backend::Vulkan);
        assert!(
            rank(&discrete, &identity(&software), false)
                < rank(&software, &identity(&software), false)
        );
    }

    #[test]
    fn select_real_adapters_when_requested() {
        if std::env::var_os("SCULPTWERKS_TEST_GPU").is_none() {
            return;
        }
        let instance = wgpu::Instance::default();
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        let auto = select_adapter(&adapters, None, "", false).unwrap();
        let fallback = select_adapter(&adapters, None, "missing", false).unwrap();
        assert_eq!(identity(&auto.get_info()), identity(&fallback.get_info()));
        for adapter in &adapters {
            let info = adapter.get_info();
            if info.device_type == wgpu::DeviceType::Cpu {
                continue;
            }
            let key = identity(&info);
            let selected = select_adapter(&adapters, None, &key, false).unwrap();
            assert_eq!(identity(&selected.get_info()), key);
            println!("Selected {}", label(&selected.get_info()));
        }
    }
}
