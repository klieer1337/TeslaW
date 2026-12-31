#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod benchmark;
mod camera;
mod controller;
mod features;
mod game;
mod i18n;
mod launch;
mod menu;
mod motion;
mod night;
mod settings;
mod sprint;
mod ui;
mod video;
use anyhow::{Context, Result};
use engine_core::Definition;
use engine_renderer::{RenderSurface, Renderer};
use engine_scene::Assets;
use game::Game;
use settings::Settings;
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::PhysicalKey,
    window::{CursorGrabMode, Window, WindowId},
};

struct Ready {
    renderer: Renderer,
    tablet: Option<[glam::Vec3; 2]>,
}

fn prepare(surface: RenderSurface, assets: Assets) -> Result<Ready> {
    eprintln!(
        "Loaded | {} vertices | {} triangles",
        assets.body.vertices.len() + assets.glass.vertices.len(),
        (assets.body.indices.len() + assets.glass.indices.len()) / 3
    );
    // Read-only bounds for placing the external overlays around the real display.
    let tablet = assets
        .body
        .vertices
        .iter()
        .filter(|v| v.props[2] == 7.)
        .map(|v| {
            let p = glam::Vec3::from(v.p);
            [p, p]
        })
        .reduce(|[a, b], [p, _]| [a.min(p), b.max(p)]);
    let mut renderer = Renderer::from_surface(surface, assets)?;
    renderer.enable_external_cyrillic()?;

    Ok(Ready { renderer, tablet })
}

struct App {
    graphics: Option<mpsc::Receiver<Result<Ready>>>,
    splash: Option<launch::Launch>,
    loading_shot: bool,
    assets: mpsc::Receiver<Result<Assets>>,
    def: Definition,
    path: PathBuf,
    settings: Settings,
    window: Option<Arc<Window>>,
    game: Option<Game>,
    smoke: bool,
    hidden: bool,
    error: Option<anyhow::Error>,
    occluded: bool,
}
impl App {
    // A native splash failure must not prevent the game from starting.
    // The capture path surfaces any failure to the automated checks.
    fn update_launch(&mut self, phase: Option<launch::Phase>) -> Result<()> {
        if let Some(splash) = self.splash.as_mut()
            && let Err(e) = match phase {
                Some(p) => splash.present(p),
                None => splash.tick(Instant::now()),
            }
        {
            if self.loading_shot {
                return Err(e);
            }
            eprintln!("Launch artwork unavailable: {e}");
            self.splash = None;
        }
        Ok(())
    }

    fn start(&mut self, el: &ActiveEventLoop) -> Result<()> {
        if self.window.is_none() {
            let testing = self.hidden || self.smoke;
            let mut attributes = Window::default_attributes()
                .with_visible(false)
                .with_active(false)
                .with_title("Winter Roads    /    Nordpass");
            if testing {
                let size = game::qa_size()?;
                attributes = attributes
                    .with_inner_size(PhysicalSize::<u32>::from(size))
                    .with_decorations(false)
                    .with_resizable(false);
                self.settings.screen.actual = size;
            } else {
                let monitor = el
                    .primary_monitor()
                    .or_else(|| el.available_monitors().next())
                    .context("No connected monitor")?;
                let decorated = self.settings.window_mode == settings::WindowMode::Windowed;
                let size = if decorated {
                    PhysicalSize::from(video::MIN)
                } else {
                    monitor.size()
                };
                attributes = attributes
                    .with_position(monitor.position())
                    .with_inner_size(size)
                    .with_decorations(decorated)
                    .with_resizable(decorated);
            }
            let window = Arc::new(el.create_window(attributes)?);
            if !testing {
                video::layout(&window, &mut self.settings)?;
            }
            if !self.hidden || self.loading_shot {
                let capture = self
                    .loading_shot
                    .then(|| self.path.with_file_name("captures"));
                match launch::Launch::new(el, &window, self.settings.language, capture) {
                    Ok(splash) => self.splash = Some(splash),
                    Err(e) if self.loading_shot => return Err(e),
                    Err(e) => eprintln!("Launch artwork unavailable: {e}"),
                }
            }
            self.window = Some(window);
            return Ok(());
        }
        let window = self.window.as_ref().unwrap().clone();
        let Some(graphics) = self.graphics.as_ref() else {
            let assets = match self.assets.try_recv() {
                Ok(a) => a?,
                Err(mpsc::TryRecvError::Disconnected) => anyhow::bail!("Asset loader stopped"),
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
            };
            self.update_launch(Some(launch::Phase::Graphics))?;
            let surface = RenderSurface::new(window)?;
            // DX12 setup can take several seconds. Keep pumping Win32 events.
            let (tx, rx) = mpsc::channel();
            std::thread::Builder::new()
                .name("graphics-loader".into())
                .spawn(move || {
                    let _ = tx.send(prepare(surface, assets));
                })?;
            self.graphics = Some(rx);
            return Ok(());
        };
        let Ready { renderer, tablet } = match graphics.try_recv() {
            Ok(r) => r?,
            Err(mpsc::TryRecvError::Disconnected) => anyhow::bail!("Graphics loader stopped"),
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
        };
        self.update_launch(Some(launch::Phase::Menu))?;
        let mut game = Game::new(
            window,
            renderer,
            self.def.clone(),
            self.settings.clone(),
            self.path.clone(),
            self.smoke,
        );
        game.menu.tablet = tablet;
        self.game = Some(game);
        Ok(())
    }

    fn first_frame(&mut self, el: &ActiveEventLoop) -> Result<()> {
        let game = self.game.as_mut().unwrap();
        game.draw()?;
        if !game.gfx.has_presented() {
            el.set_control_flow(ControlFlow::WaitUntil(
                Instant::now() + Duration::from_millis(10),
            ));
            return Ok(());
        }
        if self.loading_shot {
            el.exit();
        } else if !self.hidden {
            game.window.set_visible(true);
            // Defer a physical display mode switch until the first frame is ready.
            if !self.smoke && game.settings.window_mode == settings::WindowMode::Fullscreen {
                video::apply(&game.window, &mut game.settings)?;
                game.window.request_redraw();
            }
        }
        self.splash = None;
        Ok(())
    }
    fn fail(&mut self, el: &ActiveEventLoop, e: anyhow::Error) {
        self.error = Some(e);
        el.exit();
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.game.is_none()
            && let Err(e) = self.start(el)
        {
            self.fail(el, e);
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if !self.smoke
            && !self.occluded
            && let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && let Some(game) = self.game.as_mut()
            && game.menu.page == menu::Page::Drive
            && game.window.has_focus()
        {
            game.free_look(dx as f32, dy as f32);
        }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            el.exit();
            return;
        }
        let Some(g) = self.game.as_mut() else { return };
        if id != g.window.id()
            || !g.gfx.has_presented()
            || self.hidden
            || self.smoke && !matches!(event, WindowEvent::RedrawRequested)
        {
            return;
        }
        let driving = g.menu.page == menu::Page::Drive && !g.console_open();
        match event {
            WindowEvent::Moved(_)
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. } => {
                if let Err(e) = video::sync(&g.window, &mut g.settings) {
                    eprintln!("Monitor change: {e}");
                }
            }
            WindowEvent::Focused(f) => {
                if !f {
                    g.pause();
                }
            }
            WindowEvent::Occluded(x) => self.occluded = x,
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if event.repeat {
                        g.repeat(k);
                    } else {
                        g.key(k, event.state == ElementState::Pressed);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                g.move_mouse(position.x as f32, position.y as f32)
            }
            WindowEvent::CursorLeft { .. } => g.menu.pointer(None),
            WindowEvent::MouseInput { button, state, .. } => match button {
                MouseButton::Left if g.console_open() => {
                    if state.is_pressed() {
                        g.touch_console();
                    }
                }
                MouseButton::Left if driving => g.pin_view(state.is_pressed()),
                MouseButton::Left if state.is_pressed() => g.click(),
                MouseButton::Left => g.end_drag(),
                MouseButton::Right | MouseButton::Middle if state.is_pressed() => g.center_view(),
                _ => (),
            },
            WindowEvent::MouseWheel { delta, .. } => g.zoom(match delta {
                MouseScrollDelta::LineDelta(_, lines) => lines,
                MouseScrollDelta::PixelDelta(p) => (p.y / 80.) as f32,
            }),
            WindowEvent::RedrawRequested => {
                if let Err(e) = g.draw() {
                    self.fail(el, e);
                    return;
                }
            }
            _ => (),
        }
        let now_driving = g.menu.page == menu::Page::Drive && !g.console_open();
        if !self.smoke && driving != now_driving {
            // Raw deltas keep flowing at a window edge. Release confinement
            // on pause, focus loss and finish, even if LMB is still held.
            if now_driving {
                let _ = g
                    .window
                    .set_cursor_grab(CursorGrabMode::Confined)
                    .or_else(|_| g.window.set_cursor_grab(CursorGrabMode::Locked));
            } else {
                g.pin_view(false);
                let _ = g.window.set_cursor_grab(CursorGrabMode::None);
            }
            g.window.set_cursor_visible(!now_driving);
        }
        if g.quit {
            el.exit();
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if el.exiting() {
            return;
        }
        if self.splash.is_some()
            && let Err(e) = self.update_launch(None)
        {
            self.fail(el, e);
            return;
        }
        if let Some(g) = self.game.as_mut() {
            if !g.gfx.has_presented() {
                if let Err(e) = self.first_frame(el) {
                    self.fail(el, e);
                }
                return;
            }
            if self.hidden {
                el.set_control_flow(ControlFlow::Poll);
                if let Err(e) = g.draw() {
                    self.fail(el, e);
                } else if g.quit {
                    el.exit();
                }
                return;
            }
            if self.occluded && !self.smoke {
                el.set_control_flow(ControlFlow::Wait);
                return;
            }
            if Instant::now() >= g.next {
                g.window.request_redraw();
                el.set_control_flow(ControlFlow::Poll);
            } else {
                el.set_control_flow(ControlFlow::WaitUntil(g.next));
            }
        } else {
            if let Err(e) = self.start(el) {
                self.fail(el, e);
            }
            let poll_loader = Instant::now() + Duration::from_millis(10);
            let wake = self
                .splash
                .as_ref()
                .and_then(launch::Launch::deadline)
                .map_or(poll_loader, |frame| frame.min(poll_loader));
            el.set_control_flow(ControlFlow::WaitUntil(wake));
        }
    }
}
fn main() -> Result<()> {
    let ui_qa = std::env::args().any(|arg| arg == "--ui-qa");
    let smoke = ui_qa || std::env::args().any(|arg| arg == "--smoke" || arg == "--bench");
    let loading_shot = std::env::args().any(|arg| arg == "--loading-shot");
    let hidden = ui_qa || loading_shot || std::env::args().any(|arg| arg == "--hidden");
    let exe = std::env::current_exe()?;
    let root = exe
        .ancestors()
        .skip(1)
        .find(|p| p.join("assets/vehicles/model3.json").is_file())
        .context("Place assets next to winter-roads.exe or in the workspace root")?
        .to_owned();
    let path = root.join("settings.json");
    let def = Definition::read(&root.join("assets/vehicles/model3.json"))?;
    let mut settings = if smoke {
        // The recorded Race inputs are followed by a separate Arcade slalom.
        Settings {
            steering: engine_core::Steering::Race,
            ..Settings::default()
        }
    } else {
        Settings::load(&path)
    };
    if hidden {
        settings.volume = [0; 4];
    }
    let (tx, assets) = mpsc::channel();
    let profile = def.clone();
    std::thread::Builder::new()
        .name("asset-loader".into())
        .spawn(move || {
            let _ = tx.send(Assets::load(&root.join("assets"), &profile));
        })?;
    let mut app = App {
        graphics: None,
        splash: None,
        loading_shot,
        assets,
        def,
        path,
        settings,
        window: None,
        game: None,
        smoke,
        hidden,
        error: None,
        occluded: false,
    };
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(e) = app.error {
        return Err(e);
    }
    Ok(())
}
