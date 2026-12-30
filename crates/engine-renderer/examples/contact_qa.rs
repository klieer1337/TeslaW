//! Hidden, repeatable damage views. Usage: cargo run --release -p engine-renderer --example contact_qa -- run01
use anyhow::{Context, Result, ensure};
use engine_core::{Car, Controls, Definition, STEP, Weather, road};
use engine_renderer::{Frame, Renderer, View};
use engine_scene::Assets;
use glam::Vec3;
use std::{fs, path::Path, sync::Arc};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

struct Capture(Option<Result<()>>);
impl ApplicationHandler for Capture {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.0 = Some(run(el));
        el.exit();
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}
fn main() -> Result<()> {
    let mut capture = Capture(None);
    EventLoop::new()?.run_app(&mut capture)?;
    capture.0.context("capture did not run")?
}
fn run(el: &ActiveEventLoop) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let label = std::env::args()
        .nth(1)
        .context("expected a fresh run name")?;
    ensure!(
        !label.is_empty()
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    );
    let folder = root.join("captures/contact").join(label);
    fs::create_dir_all(folder.parent().unwrap())?;
    fs::create_dir(&folder)?;
    let def = Definition::read(&root.join("assets/vehicles/model3.json"))?;
    let assets = Assets::load(&root.join("assets"), &def)?;
    let window = el.create_window(
        Window::default_attributes()
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(1280, 720)),
    )?;
    let mut gfx = Renderer::new(Arc::new(window), assets)?;
    gfx.resize(1280, 720, false);
    gfx.ui.begin(1280, 720);
    let sky = Weather::new(0, 14., 1.);
    for (name, angle, speed, slide, eye) in [
        ("front", 90., 17., 0., Vec3::new(2.85, 1.67, -4.65)),
        ("rear", -90., 15., 0., Vec3::new(2.85, 1.67, 4.65)),
        ("side", 0., 10., 12., Vec3::new(5.36, 1.47, -2.14)),
        ("scrape", 0., 2.7, 21., Vec3::new(4.21, 1.41, 3.98)),
        ("corner", 80., 22., 3., Vec3::new(2.91, 1.52, -4.55)),
    ] {
        let station = 30.;
        let mut c = Car::spawn(station);
        c.yaw += f32::to_radians(angle);
        let road_rotation = Car::spawn(station).rot();
        c.pos = road::point(
            station,
            road::RAIL_FACE - if name == "scrape" { 1.08 } else { 2.7 },
        );
        c.vel = road_rotation * Vec3::new(speed, 0., -slide);
        for w in &mut c.wheels {
            w.omega = slide / def.radius;
        }
        for _ in 0..360 {
            c.step(&def, Controls::default(), &sky, STEP);
            if c.hit.serial != 0 {
                break;
            }
        }
        ensure!(c.hit.serial > 0, "{name}: no impact");
        eprintln!("{name} {:?} impulse {:.2}", c.dents, c.hit.strength);
        for stage in ["contact", "detail"] {
            if stage == "contact" {
                for _ in 0..32 {
                    c.step(&def, Controls::default(), &sky, STEP);
                }
            } else {
                // Inspect the same damaged shell clear of the rail, after debris settles.
                c.pos = Car::spawn(station).pos;
                c.yaw = road::heading(station);
                c.hit.age = 2.;
                c.scrape = 0.;
            }
            let frame = Frame {
                wipers: Default::default(),
                camera: View {
                    eye: c.pos + c.rot() * eye,
                    aim: c.pos + Vec3::Y * 0.73,
                    fov: 36.,
                },
                car: &c,
                drivers: &[engine_core::Driver::new(168., 1., 0.)],
                vehicle: &def,
                time: 2.5,
                weather: sky,
                color: [0.54, 0.008, 0.016],
                lights: true,
                shadows: 2,
                reflections: true,
                textures: true,
                aa: 2,
                bloom: true,
                effects: 2,
            };
            gfx.draw(&frame, Some(&folder.join(format!("{name}-{stage}.png"))))?;
        }
    }
    Ok(())
}
