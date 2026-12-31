//! Reproducible snow calibration. Use a short virtual rolling road so
//! each sample sees the same surface and lighting, including the shoulder.
use anyhow::{Result, ensure};
use engine_core::{BodySnow, Car, Definition, PRESETS, STEP, Weather, road};
use engine_renderer::{Frame, Renderer, View};
use glam::Vec3;
use std::{fmt::Write, fs, path::Path};

fn roll(def: &Definition, w: Weather, kph: f32, x: f32, seconds: u32) -> BodySnow {
    let speed = kph / 3.6;
    let mut car = Car::spawn(30.);
    let origin = road::point(30., x);
    let yaw = car.yaw;
    for _ in 0..seconds * 240 {
        car.pos.x = origin.x;
        car.pos.z = origin.z;
        car.yaw = yaw;
        car.yaw_rate = 0.;
        let v = car.rot() * Vec3::NEG_Z * speed;
        car.vel.x = v.x;
        car.vel.z = v.z;
        for wheel in &mut car.wheels {
            wheel.omega = speed / def.radius;
        }
        car.step(def, Default::default(), &w, STEP);
    }
    car.winter.snow
}

pub(super) fn check(gfx: &mut Renderer, def: &Definition, output: &Path) -> Result<()> {
    fs::create_dir_all(output)?;
    let mut table = String::from(
        "preset,temp_c,wind_mps,snow_mm_h,speed_kph,seconds,roof_mm,hood_mm,deck_mm,glass_unswept_mm,side_l_mm,side_r_mm,nose_mm,tail_mm,spray_fl_mm,spray_fr_mm,spray_rl_mm,spray_rr_mm\n",
    );
    for (preset, name) in PRESETS.iter().enumerate() {
        let w = Weather::new(preset, 14., 1.);
        for speed in [0., 60., 110., 217.] {
            let s = roll(def, w, speed, road::INNER, 45);
            write!(
                table,
                "{name},{},{},{:.2},{speed},45",
                w.temp,
                w.wind,
                w.snow_mm_per_hour()
            )?;
            for d in [s.roof, s.hood, s.deck, s.windshield]
                .into_iter()
                .chain(s.sides)
                .chain(s.ends)
                .chain(s.spray)
            {
                ensure!(d.is_finite() && d >= 0.);
                write!(table, ",{d:.3}")?;
            }
            table.push('\n');
        }
    }
    fs::write(output.join("depth.csv"), table)?;
    let storm = Weather::new(4, 14., 1.);
    let heavy = Weather::new(3, 14., 1.);
    // Left tyres follow the outer polished rut. Right tyres run on
    // unpacked snow just beyond the asphalt edge.
    let shoulder = roll(def, heavy, 60., road::OUTER + def.track, 45);
    eprintln!("shoulder FL FR RL RR mm {:.3?}", shoulder.spray);
    ensure!(
        shoulder.spray[1] > shoulder.spray[0] * 1.3 && shoulder.spray[3] > shoulder.spray[2] * 1.3,
        "uneven pickup {shoulder:?}"
    );
    let moving = roll(def, storm, 60., road::INNER, 45);
    let still = roll(def, storm, 0., road::INNER, 45);
    let no_spray = BodySnow {
        spray: [0.; 4],
        ..moving
    };
    let mut flipped = storm;
    flipped.wind = -storm.wind;
    let reversed = roll(def, flipped, 0., road::INNER, 45);
    let mut washed = Car::spawn(30.);
    washed.winter.snow = moving;
    for _ in 0..20 * 240 {
        washed.step(def, Default::default(), &Weather::new(7, 14., 1.), STEP);
    }
    // Hold rendering weather constant. Only the accumulated layers change.
    for (label, snow, side) in [
        ("clean", BodySnow::default(), -1.),
        ("parked", still, -1.),
        ("sheltered", reversed, -1.),
        ("moving", moving, -1.),
        ("no-spray", no_spray, -1.),
        ("drive", moving, -1.),
        ("moving-right", moving, 1.),
        ("shoulder", shoulder, 1.),
        ("heavy", roll(def, heavy, 60., road::INNER, 45), -1.),
        (
            "light",
            roll(def, Weather::new(2, 14., 1.), 60., road::INNER, 45),
            -1.,
        ),
        ("washed", washed.winter.snow, -1.),
    ] {
        let mut car = Car::spawn(30.);
        car.winter.snow = snow;
        let drive = label == "drive";
        let mut wipers = engine_core::Wipers::default();
        if drive {
            car.vel = car.rot() * Vec3::NEG_Z * (60. / 3.6);
            for _ in 0..45 * 240 {
                wipers.advance(STEP, storm, car.speed());
            }
        }
        let camera = if drive {
            View {
                eye: car.pos + car.body() * Vec3::new(-5.45, 1.56, -4.75),
                aim: car.pos + car.body() * Vec3::new(0., 0.69, -0.31),
                fov: 26.,
            }
        } else {
            View {
                eye: car.pos + car.body() * Vec3::new(side * 6.35, 1.29, -1.72),
                aim: car.pos + car.body() * Vec3::new(0., 0.68, -0.1),
                fov: 27.,
            }
        };
        let frame = Frame {
            camera,
            car: &car,
            drivers: &[],
            vehicle: def,
            time: 2.5,
            weather: if drive {
                storm
            } else {
                Weather::new(1, 14., 1.)
            },
            color: [0.54, 0.008, 0.016],
            customization: car.setup,
            optics: Default::default(),
            lights: drive,
            shadows: 2,
            reflections: true,
            textures: true,
            aa: 2,
            bloom: true,
            effects: 2,
            wipers,
        };
        gfx.draw(&frame, None)?;
        gfx.draw(&frame, Some(&output.join(format!("{label}.png"))))?;
    }
    // Red paint gives an independent optical check. Compare the same
    // door and rocker in each capture without moving the camera.
    let sample = |name: &str, y: u32| -> Result<f32> {
        let photo = image::open(output.join(format!("{name}.png")))?.to_rgb8();
        let mut total = 0u32;
        for x in 493..748 {
            for row in y..y + 42 {
                total += u32::from(photo.get_pixel(x, row)[2]);
            }
        }
        Ok(total as f32 / (255. * 42.))
    };
    let side = sample("parked", 358)? - sample("sheltered", 358)?;
    let fan = sample("moving", 439)? - sample("no-spray", 439)?;
    let wash = sample("moving", 439)? - sample("washed", 439)?;
    eprintln!("Side wind {side:.2}, wheel spray {fan:.2}, wash {wash:.2}");
    ensure!(
        side > 5. && fan > 5. && wash > 5.,
        "missing visible snow contrast on the doors"
    );
    Ok(())
}
