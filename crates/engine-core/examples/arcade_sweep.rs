//! Same highway inputs and initial tyre speeds for Guided and Arcade.
//! Distances are relative to the starting lane on the curved highway.
use engine_core::{Car, Controls, Definition, STEP, Steering, Weather, road};
use glam::Vec3;
fn main() -> anyhow::Result<()> {
    let d = Definition::read("assets/vehicles/model3.json".as_ref())?;
    if std::env::args().nth(1).as_deref() == Some("--flick") {
        reversals(&d);
        return Ok(());
    }
    println!(
        "steering,preset,kmh,press_ms,at_400msec,at_release,at_1s,at_2s,peak,final,settle_ms,max_yaw_rate,reverse_ms,reverse_runout,damage"
    );
    for steering in [Steering::Guided, Steering::Arcade] {
        for preset in [0, 7, 4] {
            for kmh in [130., 200., 240., 260.] {
                for held in [24, 96, 180, 204, 216] {
                    let mut car = Car::spawn(30.);
                    let v = kmh / 3.6;
                    car.vel = car.rot() * Vec3::NEG_Z * v;
                    for wh in &mut car.wheels {
                        wh.omega = v / d.radius;
                    }
                    let w = Weather::new(preset, 14., 1.);
                    let mut input = Controls {
                        steering,
                        tc: true,
                        abs: true,
                        esp: true,
                        ..Default::default()
                    };
                    // Settle all four springs before starting the timer.
                    for _ in 0..144 {
                        input.pedal = ((v - car.speed()) * 0.52).clamp(0.001, 1.);
                        car.step(&d, input, &w, STEP);
                    }
                    let origin = road::offset(car.pos);
                    let mut marks = [0f32; 4];
                    let mut peak = 0f32;
                    let mut yaw = 0f32;
                    let mut settle = 0;
                    let mut reverse = None;
                    let mut delay = None;
                    let mut extra = 0f32;
                    for i in 0..720 {
                        input.steer = if i < held { 1. } else { 0. };
                        input.pedal = ((v - car.speed()) * 0.52).clamp(0.001, 1.);
                        if i == held {
                            reverse = Some(car.clone());
                        }
                        if let Some(rev) = &mut reverse {
                            rev.step(
                                &d,
                                Controls {
                                    steer: -1.,
                                    ..input
                                },
                                &w,
                                STEP,
                            );
                            let delta = road::offset(rev.pos) - origin - marks[1];
                            extra = extra.max(delta);
                            if across(rev) <= 0. && delay.is_none() {
                                delay = Some(i + 1 - held);
                            }
                            if delay.is_some() {
                                reverse = None;
                            }
                        }
                        car.step(&d, input, &w, STEP);
                        let x = road::offset(car.pos) - origin;
                        peak = peak.max(x);
                        yaw = yaw.max(car.yaw_rate.abs());
                        if i >= held && across(&car).abs() > 0.25 {
                            settle = i + 1 - held;
                        }
                        for (m, t) in marks.iter_mut().zip([96, held, 240, 480]) {
                            if i + 1 == t {
                                *m = x;
                            }
                        }
                    }
                    let [start, end, one, two] = marks;
                    let last = road::offset(car.pos) - origin;
                    let ms = |tick: i32| (tick as f32 * STEP * 1000.).round() as i32;
                    println!(
                        "{steering:?},{preset},{kmh},{},{start:.3},{end:.3},{one:.3},{two:.3},{peak:.3},{last:.3},{},{yaw:.3},{},{extra:.3},{:.3}",
                        ms(held),
                        ms(settle),
                        ms(delay.unwrap_or(720)),
                        car.damage
                    );
                }
            }
        }
    }
    Ok(())
}
fn across(c: &Car) -> f32 {
    let (sin, cos) = road::heading(-c.pos.z).sin_cos();
    c.vel.x * cos + c.vel.z * sin
}

// Compare the same two presses with zero, one and three neutral 60 Hz frames.
fn reversals(d: &Definition) {
    println!(
        "preset,kmh,sign,first_ticks,second_ticks,neutral_ticks,peak_m,rest_m,min_m,handwheel_step_deg,return_ms,damage"
    );
    for preset in [0, 7, 6] {
        let w = Weather::new(preset, 23., 1.);
        for kmh in [130., 200., 240.] {
            let v = kmh / 3.6;
            let mut initial = Car::spawn(30.);
            initial.vel = initial.rot() * Vec3::NEG_Z * v;
            for wheel in &mut initial.wheels {
                wheel.omega = v / d.radius;
            }
            let mut input = Controls {
                steering: Steering::Arcade,
                tc: true,
                abs: true,
                esp: true,
                pedal: 0.16,
                ..Default::default()
            };
            for _ in 0..144 {
                initial.step(d, input, &w, STEP);
            }
            for sign in [-1., 1.] {
                for (right, left) in [(36, 36), (96, 96), (204, 204), (204, 24), (96, 24)] {
                    for gap in [0, 4, 12] {
                        let mut car = initial.clone();
                        let mut peak = 0f32;
                        let mut min = 0f32;
                        let mut angle = 0f32;
                        let mut delay = None;
                        let mut last = 0.;
                        for tick in 0..right + gap + left + 576 {
                            input.steer = if tick < right {
                                sign
                            } else if (right + gap..right + gap + left).contains(&tick) {
                                -sign
                            } else {
                                0.
                            };
                            let before = car.steering_input();
                            car.step(d, input, &w, STEP);
                            last = sign * (road::offset(car.pos) - road::offset(initial.pos));
                            peak = peak.max(last);
                            min = min.min(last);
                            angle = angle
                                .max(((car.steering_input() - before) * 12.7).to_degrees().abs());
                            if tick >= right + gap && delay.is_none() && across(&car) * sign < 0. {
                                delay = Some(tick - right - gap);
                            }
                        }
                        println!(
                            "{preset},{kmh},{sign},{right},{left},{gap},{peak:.3},{last:.3},{min:.3},{angle:.2},{:.0},{:.3}",
                            delay.unwrap_or(999) as f32 * STEP * 1000.,
                            car.damage
                        );
                    }
                }
            }
        }
    }
}
