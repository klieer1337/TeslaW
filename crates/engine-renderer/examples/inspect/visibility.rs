//! Compare the exact same camera with and without per-tree culling. Keep
//! the last pair on disk for visual inspection and stop at the first mismatch.
use anyhow::{Result, ensure};
use engine_core::{Car, Definition, Simulation, Weather};
use engine_renderer::{Frame, Renderer, View};
use glam::Vec3;
use std::{fs, io::Write, path::Path};

pub(super) fn check(gfx: &mut Renderer, def: &Definition, dir: &Path) -> Result<()> {
    let path = dir.join("visibility.csv");
    let mut report = fs::File::create(path)?;
    writeln!(
        report,
        "station_m,yaw_deg,hour,submitted_near,submitted_far,submitted_hdr,visible_near,visible_far,visible_hdr"
    )?;
    let reference = dir.join("trees_reference.png");
    let clipped = dir.join("trees_clipped.png");
    let traffic = Simulation::new(def.clone(), Weather::new(0, 12., 1.)).drivers();
    let mut total = 0;
    let mut kept = 0;
    let mut checked = 0;
    // Negative station, crossing zero, adjacent chunks, reverse seek after
    // recycling the entire streaming window and a low sun with long shadows.
    for (j, station) in [-48.01, -47.99, -0.01, 0.01, 47.99, 48.01, 732.5, 179.75]
        .into_iter()
        .enumerate()
    {
        let car = Car::spawn(station);
        let drivers = traffic.map(|mut d| {
            d.s += station;
            d
        });
        for (k, yaw) in [-87_f32, 0., 68.].into_iter().enumerate() {
            let hour = [6.25, 12.5, 17.85][(j + k) % 3];
            let mut weather = Weather::new(if k == 1 { 4 } else { 0 }, hour, 1.);
            // Include movement of the branch tips but keep the sky clear
            // enough to detect even a single missing shadow or silhouette.
            weather.wind = if j % 2 == 0 { 5.6 } else { -5.6 };
            weather.fog = 0.003;
            weather.precip = 0.;
            let eye = car.pos + car.rot() * Vec3::new(0., 2.3, 5.8);
            let (s, c) = yaw.to_radians().sin_cos();
            let frame = Frame {
                wipers: Default::default(),
                camera: View {
                    eye,
                    aim: eye + car.rot() * Vec3::new(s, -0.05, -c),
                    fov: if j == 7 { 21. } else { 63. },
                },
                vehicle: def,
                car: &car,
                drivers: &drivers,
                weather,
                time: 2.1 + j as f32 * 0.47,
                color: [0.54, 0.58, 0.62],
                customization: Default::default(),
                optics: Default::default(),
                lights: true,
                reflections: true,
                textures: true,
                shadows: 2,
                aa: 2,
                bloom: true,
                effects: 2,
            };
            gfx.set_unclipped_spruces(true);
            gfx.draw(&frame, Some(&reference))?;
            ensure!(gfx.draws()[2] > 0, "missing reference frame");
            let [a, b, c] = gfx.spruce_counts();
            gfx.set_unclipped_spruces(false);
            gfx.draw(&frame, Some(&clipped))?;
            ensure!(gfx.draws()[2] > 0, "missing clipped frame");
            let [x, y, z] = gfx.spruce_counts();
            writeln!(report, "{station},{yaw},{hour},{a},{b},{c},{x},{y},{z}")?;
            ensure!(
                a >= x && b >= y && c >= z && c > 0,
                "invalid instance counts"
            );
            ensure!(
                fs::read(&reference)? == fs::read(&clipped)?,
                "visibility changed the frame at station {station}, yaw {yaw}, hour {hour}"
            );
            total += a + b + c;
            kept += x + y + z;
            checked += 1;
        }
    }
    ensure!(kept > 0 && kept < total, "culling inactive");
    println!(
        "Forest | {checked} identical frame pairs | submitted spruce instances {total} -> {kept}"
    );
    Ok(())
}
