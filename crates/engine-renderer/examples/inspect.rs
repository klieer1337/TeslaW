//! cargo run --release -p engine-renderer --features visual-tools --example inspect
#[path = "inspect/motion.rs"]
mod motion;
#[path = "inspect/visibility.rs"]
mod visibility;
// Standalone diagnostic binary. Reuse the game's screen primitives without
// introducing a dependency from the rendering library back to the game.
#[allow(dead_code)]
#[path = "../../../game/winter-roads/src/ui.rs"]
mod external_ui;
use anyhow::{Context, Result, ensure};
use engine_core::{Car, Definition, Simulation, Weather};
use engine_renderer::{Frame, Renderer, View, inspect::Mode};
use engine_scene::Assets;
use glam::Vec3;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

const SURFACES: [&str; 4] = ["aggregate", "powder", "bark", "leather"];
const MODES: [Mode; 9] = [
    Mode::Lit,
    Mode::Normals,
    Mode::Material,
    Mode::Albedo,
    Mode::Shadows,
    Mode::Lod,
    Mode::Wireframe,
    Mode::Atlas(0),
    Mode::Bough(0),
];

/// Check the four displayed channels against the actual disk image. The
/// inspector uses a square in each quadrant, with no sRGB transform or AA.
fn check_layer(shaders: &Path, layer: u8, img: &image::RgbImage) -> Result<()> {
    let name = SURFACES[layer as usize];
    let file = shaders.join("../textures").join(format!("{name}.png"));
    let source = image::open(file)?.into_rgba8();
    let (w, h) = img.dimensions();
    let side = w.min(h) / 2;
    for channel in 0..4 {
        let left = (w / 2 - side) / 2 + (channel % 2) * w / 2;
        let top = (h / 2 - side) / 2 + (channel / 2) * h / 2;
        for y in 0..side {
            for x in 0..side {
                let texel = |i| (2 * i + 1) * source.width() / (2 * side);
                let expected = source.get_pixel(texel(x), texel(y))[channel as usize];
                let actual = img.get_pixel(left + x, top + y);
                ensure!(
                    actual.0.iter().all(|c| c.abs_diff(expected) <= 1),
                    "{name} channel {channel}, preview at {x},{y}: {actual:?} expected {expected}"
                );
            }
        }
    }
    Ok(())
}

struct Inspector {
    window: Arc<Window>,
    renderer: Renderer,
    vehicle: Definition,
    drivers: [engine_core::Driver; 5],
    shaders: PathBuf,
    mode: Mode,
    camera: usize,
    weather: usize,
    times: Vec<f32>,
    error: bool,
    hud: bool,
}

impl Inspector {
    fn new(el: &ActiveEventLoop, hidden: bool) -> Result<Self> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let vehicle = Definition::read(&root.join("vehicles/model3.json"))?;
        let assets = Assets::load(&root, &vehicle)?;
        let attr = Window::default_attributes()
            .with_inner_size(PhysicalSize::new(1280, 720))
            .with_title("Winter Roads    /    Visual inspector")
            .with_visible(!hidden);
        let window = Arc::new(el.create_window(attr)?);
        let mut renderer = Renderer::new(window.clone(), assets)?;
        renderer.resize(1280, 720, false);
        let drivers = Simulation::new(vehicle.clone(), Weather::new(2, 14., 1.)).drivers();
        Ok(Self {
            window,
            renderer,
            vehicle,
            drivers,
            shaders: root.join("shaders"),
            mode: Mode::Lit,
            camera: 0,
            weather: 2,
            times: Vec::new(),
            error: false,
            hud: true,
        })
    }
    fn switch(&mut self, mode: Mode) -> Result<()> {
        self.renderer.reload_visual(&self.shaders, mode)?;
        self.mode = mode;
        self.times.clear();
        self.error = false;
        Ok(())
    }
    fn overlay(&mut self, w: u32, h: u32) {
        let [near, far, hdr, post, rear] = self.renderer.draws();
        let times = self
            .renderer
            .profile()
            .last()
            .zip(self.renderer.profile_extra().last());
        let (gpu, effects) = match times {
            Some(([a, b, c], [p, r])) => (
                format!("GPU   near {a:.3}    far {b:.3}    HDR {c:.3} ms"),
                format!(
                    "Rear {r:.3}    post + HUD {p:.3}    sum {:.3} ms",
                    a + b + c + p + r
                ),
            ),
            None => ("GPU   waiting for timestamps".to_owned(), String::new()),
        };
        let ui = &mut self.renderer.ui;
        ui.begin(w, h);
        use external_ui::*;
        let desc = match self.mode {
            Mode::Lit => "Production lighting",
            Mode::Normals => "World XYZ    /    RGB",
            Mode::Material => "Input    /    R roughness    G metallic    B type",
            Mode::Albedo => "Base colour    /    before shading",
            Mode::Shadows => "Teal near    /    orange far    /    grey outside",
            Mode::Wireframe => "Triangle edges    /    meshes",
            Mode::Lod => "Cars green / orange     Trees teal / gold",
            Mode::Atlas(_) | Mode::Bough(_) => "Left RGB    /    right alpha    /    [ ] mip",
            Mode::Surface(..) => "Top slopes X / Y     Bottom relief / roughness",
        };
        let heading = match self.mode {
            Mode::Surface(layer, mip) => format!(
                "{}     /     mip {mip}     /     [ ] change mip",
                SURFACES[layer as usize]
            ),
            Mode::Atlas(mip) => format!("Spruce     /     mip {mip}"),
            Mode::Bough(mip) => format!("Branch     /     mip {mip}"),
            _ => format!(
                "{:?}    /    camera {}    /    weather {}",
                self.mode,
                self.camera + 1,
                self.weather
            ),
        };
        let x = EDGE + 18.;
        panel(ui, [EDGE, EDGE, 420., 258.], RADIUS, alpha(BASE, 0.94));
        ui.text([x, EDGE + 13.], LABEL, 0., true, WHITE, &heading);
        ui.text([x, EDGE + 43.], SMALL, 0., false, DIM, desc);
        ui.rect([x, EDGE + 78., 384., 1.], LINE);
        let draws = format!(
            "Draws   {}     Sun {near}+{far}     HDR {hdr}     Rear {rear}     Post {post}",
            near + far + hdr + post + rear
        );
        for (i, line) in [gpu, effects, draws].iter().enumerate() {
            ui.text(
                [x, EDGE + 91. + i as f32 * 24.],
                SMALL,
                0.,
                false,
                WHITE,
                line,
            );
        }
        let avg = self.times.iter().sum::<f32>() / self.times.len().max(1) as f32;
        if avg > 0. {
            ui.text(
                [x, EDGE + 174.],
                19.,
                0.,
                true,
                FOCUS,
                &format!(
                    "{:.0} fps      {avg:.2} ms/frame      16.7 ms scale",
                    1000. / avg
                ),
            );
        }
        ui.rect([x, EDGE + 205., 384., 36.], RAISED);
        for (i, &ms) in self.times.iter().enumerate() {
            let bar = (ms * 36. / 16.667).clamp(1., 36.);
            ui.rect(
                [x + i as f32 * 2., EDGE + 241. - bar, 2., bar],
                if ms > 16.667 { RED } else { FOCUS },
            );
        }
        let y = ui.height - EDGE - 76.;
        panel(ui, [EDGE, y, ui.width - 2. * EDGE, 76.], RADIUS, DARK);
        let mut u = x;
        for (key, label) in [
            ("1", "Lit"),
            ("2", "Normals"),
            ("3", "Material"),
            ("4", "Albedo"),
            ("5", "Shadows"),
            ("6", "LOD"),
            ("7", "Wire"),
            ("8", "Tree"),
            ("9", "Branch"),
            ("0", "Layers"),
        ] {
            u = hint(ui, u, y + 8., key, label);
        }
        let mut u = x;
        for (key, label) in [
            ("C", "Camera"),
            ("W", "Weather"),
            ("H", "HUD"),
            ("R", "Reload"),
            ("Esc", "Exit"),
        ] {
            u = hint(ui, u, y + 42., key, label);
        }
        if self.error {
            panel(ui, [EDGE, EDGE + 268., 420., 62.], RADIUS, DARK);
            icon(ui, Icon::Warning, x + 12., EDGE + 299., RED);
            ui.text([x + 40., EDGE + 275.], BODY, 0., true, RED, "Reload failed");
            ui.text(
                [x + 40., EDGE + 301.],
                SMALL,
                0.,
                false,
                WHITE,
                "Previous view kept. See the terminal for details.",
            );
        }
    }

    fn draw(&mut self, output: Option<&Path>, overlay: bool) -> Result<()> {
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        if overlay && self.hud {
            self.overlay(size.width, size.height);
        } else {
            self.renderer.ui.begin(size.width, size.height);
        }
        let mut weather = Weather::new(self.weather, if self.weather == 6 { 23. } else { 14. }, 1.);
        if self.mode != Mode::Lit {
            weather.precip = 0.;
        }
        let mut car = Car::spawn(0.);
        car.steer = 0.16;
        let (eye, aim, fov) = match self.camera {
            1 => (
                Vec3::from(self.vehicle.eye),
                Vec3::new(-0.4, 1.04, -1.7),
                74.,
            ),
            2 => (Vec3::new(0., 2.52, 6.45), Vec3::new(0., 1.08, -3.3), 53.),
            3 => (Vec3::new(0., 5., 8.), Vec3::new(0., 0., -27.), 36.),
            _ => (Vec3::new(-3.9, 1.22, -4.7), Vec3::Y * 0.75, 32.),
        };
        let frame = Frame {
            wipers: Default::default(),
            camera: View {
                eye: car.pos + car.body() * eye,
                aim: car.pos + car.body() * aim,
                fov,
            },
            car: &car,
            drivers: &self.drivers,
            vehicle: &self.vehicle,
            weather,
            time: 2.5,
            color: [0.54, 0.58, 0.62],
            customization: Default::default(),
            optics: Default::default(),
            lights: true,
            shadows: 2,
            reflections: self.mode == Mode::Lit,
            textures: true,
            aa: if self.mode == Mode::Lit { 2 } else { 0 },
            bloom: true,
            effects: 2,
        };
        self.renderer.draw(&frame, output)
    }

    fn batch(&mut self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir.parent().unwrap())?;
        fs::create_dir(dir).context("use a new capture directory")?;
        if std::env::args().any(|arg| arg == "--overlay") {
            for mode in MODES.into_iter().chain([Mode::Surface(0, 0)]) {
                self.switch(mode)?;
                for _ in 0..24 {
                    let t = Instant::now();
                    self.draw(None, true)?;
                    self.record(t.elapsed().as_secs_f32());
                }
                self.draw(Some(&dir.join(format!("{mode:?}.png"))), true)?;
            }
            self.error = true;
            return self.draw(Some(&dir.join("reload-error.png")), true);
        }
        let layers = (0..SURFACES.len() as u8).map(|i| Mode::Surface(i, 0));
        for mode in MODES.into_iter().chain(layers).chain([
            Mode::Surface(3, 9),
            Mode::Bough(7),
            Mode::Atlas(7),
        ]) {
            if let Err(e) = self.switch(mode) {
                if mode == Mode::Wireframe && e.to_string().contains("line mode unavailable") {
                    eprintln!("{e}");
                    continue;
                }
                return Err(e);
            }
            self.camera = match mode {
                Mode::Shadows => 3,
                Mode::Lod => 2,
                Mode::Lit => 1,
                _ => 0,
            };
            self.draw(None, false)?;
            let counts = self.renderer.draws();
            ensure!(
                counts[0] > 0 && counts[1] > 0 && counts[2] > 0 && counts[3] == 2,
                "invalid draw counts {counts:?}"
            );
            ensure!(
                (counts[4] > 0) == (self.camera == 1),
                "rear camera count {counts:?}"
            );
            let path = dir.join(format!("{mode:?}.png"));
            self.draw(Some(&path), false)?;
            println!("{mode:?}  draws {counts:?}");
            let img = image::open(path)?.into_rgb8();
            let min = img.as_raw().iter().min().unwrap();
            let max = img.as_raw().iter().max().unwrap();
            ensure!(max - min > 32, "missing content in {mode:?}");
            if let Mode::Surface(layer, 0) = mode {
                check_layer(&self.shaders, layer, &img)?;
            }
            if mode == Mode::Lod {
                let full = img.pixels().any(|p| p[1] > 245 && p[0] < 100);
                let far = img.pixels().any(|p| p[0] > 245 && p[1] < 125);
                ensure!(full && far, "LOD comparison must contain both meshes");
            }
        }
        // Introduce a syntax error in memory. An invalid edit must not change
        // the active shader set or the resulting pixels of the fixed scene.
        let failure = self.renderer.reload_visual_from(Mode::Lit, |file| {
            if file == "post.wgsl" {
                return Ok("fn broken(".into());
            }
            Ok(fs::read_to_string(self.shaders.join(file))?)
        });
        ensure!(failure.is_err(), "accepted invalid post.wgsl");
        let fallback = dir.join("reload_fallback.png");
        self.draw(Some(&fallback), false)?;
        ensure!(
            fs::read(fallback)? == fs::read(dir.join("Atlas(7).png"))?,
            "fallback image changed"
        );
        self.switch(Mode::Lit)?;
        self.camera = 2;
        self.weather = 6;
        self.renderer.reset_profile();
        for _ in 0..96 {
            let t = Instant::now();
            self.draw(None, true)?;
            self.record(t.elapsed().as_secs_f32());
        }
        let counts = self.renderer.draws();
        ensure!(
            counts[0] == 0 && counts[1] == 0 && counts[2] > 0,
            "night passes {counts:?}"
        );
        println!("Night  draws {counts:?}");
        self.draw(Some(&dir.join("telemetry.png")), true)?;
        let size = self.window.inner_size();
        self.renderer.ui.begin(size.width, size.height);
        motion::check(&mut self.renderer, &self.vehicle, dir)?;
        visibility::check(&mut self.renderer, &self.vehicle, dir)
    }

    fn record(&mut self, seconds: f32) {
        if self.times.len() == 192 {
            self.times.remove(0);
        }
        self.times.push(seconds * 1000.);
    }

    fn key(&mut self, key: KeyCode) {
        use KeyCode::*;
        let keys = [
            Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
        ];
        let mode = if let Some(i) = keys.iter().position(|k| *k == key) {
            MODES[i]
        } else {
            match (key, self.mode) {
                (KeyR, m) => m,
                (KeyH, _) => {
                    self.hud = !self.hud;
                    return;
                }
                (Digit0, Mode::Surface(layer, mip)) => {
                    Mode::Surface((layer + 1) % SURFACES.len() as u8, mip)
                }
                (Digit0, _) => Mode::Surface(0, 0),
                (BracketRight, Mode::Atlas(i)) => Mode::Atlas((i + 1).min(7)),
                (BracketLeft, Mode::Atlas(i)) => Mode::Atlas(i.saturating_sub(1)),
                (BracketRight, Mode::Bough(i)) => Mode::Bough((i + 1).min(7)),
                (BracketLeft, Mode::Bough(i)) => Mode::Bough(i.saturating_sub(1)),
                (BracketRight, Mode::Surface(layer, i)) => Mode::Surface(layer, (i + 1).min(9)),
                (BracketLeft, Mode::Surface(layer, i)) => Mode::Surface(layer, i.saturating_sub(1)),
                (KeyC, _) => {
                    self.camera = (self.camera + 1) % 4;
                    self.renderer.reset_profile();
                    self.times.clear();
                    return;
                }
                (KeyW, _) => {
                    self.weather = (self.weather + 1) % 8;
                    self.renderer.reset_profile();
                    self.times.clear();
                    return;
                }
                _ => return,
            }
        };
        if let Err(err) = self.switch(mode) {
            self.error = true;
            eprintln!("{err:#}");
        }
    }
}

#[derive(Default)]
struct App {
    inspector: Option<Inspector>,
    output: Option<PathBuf>,
    error: Option<anyhow::Error>,
    last: Option<Instant>,
}
impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.inspector.is_some() {
            return;
        }
        let result = Inspector::new(el, self.output.is_some()).and_then(|mut inspector| {
            if let Some(dir) = &self.output {
                inspector.batch(dir)?;
                el.exit();
            } else {
                inspector.window.request_redraw();
                self.inspector = Some(inspector);
            }
            Ok(())
        });
        if let Err(err) = result {
            self.error = Some(err);
            el.exit();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(view) = &mut self.inspector else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                view.renderer.resize(size.width, size.height, false);
                view.window.request_redraw();
            }
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if k == KeyCode::Escape {
                        el.exit();
                    } else {
                        view.key(k);
                        self.last = None;
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let size = view.window.inner_size();
                if size.width == 0 || size.height == 0 {
                    self.last = None;
                    return;
                }
                let now = Instant::now();
                if let Some(t) = self.last.replace(now) {
                    view.record(now.duration_since(t).as_secs_f32());
                }
                if let Err(err) = view.draw(None, true) {
                    self.error = Some(err);
                    el.exit();
                    return;
                }
                view.window.request_redraw();
            }
            _ => {}
        }
    }
}

fn main() -> Result<()> {
    let mut app = App::default();
    if let Some(label) = std::env::args().nth(1) {
        ensure!(
            !label.is_empty()
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
            "invalid run label"
        );
        app.output = Some(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../captures/visual")
                .join(label),
        );
    }
    EventLoop::new()?.run_app(&mut app)?;
    if let Some(err) = app.error {
        return Err(err);
    }
    Ok(())
}
