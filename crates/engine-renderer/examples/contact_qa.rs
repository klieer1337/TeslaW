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
    // Independent check against every real vertex of the detached shell.
    let (mut shell, _) = engine_scene::load_car(&root.join("assets").join(&def.file), &def)?;
    engine_scene::segment_bumpers(&mut shell);
    let window = el.create_window(
        Window::default_attributes()
            .with_visible(false)
            .with_active(false)
            .with_inner_size(PhysicalSize::new(1280, 720)),
    )?;
    let mut gfx = Renderer::new(Arc::new(window), assets)?;
    gfx.resize(1280, 720, false);
    gfx.ui.begin(1280, 720);
    let sky = Weather::new(0, 14., 1.);
    // Front window corners by the mirrors, from both seats. Reproduce
    // repeated side impacts without changing the camera between them.
    for sign in [-1., 1.] {
        let view = if sign < 0. { "left" } else { "right" };
        let mut parked = Car::spawn(30.);
        for (stage, speed) in [
            ("clean", 0.),
            ("crack", 7.5),
            ("chips", 2.3),
            ("break", 2.5),
            ("repeat", 5.),
        ] {
            if speed > 0. {
                let mut hit = parked.clone();
                hit.pos = road::point(30., sign * (road::RAIL_FACE - 0.944));
                hit.vel = hit.rot() * Vec3::X * sign * speed;
                for _ in 0..6 {
                    hit.step(&def, Default::default(), &sky, STEP);
                    if hit.hit.serial != 0 {
                        break;
                    }
                }
                ensure!(hit.hit.serial != 0, "missing side impact");
                parked.dents = hit.dents;
                parked.damage = hit.damage;
            }
            eprintln!(
                "{view} {stage} {:?} {:?}",
                parked.dents.sides, parked.dents.glass_repeat
            );
            let camera = View {
                eye: parked.pos + parked.body() * Vec3::new(sign * 0.45, 1.17, 0.188),
                aim: parked.pos + parked.body() * Vec3::new(sign * 1.14, 1.08, -0.29),
                fov: 82.,
            };
            let frame = Frame {
                camera,
                car: &parked,
                drivers: &[],
                vehicle: &def,
                time: 2.5,
                weather: sky,
                color: [0.54, 0.008, 0.016],
                customization: parked.setup,
                optics: Default::default(),
                lights: false,
                shadows: 2,
                reflections: true,
                textures: true,
                aa: 2,
                bloom: true,
                effects: 2,
                wipers: Default::default(),
            };
            gfx.draw(&frame, None)?;
            gfx.draw(
                &frame,
                Some(&folder.join(format!("pane-{view}-{stage}.png"))),
            )?;
        }
    }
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
        let mut drop = c.clone();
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
                customization: Default::default(),
                optics: Default::default(),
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
        if matches!(name, "corner" | "rear") {
            for suspension in 0..3 {
                let mut parked = Car::spawn(station);
                parked.dents = c.dents;
                parked.damage = c.damage;
                for (to, from) in parked.wheels.iter_mut().zip(c.wheels) {
                    to.damage = from.damage;
                    to.angle = from.angle;
                }
                parked.loose = c.loose;
                parked.equip(engine_core::Customization {
                    rims: 2,
                    tires: 2,
                    suspension,
                    ..Default::default()
                });
                let weather = Weather::new(1, 14., 1.);
                for _ in 0..600 {
                    parked.step(&def, Controls::default(), &weather, STEP);
                }
                let index = if name == "rear" { 3 } else { 1 };
                let hub = def.hub(index);
                let eye = hub + Vec3::new(1.86, 0.44, 0.43 * hub.z.signum());
                let camera = View {
                    eye: parked.pos + parked.body() * eye,
                    aim: parked.pos + parked.body() * (hub + Vec3::Y * 0.068),
                    fov: 31.,
                };
                let frame = Frame {
                    camera,
                    car: &parked,
                    drivers: &[],
                    vehicle: &def,
                    time: 2.5,
                    weather,
                    color: [0.54, 0.008, 0.016],
                    customization: parked.setup,
                    optics: Default::default(),
                    lights: false,
                    shadows: 2,
                    reflections: true,
                    textures: true,
                    aa: 2,
                    bloom: true,
                    effects: 2,
                    wipers: Default::default(),
                };
                gfx.draw(
                    &frame,
                    Some(&folder.join(format!("{name}-arch-{suspension}.png"))),
                )?;
            }
        }
        let Some(index) = drop.loose.iter().position(Option::is_some) else {
            continue;
        };
        let night = Weather::new(if name == "corner" { 3 } else { 0 }, 23., 1.);
        // Keep the impact speed and spin, move the drop clear of the guardrail
        // and out of the vehicle's shadow for a low-angle inspection.
        let piece = drop.loose[index].as_mut().unwrap();
        piece.center =
            road::point(station, if name == "corner" { 8.4 } else { road::OUTER }) + Vec3::Y * 0.68;
        drop.pos = road::point(station + 11., road::INNER);
        drop.vel = Vec3::ZERO;
        drop.yaw = road::heading(station);
        for _ in 0..1680 {
            drop.step(&def, Controls::default(), &night, STEP);
        }
        let piece = drop.loose[index].unwrap();
        ensure!(piece.is_resting(), "{name} never settled {piece:?}");
        let clearance = shell
            .vertices
            .iter()
            .filter(|v| v.props[3] == 20. + index as f32)
            .map(|v| {
                let p = piece.center
                    + piece.orientation * (Vec3::from(v.p) - engine_core::LoosePanel::pivot(index));
                p.y - road::snow_height(p, night.cover)
            })
            .fold(f32::INFINITY, f32::min);
        eprintln!("{name} settled, clearance {:.3} mm", 1000. * clearance);
        let mut axis = piece.orientation * Vec3::X;
        axis.y = 0.;
        axis = axis.normalize();
        let normal = axis.cross(Vec3::Y);
        let camera = View {
            eye: piece.center + normal * 3.1 + axis * 1.14 + Vec3::Y * 0.98,
            aim: piece.center,
            fov: 26.,
        };
        let frame = Frame {
            camera,
            car: &drop,
            drivers: &[],
            vehicle: &def,
            time: 7.,
            weather: night,
            color: [0.54, 0.008, 0.016],
            customization: Default::default(),
            optics: Default::default(),
            lights: false,
            shadows: 2,
            reflections: true,
            textures: true,
            aa: 2,
            bloom: true,
            effects: 2,
            wipers: Default::default(),
        };
        gfx.draw(&frame, Some(&folder.join(format!("{name}-rest.png"))))?;
        ensure!(
            (-0.005..=0.002).contains(&clearance),
            "{name}: gap {clearance}"
        );
    }
    Ok(())
}
