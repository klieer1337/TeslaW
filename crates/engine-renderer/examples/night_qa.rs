//! Hidden regression captures for the real DX12 night pipeline.
#[path = "night_qa/snow.rs"]
mod snow;
use anyhow::{Context, Result, ensure};
use engine_core::{Car, Definition, Driver, Weather};
use engine_renderer::{Frame, Optics, Renderer, View};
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

#[derive(Default)]
struct Capture(Option<Result<()>>);

impl ApplicationHandler for Capture {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.0 = Some(run(el));
        el.exit();
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

fn main() -> Result<()> {
    let mut capture = Capture::default();
    EventLoop::new()?.run_app(&mut capture)?;
    capture.0.context("capture did not run")?
}

fn run(el: &ActiveEventLoop) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = root.join("captures/nightfall");
    fs::create_dir_all(&output)?;
    let def = Definition::read(&root.join("assets/vehicles/model3.json"))?;
    let assets = Assets::load(&root.join("assets"), &def)?;
    let size = PhysicalSize::new(1280, 720);
    let attr = Window::default_attributes()
        .with_inner_size(size)
        .with_visible(false)
        .with_active(false);
    let mut gfx = Renderer::new(Arc::new(el.create_window(attr)?), assets)?;
    gfx.resize(size.width, size.height, false);
    gfx.ui.begin(size.width, size.height);
    snow::check(&mut gfx, &def, &root.join("captures/snow"))?;
    if std::env::args().any(|a| a == "--snow-only") {
        return Ok(());
    }
    for name in [
        "low", "high", "snow", "heated", "mist", "passing", "left", "center", "right", "reverse",
        "front", "rear", "tail", "day", "dome", "dark", "bank", "powder",
    ] {
        let s = if matches!(name, "low" | "high") {
            0.
        } else {
            107.
        };
        let mut car = Car::spawn(s);
        if name == "reverse" {
            car.vel = car.rot() * Vec3::Z * 2.;
        }
        let mut traffic = vec![
            Driver::new(s - 10., 1., 18.),
            Driver::new(s - 14., -1., 20.),
            Driver::new(s + 25., 1., 17.),
        ];
        if matches!(name, "low" | "high" | "front" | "rear" | "tail") {
            traffic.clear();
        }
        if name == "passing" {
            traffic.push(Driver::new(s + 8., -1., 24.));
        }
        let drift = matches!(name, "bank" | "powder");
        if drift {
            car.pos = engine_core::road::point(s, 9.16);
            car.equip(engine_core::Customization {
                rims: 2,
                suspension: 2,
                tires: 2,
                ..Default::default()
            });
            let w = Weather::new(4, 14., 1.);
            for _ in 0..180 {
                car.step(&def, Default::default(), &w, engine_core::STEP);
            }
            let mm = if name == "bank" { 0. } else { 22. };
            car.winter.snow = engine_core::BodySnow {
                roof: mm,
                hood: mm,
                deck: mm,
                windshield: mm,
                ..Default::default()
            };
        }
        let preset = if drift {
            4
        } else if matches!(name, "snow" | "heated" | "mist") {
            6
        } else {
            0
        };
        let weather = Weather::new(preset, if name == "day" || drift { 14. } else { 23. }, 1.);
        if preset == 6 {
            car.winter.snow.windshield = 4.75;
        }
        let (eye, aim, fov) = match name {
            "dome" | "dark" => (Vec3::from(def.eye), Vec3::new(-0.25, 0.74, -1.42), 70.),
            "bank" | "powder" => (
                Vec3::new(-3.92, 1.77, -5.82),
                Vec3::new(0., 0.67, -0.21),
                29.,
            ),
            "left" => (def.eye.into(), Vec3::new(-0.92, 0.96, -0.56), 22.),
            "center" => (def.eye.into(), Vec3::new(0., 1.206, -0.25), 22.),
            "right" => (def.eye.into(), Vec3::new(0.92, 0.96, -0.56), 14.),
            "front" => (Vec3::new(2.4, 1.08, -5.7), Vec3::new(0., 0.74, -0.71), 27.),
            "tail" | "rear" => (Vec3::new(-1.85, 1.34, 5.75), Vec3::new(0., 0.72, 0.88), 26.),
            "reverse" => (def.eye.into(), Vec3::new(-0.04, 0.79, -0.65), 54.),
            _ => (Vec3::from(def.eye), Vec3::new(-0.26, 0.64, -9.), 75.),
        };
        let camera = View {
            eye: car.pos + car.body() * eye,
            aim: car.pos + car.body() * aim,
            fov,
        };
        let optics = Optics {
            high: if name == "high" { 1. } else { 0. },
            mist: if name == "mist" { 0.84 } else { 0. },
            heat: if name == "heated" { 1. } else { 0. },
            blink: [matches!(name, "front" | "rear" | "dome" | "dark"); 2],
            dome: (name == "dome") as u8 as f32,
            lever: if name == "dome" { -1. } else { 0. },
            stalk: (name == "dome") as u8 as f32,
        };
        let frame = Frame {
            camera,
            car: &car,
            drivers: &traffic,
            vehicle: &def,
            time: 2.5,
            weather,
            color: [0.54, 0.008, 0.016],
            customization: car.setup,
            optics,
            lights: name != "day",
            shadows: 2,
            reflections: true,
            textures: true,
            aa: 2,
            bloom: true,
            effects: 2,
            wipers: Default::default(),
        };
        gfx.draw(&frame, None)?;
        gfx.draw(&frame, Some(&output.join(format!("{name}.png"))))?;
        eprintln!("captured {name}");
    }
    // Identical sky, camera and flake positions. Only the time spent
    // exposed to snowfall and the real wiper linkage are advanced.
    let mut car = Car::spawn(30.);
    let weather = Weather::new(3, 14., 1.);
    let mut wipers = engine_core::Wipers::default();
    let mut ticks = 0;
    for _ in 0..480 {
        car.step(
            &def,
            Default::default(),
            &Weather::new(0, 14., 1.),
            engine_core::STEP,
        );
    }
    for second in [0, 4, 15, 45] {
        while ticks < second * 240 {
            car.step(&def, Default::default(), &weather, engine_core::STEP);
            wipers.advance(engine_core::STEP, weather, 0.);
            ticks += 1;
        }
        eprintln!(
            "{second}s deposit {:.3} glass {:.3}",
            car.winter.snow.roof, car.winter.snow.windshield
        );
        for (view, eye, aim, fov) in [
            (
                "flake",
                Vec3::new(-0.02, 3.54, -4.55),
                Vec3::new(0., 0.91, -0.65),
                38.,
            ),
            (
                "roof",
                Vec3::from(def.eye),
                Vec3::new(0.23, 1.71, 0.54),
                78.,
            ),
        ] {
            let frame = Frame {
                camera: View {
                    eye: car.pos + car.body() * eye,
                    aim: car.pos + car.body() * aim,
                    fov,
                },
                car: &car,
                drivers: &[],
                vehicle: &def,
                time: 2.5,
                weather,
                color: [0.54, 0.008, 0.016],
                customization: car.setup,
                optics: Default::default(),
                lights: false,
                shadows: 2,
                reflections: true,
                textures: true,
                aa: 2,
                bloom: true,
                effects: 2,
                wipers,
            };
            gfx.draw(&frame, None)?;
            gfx.draw(
                &frame,
                Some(&output.join(format!("{view}-{second:02}.png"))),
            )?;
        }
    }
    // Hold a fixed road position and wheel speed to compare the same
    // overhead view at 217 km/h without changes in trees or sky lighting.
    let mut fast = Car::spawn(30.);
    let start = fast.pos;
    let weather = Weather::new(4, 16., 1.);
    let speed = 217. / 3.6;
    let mut wipers = engine_core::Wipers::default();
    for second in 0..=20 {
        if second > 0 {
            for _ in 0..240 {
                fast.pos = start;
                fast.vel = fast.rot() * Vec3::NEG_Z * speed;
                for wheel in &mut fast.wheels {
                    wheel.omega = speed / def.radius;
                }
                fast.step(&def, Default::default(), &weather, engine_core::STEP);
                wipers.advance(engine_core::STEP, weather, speed);
            }
        }
        if !matches!(second, 0 | 20) {
            continue;
        }
        fast.pos = start;
        fast.yaw = Car::spawn(30.).yaw;
        fast.pitch = 0.;
        fast.roll = 0.;
        fast.vel = fast.rot() * Vec3::NEG_Z * speed;
        let frame = Frame {
            camera: View {
                eye: fast.pos + fast.body() * Vec3::from(def.eye),
                aim: fast.pos + fast.body() * Vec3::new(0.23, 1.71, 0.54),
                fov: 78.,
            },
            car: &fast,
            drivers: &[],
            vehicle: &def,
            time: 2.5,
            weather,
            color: [0.54, 0.008, 0.016],
            customization: fast.setup,
            optics: Default::default(),
            lights: false,
            shadows: 2,
            reflections: true,
            textures: true,
            aa: 2,
            bloom: true,
            effects: 2,
            wipers,
        };
        gfx.draw(&frame, None)?;
        gfx.draw(&frame, Some(&output.join(format!("fast-{second:02}.png"))))?;
        eprintln!("217 km/h {second}s deposit {:.3}", fast.winter.snow.roof);
    }
    let mut previous = [0., 0.];
    for second in [0, 4, 15, 45] {
        let photo = image::open(output.join(format!("flake-{second:02}.png")))?.to_rgb8();
        // Measure blue-channel brightness on red paint and on dark
        // panoramic glass independently of the moving front blades.
        for (i, (y, h)) in [(472, 110), (137, 60)].into_iter().enumerate() {
            let mut sum = 0u32;
            for x in 538..742 {
                for j in y..y + h {
                    sum += u32::from(photo.get_pixel(x, j)[2]);
                }
            }
            let mean = sum as f32 / (204 * h) as f32;
            eprintln!("{second}s region {i} mean {mean:.2}");
            ensure!(
                mean > previous[i] + 1.,
                "snow not increasing on region {i} at {second}s"
            );
            previous[i] = mean;
        }
    }
    for (a, b) in [
        ("fast-00", "fast-20"),
        ("flake-00", "flake-04"),
        ("flake-04", "flake-15"),
        ("flake-15", "flake-45"),
        ("roof-00", "roof-04"),
        ("roof-04", "roof-15"),
        ("roof-15", "roof-45"),
        ("low", "high"),
        ("tail", "rear"),
        ("mist", "heated"),
        ("dark", "dome"),
        ("bank", "powder"),
    ] {
        let load =
            |name: &str| image::open(output.join(format!("{name}.png"))).map(|p| p.to_rgb8());
        let first = load(a)?;
        let second = load(b)?;
        let changed = first
            .pixels()
            .zip(second.pixels())
            .filter(|(p, q)| (0..3).any(|k| p[k].abs_diff(q[k]) > 12))
            .count();
        eprintln!("{a} vs {b} | {changed} changed pixels");
        ensure!(changed > 350, "no visible change from {a} to {b}");
    }
    Ok(())
}
