use anyhow::{Result, ensure};
use engine_core::{Controls, Definition, Simulation, Weather};
use engine_renderer::{Frame, Renderer, View};
use glam::Vec3;
use std::path::Path;

fn changed(a: &Path, b: &Path) -> Result<usize> {
    let a = image::open(a)?.into_rgb8();
    let b = image::open(b)?.into_rgb8();
    ensure!(a.dimensions() == b.dimensions(), "comparison size mismatch");
    Ok(a.rows()
        .zip(b.rows())
        .skip((a.height() / 2) as usize)
        .flat_map(|(a, b)| a.zip(b))
        .filter(|(a, b)| a[1].abs_diff(b[1]) > 5)
        .count())
}

/// Warm up real wheel motion and cross a tile boundary. Hold pose, light,
/// traffic and precipitation fixed for the two independent effect checks.
pub(super) fn check(gfx: &mut Renderer, def: &Definition, dir: &Path) -> Result<()> {
    let weather = Weather::new(3, 14., 1.);
    let mut sim = Simulation::new(def.clone(), weather);
    let tracks = dir.join("drive.png");
    let spray = dir.join("drive_without_tracks.png");
    let stopped = dir.join("drive_without_spray_or_tracks.png");
    let steps = 420;
    for tick in 1..=steps {
        let input = Controls {
            pedal: 0.87,
            steer: sim.car().lane_input(),
            tc: true,
            abs: true,
            esp: true,
            ..Default::default()
        };
        sim.tick(1. / 60., input, weather);
        let car = sim.car();
        let drivers = sim.drivers();
        let frame = Frame {
            wipers: Default::default(),
            camera: View {
                eye: car.pos + car.rot() * Vec3::new(-1.48, 2.52, 7.88),
                aim: car.pos + car.rot() * Vec3::new(0., 0.67, -1.2),
                fov: 49.,
            },
            car,
            drivers: &drivers,
            vehicle: def,
            time: tick as f32 / 60.,
            weather,
            color: [0.54, 0.58, 0.62],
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
        gfx.draw(&frame, None)?;
        if tick == steps {
            ensure!(
                -car.pos.z >= engine_scene::SIZE as f32 && car.speed() > 1.,
                "motion check did not reach next tile"
            );
            gfx.draw(&frame, Some(&tracks))?;
            let mut reset = car.clone();
            reset.distance = 0.;
            gfx.draw(
                &Frame {
                    car: &reset,
                    ..frame
                },
                Some(&spray),
            )?;
            reset.vel = Vec3::ZERO;
            gfx.draw(
                &Frame {
                    car: &reset,
                    ..frame
                },
                Some(&stopped),
            )?;
        }
    }
    let track_pixels = changed(&tracks, &spray)?;
    let spray_pixels = changed(&spray, &stopped)?;
    println!(
        "Drive {:.1} m at {:.1} m/s | tread {track_pixels} px | spray {spray_pixels} px",
        sim.car().distance,
        sim.car().speed()
    );
    ensure!(
        track_pixels > 100 && spray_pixels > 100,
        "missing tracks or snow spray"
    );
    Ok(())
}
