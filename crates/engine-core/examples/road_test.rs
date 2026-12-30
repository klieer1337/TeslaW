//! Repeatable headless measurements of the game model. No real-world vehicle claims.
use engine_core::{Car, Controls, Definition, STEP, Simulation, Weather, road};

fn main() -> anyhow::Result<()> {
    let def = Definition::read("assets/vehicles/model3.json".as_ref())?;
    let controls = Controls {
        pedal: 1.,
        tc: true,
        abs: true,
        esp: true,
        ..Default::default()
    };
    for (name, preset, station) in [
        ("dry", 0, 100.),
        ("wet", 7, 100.),
        ("snow", 4, 100.),
        ("ice", 0, 701.),
    ] {
        let w = Weather::new(preset, 12., 1.);
        for abs in [true, false] {
            let mut c = Car::spawn(station);
            c.vel = c.rot() * glam::Vec3::NEG_Z * 7.;
            for wheel in &mut c.wheels {
                wheel.omega = 7. / def.radius;
            }
            let braking = Controls {
                pedal: -1.,
                abs,
                ..controls
            };
            for _ in 0..2400 {
                c.step(&def, braking, &w, STEP);
                if c.speed() < 0.5 {
                    break;
                }
            }
            anyhow::ensure!(
                c.speed() < 0.5 && c.damage == 0. && c.distance.is_finite(),
                "unstable braking"
            );
            println!(
                "{name:>4} | ABS {abs:5} | 7.0 to 0.5 m/s in {:5.2} m | recovered {:.2} Wh",
                c.distance, c.recovered_wh
            );
        }
    }
    let weather = Weather::new(2, 16., 1.);
    for (trim, profile) in def.trims.iter().enumerate() {
        let mut sim = Simulation::new(def.clone(), weather);
        let mut damage = 0.;
        for frame in 0..7200 {
            let car = sim.car();
            let input = Controls {
                pedal: ((14.5 - car.speed()) * 0.4).clamp(0., 1.),
                steer: car.lane_input(),
                trim,
                ..controls
            };
            sim.tick(1. / 60., input, weather);
            let car = sim.car();
            let s = -car.pos.z;
            if car.damage > damage {
                let d = sim
                    .drivers()
                    .into_iter()
                    .min_by(|a, b| {
                        car.pos
                            .distance_squared(a.pos())
                            .total_cmp(&car.pos.distance_squared(b.pos()))
                    })
                    .unwrap();
                println!(
                    "impact at {s:.1} m | lateral {:.2} | player {:.1} m/s | driver at {:.1} m offset {:.2}, {:.1} m/s | damage {:.3}",
                    road::offset(car.pos),
                    car.speed(),
                    d.s,
                    d.offset(),
                    d.speed,
                    car.damage
                );
                damage = car.damage;
            }
            if s >= 1200. {
                println!(
                    "{} | 1200 m station | {:.2} s | {:.1} Wh drawn | {:.1} Wh recovered | {:.3} damage",
                    profile.name,
                    (frame + 1) as f32 / 60.,
                    car.consumed_wh,
                    car.recovered_wh,
                    damage
                );
                break;
            }
        }
        anyhow::ensure!(-sim.car().pos.z >= 1200., "route incomplete");
    }
    Ok(())
}
