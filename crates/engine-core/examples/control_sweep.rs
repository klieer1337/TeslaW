//! High speed keyboard response without traffic. Distances are in road coordinates.
use engine_core::{Car, Controls, Definition, STEP, Weather, road};
use glam::Vec3;
fn main() -> anyhow::Result<()> {
    let def = Definition::read("assets/vehicles/model3.json".as_ref())?;
    for preset in [0, 1, 2, 4] {
        let w = Weather::new(preset, 14., 1.);
        for kmh in [90., 120., 160., 200., 230., 260.] {
            for changes in [false, true] {
                let v = kmh / 3.6;
                let mut c = Car::spawn(30.);
                c.vel = c.rot() * Vec3::NEG_Z * v;
                for tire in &mut c.wheels {
                    tire.omega = v / def.radius;
                }
                let mut worst = 0f32;
                let mut cross = 0f32;
                let mut yaw = 0f32;
                let mut side = 0f32;
                let mut peak = 0f32;
                let mut marks = [0f32; 4];
                for tick in 0..((1200. / v / STEP) as usize).min(12000) {
                    let steer = if changes {
                        match tick % 1152 {
                            0..=215 => 1.,
                            576..=791 => -1.,
                            _ => 0.,
                        }
                    } else {
                        0.
                    };
                    let pedal = ((v - c.speed()) * 0.52).clamp(0.001, 1.);
                    c.step(
                        &def,
                        Controls {
                            steer,
                            pedal,
                            tc: true,
                            abs: true,
                            esp: true,
                            steering: engine_core::Steering::Guided,
                            ..Default::default()
                        },
                        &w,
                        STEP,
                    );
                    let x = road::offset(c.pos);
                    let t = road::heading(-c.pos.z);
                    let across = c.vel.x * t.cos() + c.vel.z * t.sin();
                    peak = peak.max(x);
                    cross = cross.max(across.abs());
                    yaw = yaw.max((c.yaw - t).abs().to_degrees());
                    side = side.max(c.vel.dot(c.rot() * Vec3::X).abs());
                    let goal = if changes && tick % 1152 < 576 {
                        road::OUTER
                    } else {
                        road::INNER
                    };
                    if !changes || tick % 576 > 475 {
                        worst = worst.max((x - goal).abs());
                    }
                    if tick % 576 == 575 && tick / 576 < 4 {
                        marks[tick / 576] = x;
                    }
                    if c.damage > 0. || x.abs() > 9.4 {
                        break;
                    }
                }
                println!(
                    "{preset} {kmh:3} {changes:5} s={:4.0} error={worst:.2} peak={peak:.2} across={cross:.2} yaw={yaw:4.1} slip={side:4.1} x={marks:4.1?}",
                    -c.pos.z
                );
            }
        }
    }
    Ok(())
}
