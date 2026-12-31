//! # sculptwerks
//!
//! SculptWerks — application entry point | v0.0.67 | Wednesday 23 December 2026
//!
//! The SculptWerks application: the window, the canvas, the Operations Bar
//! and its panels, Operation Inputs, the Objects list, settings, keys and
//! the File menu. It ties the `werks-` crates together and holds no
//! geometry code of its own.
//!
//! Initialises logging and the XDG directories, then hands control to the
//! winit event loop driven by [`app::App`].
//!
//! A `.glb` named on the command line (`sculptwerks part.glb`, as a
//! double-click gives it) opens at start as File → Open would, owner check
//! and all.
//!
//! For development, `--test-mesh <triangles>` adds a generated wavy surface
//! of at least that many triangles, and `--test-mesh box` a 20 mm box of
//! quads, as an object of an unsaved scene; no file is read.
//!
//! Logging: `RUST_LOG` overrides the default filter, e.g.
//! `RUST_LOG=debug sculptwerks`.

mod app;
mod autosave;
mod canvas;
mod commands;
mod construct;
mod curve_insert;
mod files;
mod gizmo;
mod gpu;
mod icons;
mod insert;
mod keymap;
mod keys;
mod measure;
mod modifiers;
mod panel_layout;
mod paths;
mod pen;
mod performance;
mod pivot;
mod portal;
mod profiles;
mod recent;
mod sculpt;
mod select;
mod settings;
mod shell;
mod theme;
mod trim;
mod vdm;
mod vgroups;
mod volume;

use anyhow::Context as _;
use winit::event_loop::{ControlFlow, EventLoop};

/// Reverse-DNS application ID. Used as the Flatpak ID, the Wayland `app_id`, the X11
/// `WM_CLASS`, and the desktop-file / icon name, so the compositor can match the
/// running window to its desktop entry.
pub const APP_ID: &str = "io.github.archerprojects.SculptWerks";

/// Human-readable application name shown in the window title and About dialog.
pub const APP_NAME: &str = "SculptWerks";

/// Default log filter: our crates at `info`, the noisy GPU stack at `warn`.
const DEFAULT_LOG_FILTER: &str = "info,wgpu_core=warn,wgpu_hal=warn,naga=warn";

fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or(DEFAULT_LOG_FILTER))
        .init();

    log::info!("{APP_NAME} {} starting", env!("CARGO_PKG_VERSION"));

    let paths = paths::AppPaths::resolve().context("resolving XDG directories")?;
    paths.log();

    let start = start_arg(std::env::args().skip(1))?;

    let event_loop = EventLoop::new().context("creating the winit event loop")?;
    // Reactive rendering: sleep until input arrives or egui requests a repaint.
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = app::App::new(paths, start);
    event_loop
        .run_app(&mut app)
        .context("running the winit event loop")?;

    app.exit_result()
}

/// What to open at start: a file named on the command line, or a mesh
/// asked for with `--test-mesh <triangles | box>`.
fn start_arg(mut args: impl Iterator<Item = String>) -> anyhow::Result<Option<shell::Start>> {
    use werks_mesh::test_meshes::{quad_box, wavy_surface};
    while let Some(arg) = args.next() {
        if !arg.starts_with("--") {
            return Ok(Some(shell::Start::File(std::path::PathBuf::from(arg))));
        }
        if arg != "--test-mesh" {
            continue;
        }
        let value = args.next().unwrap_or_default();
        let mesh = if value == "box" {
            let mut m = quad_box(20.0);
            m.name = "Box".into();
            m
        } else {
            let triangles: usize = value.parse().with_context(|| {
                format!("--test-mesh takes a triangle count or box, not {value:?}")
            })?;
            let mut m = wavy_surface(triangles);
            m.name = "Surface".into();
            m
        };
        log::info!(
            "test mesh: {} ({} points, {} faces)",
            mesh.name,
            mesh.vertex_count(),
            mesh.face_count()
        );
        return Ok(Some(shell::Start::Mesh(Box::new(mesh))));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> impl Iterator<Item = String> {
        list.iter()
            .map(|s| (*s).to_owned())
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn start_options() {
        assert!(start_arg(args(&[])).unwrap().is_none());
        let Some(shell::Start::Mesh(m)) = start_arg(args(&["--test-mesh", "box"])).unwrap() else {
            panic!("a box");
        };
        assert_eq!(m.face_count(), 6);
        let Some(shell::Start::Mesh(m)) = start_arg(args(&["--test-mesh", "100"])).unwrap() else {
            panic!("a surface");
        };
        assert!(m.face_count() >= 100);
        assert!(start_arg(args(&["--test-mesh", "lots"])).is_err());
        let Some(shell::Start::File(p)) = start_arg(args(&["part.glb"])).unwrap() else {
            panic!("a file");
        };
        assert_eq!(p, std::path::PathBuf::from("part.glb"));
    }
}
