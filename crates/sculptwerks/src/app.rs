//! SculptWerks — application lifecycle | v0.0.57 | Monday 21 December 2026
//!
//! Implements the winit [`ApplicationHandler`]: creates the main window on
//! `resumed`, routes window events to egui, and renders frames on demand.
//!
//! Rendering model: reactive. A frame is drawn only when input arrives or egui asks
//! for a repaint; timed repaints (animations, tooltips) are scheduled with
//! `ControlFlow::WaitUntil`.
//!
//! Closing the window asks the shell first. The window title follows the shell.
//!
//! Lone taps of right Alt and right Ctrl are found here, from the raw key
//! events, since egui does not tell left from right (`keys.rs`); a tap while
//! a text field has the keyboard is ignored.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Context as _;
use egui::ViewportId;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, StartCause, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use winit::event_loop::{ActiveEventLoop, ControlFlow};
use winit::window::{Window, WindowAttributes, WindowId};

use crate::keys::{TapDetector, TapKey};
use crate::paths::AppPaths;
use crate::shell::{Shell, Start};
use crate::{APP_ID, APP_NAME, gpu, theme};

/// Window clear colour (linear RGBA), matching the canvas background. The 3D
/// canvas covers the central area with its own rendered image.
const CANVAS_CLEAR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// Initial window size in logical pixels.
const INITIAL_SIZE: LogicalSize<f64> = LogicalSize::new(1280.0, 800.0);

/// Smallest usable window: room for the bottom bar, tool column and a canvas.
const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(800.0, 500.0);

/// Top-level application state handed to the winit event loop.
pub struct App {
    paths: AppPaths,
    /// What to open once the window is up: a file named on the command
    /// line, or a test mesh.
    start: Option<Start>,
    running: Option<Running>,
    fatal: Option<anyhow::Error>,
}

/// Everything that exists only while the main window is open.
struct Running {
    window: Arc<Window>,
    egui_ctx: egui::Context,
    egui_state: egui_winit::State,
    painter: egui_wgpu::winit::Painter,
    shell: Shell,
    /// When egui has asked for a delayed repaint, the instant it is due.
    next_repaint: Option<Instant>,
    /// The title last given to the window.
    title: String,
    /// Lone taps of right Alt and right Ctrl.
    taps: TapDetector,
}

impl App {
    /// Creates the application. The window and GPU are created later, on `resumed`.
    pub fn new(paths: AppPaths, start: Option<Start>) -> Self {
        Self {
            paths,
            start,
            running: None,
            fatal: None,
        }
    }

    /// Consumes the app after the event loop ends, returning any fatal error that
    /// stopped it so `main` exits with a non-zero status.
    pub fn exit_result(self) -> anyhow::Result<()> {
        self.fatal.map_or(Ok(()), Err)
    }

    /// Records a fatal error and stops the event loop.
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        log::error!("{error:#}");
        self.fatal = Some(error);
        event_loop.exit();
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.running.is_some() {
            return;
        }
        match Running::start(event_loop, &self.paths) {
            Ok(mut running) => {
                if let Some(start) = self.start.take() {
                    running.shell.start(&running.egui_ctx, start);
                }
                // Ask for the keyboard focus, so the keys work at once; a
                // desktop may refuse a window started in the background.
                running.window.focus_window();
                running.window.request_redraw();
                self.running = Some(running);
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if let StartCause::ResumeTimeReached { .. } = cause
            && let Some(running) = self.running.as_mut()
        {
            running.next_repaint = None;
            running.window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(running) = self.running.as_mut() else {
            return;
        };

        let response = running.egui_state.on_window_event(&running.window, &event);
        let mut quit = false;

        match event {
            WindowEvent::CloseRequested => {
                running.shell.request_close();
                running.window.request_redraw();
            }
            WindowEvent::Resized(size) => {
                if let (Some(width), Some(height)) =
                    (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                {
                    running
                        .painter
                        .on_window_resized(ViewportId::ROOT, width, height);
                }
                running.window.request_redraw();
            }
            WindowEvent::RedrawRequested => quit = running.redraw(),
            WindowEvent::KeyboardInput { event, .. } => {
                let key = match event.physical_key {
                    PhysicalKey::Code(KeyCode::AltRight) => Some(TapKey::RightAlt),
                    PhysicalKey::Code(KeyCode::ControlRight) => Some(TapKey::RightCtrl),
                    _ => None,
                };
                let pressed = event.state == ElementState::Pressed;
                if let Some(tap) = running.taps.key(key, pressed, event.repeat)
                    && !running.egui_ctx.text_edit_focused()
                {
                    running.shell.key_tap(tap);
                    running.window.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                // Keys reach the window only while it has the focus.
                log::info!("window focus: {focused}");
                running.taps.interrupt();
            }
            WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. } => {
                running.taps.interrupt();
            }
            _ => {}
        }

        if response.repaint {
            running.window.request_redraw();
        }
        if quit {
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let flow = match self.running.as_ref().and_then(|r| r.next_repaint) {
            Some(due) => ControlFlow::WaitUntil(due),
            None => ControlFlow::Wait,
        };
        event_loop.set_control_flow(flow);
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(mut running) = self.running.take() {
            running.painter.destroy();
        }
        log::info!("{APP_NAME} exiting");
    }
}

impl Running {
    /// Creates the main window, the GPU painter and the egui integration.
    fn start(event_loop: &ActiveEventLoop, paths: &AppPaths) -> anyhow::Result<Self> {
        let window = Arc::new(
            event_loop
                .create_window(window_attributes())
                .context("creating the main window")?,
        );

        let egui_ctx = egui::Context::default();
        theme::apply(&egui_ctx);

        let settings = crate::settings::Settings::load(&paths.config);
        let preferred = &settings.performance.gpu;
        let create = |retry| {
            let mut painter = pollster::block_on(egui_wgpu::winit::Painter::new(
                egui_ctx.clone(),
                gpu::painter_configuration(
                    event_loop.owned_display_handle(),
                    preferred.clone(),
                    retry,
                ),
                false,
                egui_wgpu::RendererOptions::default(),
            ));
            pollster::block_on(painter.set_window(ViewportId::ROOT, Some(Arc::clone(&window))))
                .context("initialising the GPU")?;
            Ok::<_, anyhow::Error>(painter)
        };
        let painter = match create(false) {
            Err(e) if !preferred.is_empty() => {
                log::warn!("GPU setup failed ({e:#}), retrying with automatic selection");
                create(true)?
            }
            other => other?,
        };
        let render_state = painter.render_state();
        let egui_state = egui_winit::State::new(
            egui_ctx.clone(),
            ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            painter.max_texture_side(),
        );

        let mut shell = Shell::with_settings(paths.clone(), render_state, settings);
        shell.set_dialog_parent(crate::portal::parent_of(&window));
        #[cfg(target_os = "linux")]
        {
            let ctx = egui_ctx.clone();
            let reader = x11_window(&window)
                .map(|id| werks_input::x11::start(id, move || ctx.request_repaint()));
            shell.set_pen_reader(reader);
        }

        Ok(Self {
            egui_ctx,
            egui_state,
            painter,
            shell,
            window,
            next_repaint: None,
            title: String::new(),
            taps: TapDetector::default(),
        })
    }

    /// Runs one egui frame and paints it. Returns `true` if the user asked to quit.
    fn redraw(&mut self) -> bool {
        let raw_input = self.egui_state.take_egui_input(&self.window);
        let shell = &mut self.shell;
        let full_output = self.egui_ctx.run_ui(raw_input, |ui| shell.ui(ui));

        self.egui_state
            .handle_platform_output(&self.window, full_output.platform_output);

        let clipped = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        let mut textures_delta = full_output.textures_delta;
        self.painter.paint_and_update_textures(
            ViewportId::ROOT,
            full_output.pixels_per_point,
            CANVAS_CLEAR,
            &clipped,
            &mut textures_delta,
            Vec::new(),
            &self.window,
        );

        if let Some(output) = full_output.viewport_output.get(&ViewportId::ROOT) {
            if output.repaint_delay.is_zero() {
                self.next_repaint = None;
                self.window.request_redraw();
            } else {
                // `Duration::MAX` ("no repaint needed") overflows and yields `None`.
                self.next_repaint = Instant::now().checked_add(output.repaint_delay);
            }
        }

        let title = self.shell.window_title();
        if title != self.title {
            self.window.set_title(&title);
            self.title = title;
        }
        self.shell.take_quit_request()
    }
}

/// The window's X11 id, when it is an X11 window (the pen is read there).
#[cfg(target_os = "linux")]
fn x11_window(window: &Window) -> Option<u32> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => u32::try_from(h.window).ok(),
        RawWindowHandle::Xcb(h) => Some(h.window.get()),
        _ => None,
    }
}

/// Main-window attributes. The Wayland `app_id` and X11 `WM_CLASS` are set to the
/// application ID so desktops match the window to its `.desktop` file and icon.
fn window_attributes() -> WindowAttributes {
    use winit::platform::wayland::WindowAttributesExtWayland;
    use winit::platform::x11::WindowAttributesExtX11;

    let attributes = Window::default_attributes()
        .with_title(APP_NAME)
        .with_inner_size(INITIAL_SIZE)
        .with_min_inner_size(MIN_SIZE);
    let attributes = WindowAttributesExtWayland::with_name(attributes, APP_ID, "sculptwerks");
    WindowAttributesExtX11::with_name(attributes, APP_ID, "sculptwerks")
}
