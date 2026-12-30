//! Isolate turn-in and release on a straight initial heading. No traffic.
use engine_core::{Car, Controls, Definition, STEP, Steering, Weather};
use glam::Vec3;
fn main() -> anyhow::Result<()> {
    let def = Definition::read("assets/vehicles/model3.json".as_ref())?;
    println!(
        "preset kmh input_ms yaw_peak_deg_s yaw_after_250ms heading_deg offset_m wheel_peak_deg wheel_after_150ms slip_peak_deg"
    );
    for preset in [0, 2, 4] {
        let w = Weather::new(preset, 14., 1.);
        for kmh in [30., 60., 100., 160., 200., 260.] {
            for held in [24, 60, 120] {
                let v = kmh / 3.6;
                let mut c = Car::spawn(2.);
                let origin = c.pos;
                let yaw = c.yaw;
                let right = c.rot() * Vec3::X;
                c.vel = c.rot() * Vec3::NEG_Z * v;
                for tire in &mut c.wheels {
                    tire.omega = v / def.radius;
                }
                let mut input = Controls {
                    steering: Steering::Race,
                    esp: true,
                    abs: true,
                    tc: true,
                    ..Default::default()
                };
                let (mut yaw_max, mut lock, mut slip) = (0f32, 0f32, 0f32);
                let (mut yaw_after, mut lock_after) = (0., 0.);
                for tick in 0..(held + 240) {
                    input.pedal = ((v - c.speed()) * 0.52).clamp(0.001, 1.);
                    input.steer = if tick < held { 1. } else { 0. };
                    c.step(&def, input, &w, STEP);
                    yaw_max = yaw_max.max(c.yaw_rate.to_degrees().abs());
                    lock = lock.max(c.steer.to_degrees().abs());
                    let angle = c.vel.x.atan2(-c.vel.z) - c.yaw;
                    slip = slip.max(angle.to_degrees().abs());
                    if tick == held + 59 {
                        yaw_after = c.yaw_rate.to_degrees();
                    }
                    if tick == held + 35 {
                        lock_after = c.steer.to_degrees();
                    }
                }
                let offset = (c.pos - origin).dot(right);
                let heading = (c.yaw - yaw).to_degrees();
                println!(
                    "{preset} {kmh:3} {:3} {yaw_max:5.2} {yaw_after:6.2} {heading:6.2} {offset:5.2} {lock:5.2} {lock_after:6.2} {slip:4.2}",
                    held * 1000 / 240
                );
            }
        }
    }
    Ok(())
}
