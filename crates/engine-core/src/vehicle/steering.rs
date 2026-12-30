//! Steering assistance operates through rack angle and ESP yaw damping.
//! Never apply a lateral force outside the four tyre contacts.
mod arcade;
mod race;
use super::{Car, Controls, Steering, Weather, road, steering_lock};
pub(super) use arcade::Arcade;
use glam::Vec3;
#[derive(Clone, Copy)]
pub(super) struct Command {
    pub angle: f32,
    pub drive: f32,
    pub yaw: f32,
    pub lateral: f32,
    pub blend: f32,
}
impl Car {
    pub(super) fn update_steering(
        &mut self,
        input: Controls,
        dt: f32,
        w: &Weather,
    ) -> Option<Command> {
        let mode = if input.handbrake {
            Steering::Direct
        } else {
            input.steering
        };
        let key = input.steer;
        let speed = self.speed();
        if mode != Steering::Race {
            self.rack_input = 0.;
        }
        let arcade = if mode == Steering::Arcade {
            self.arcade_turn(key, input.center_lane, dt, w)
        } else {
            None
        };
        if arcade.is_none() {
            self.arcade = None;
        }
        let guided = if mode == Steering::Guided {
            self.guidance(key, input.center_lane, dt, w)
        } else {
            None
        };
        if guided.is_none() {
            self.steering_target = None;
            self.steer_intent = 0.;
        }
        let center = input.center_lane
            && !input.handbrake
            && matches!(mode, Steering::Race | Steering::Direct)
            && key == 0.;
        let guidance = if mode == Steering::Race && !center {
            Some(self.racing_turn(key, dt, w, input.analog))
        } else {
            arcade.or(guided)
        };
        let target = if let Some(cmd) = guidance {
            cmd.angle
        } else if center {
            self.rack_input = 0.;
            self.lane_input() * steering_lock(speed)
        } else {
            key * steering_lock(speed)
        };
        let rate = if input.analog {
            74.
        } else if arcade.is_some() {
            arcade::RACK_RATE
        } else if mode == Steering::Race && !center {
            // The input ramp already smooths the keyboard. Keep rack lag short.
            if key * self.steer <= 0. { 80. } else { 68. }
        } else if self.steer * target <= 0. {
            19.
        } else {
            12.
        };
        self.steer += (target - self.steer) * (1. - (-dt * rate).exp());
        guidance
    }

    fn guidance(&mut self, key: f32, center_lane: bool, dt: f32, w: &Weather) -> Option<Command> {
        let v = self.speed();
        let s = -self.pos.z;
        let tangent = road::heading(s);
        let aligned = (tangent - self.yaw).cos();
        if v <= 6. || aligned.abs() < 0.76 || self.impact > 1. || self.wheelbase <= 0. {
            return None;
        }
        let dir = aligned.signum();
        let blend = ((v - 6.) / 6.).min(1.) * ((aligned.abs() - 0.76) / 0.19).min(1.);
        let fast = ((v - 32.) / 32.).clamp(0., 1.);
        let x = road::offset(self.pos);
        let lateral = self.vel.dot(self.rot() * Vec3::X);
        let across = (self.vel.x * tangent.cos() + self.vel.z * tangent.sin()) * dir;
        let grip = self
            .surface
            .unwrap_or_else(|| road::Surface::at(self.pos, w));
        let (grip_limit, stiffness) = self.tread.unwrap_or((grip.grip(), grip.cornering()));
        let stiffness = stiffness * 9.81;
        let limit = grip_limit * 9.81 * (0.94 - 0.02 * fast);
        // A short tap makes a small correction. A held key continues beyond
        // a lane boundary. Releasing it keeps the selected lateral position.
        let rate = if self.steer_intent * key <= 0. {
            23.
        } else {
            14.
        };
        self.steer_intent += (key - self.steer_intent) * (1. - (-dt * rate).exp());
        if blend < 0.98 {
            self.steering_target = None;
        }
        let goal = self.steering_target.get_or_insert(x);
        let pace = road::LANE_WIDTH / (0.90 + 0.12 * fast);
        *goal = (*goal + dir * key * pace * dt).clamp(x - 3.85, x + 3.85);
        // Select the intended lane while the car is still crossing the stripe.
        if center_lane && key == 0. && *goal * dir > 0.35 {
            let lane = road::nearest_lane(*goal);
            *goal += (lane - *goal) * (1. - (-dt * 2.7).exp());
        }
        let error = (*goal - x) * dir * tangent.cos();
        let preview = s + v * dir * 0.16;
        let curve =
            (road::heading(preview + 4.) - road::heading(preview - 4.)) * tangent.cos() * dir / 8.;
        let bend = v * v * curve;
        // Budget braking distance along the lateral axis, including steering
        // latency. Following the bend consumes some of the lateral grip.
        let decel = (limit * 0.86 + bend * error.signum()).max(1.);
        let latency = 0.36 + 0.09 * fast;
        let margin = decel * latency;
        let braking = (margin * margin + 2. * decel * error.abs()).sqrt() - margin;
        let essential = (error * 1.95).clamp(-braking, braking);
        let cruise = (pace * (0.74 - 0.09 * fast)).min(limit.sqrt() * 1.38);
        let demand =
            (essential + self.steer_intent * pace * (0.46 - 0.19 * fast)).clamp(-cruise, cruise);
        let ay = (bend + (demand - across) * (4.0 - 1.10 * fast)).clamp(-limit, limit);
        // Bicycle model. The real tyres need non-zero sideslip to generate
        // cornering force even when tracking a constant-radius bend.
        let yaw = ay / v;
        let beta = 0.5 * self.wheelbase * yaw / v - ay / stiffness;
        let target = (self.wheelbase * yaw / v).atan()
            + (1.55 - 0.56 * fast) * (lateral / v - beta)
            + (0.159 + 0.035 * fast) * (yaw - self.yaw_rate);
        let angle = target.clamp(-0.15, 0.15);
        let manual = key * steering_lock(v);
        // Leave the tyres room to corner under sustained throttle. Use the
        // tighter of the current bend and the upcoming one, especially on snow.
        let ahead = s + v * dir * tangent.cos() * 1.25;
        let next_curve = (road::heading(ahead + 6.) - road::heading(ahead - 6.))
            * road::heading(ahead).cos()
            / 12.;
        let reserve = (grip_limit * 9.81).max(0.5);
        let turn = bend
            .abs()
            .max(v * v * next_curve.abs())
            .max(ay.abs() * 0.81);
        let risk = ((turn / reserve - 0.42) / 0.43).clamp(0., 1.);
        let drive = 1. - fast * risk * risk * (3. - 2. * risk);
        Some(Command {
            angle: manual + blend * (angle - manual),
            yaw,
            lateral: beta * v,
            blend,
            drive,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Controls, Definition, STEP};

    fn model() -> Definition {
        Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap()
    }
    fn moving(def: &Definition, kmh: f32, s: f32, reverse: bool) -> Car {
        let mut c = Car::spawn(s);
        if reverse {
            c.yaw += std::f32::consts::PI;
            c.pos = road::point(s, -road::INNER);
        }
        c.vel = c.rot() * Vec3::NEG_Z * (kmh / 3.6);
        for wheel in &mut c.wheels {
            wheel.omega = kmh / (3.6 * def.radius);
        }
        c
    }
    fn keyboard(trim: usize) -> Controls {
        Controls {
            pedal: 1.,
            tc: true,
            abs: true,
            esp: true,
            steering: Steering::Guided,
            trim,
            ..Default::default()
        }
    }

    #[test]
    fn race_starts_turning_on_first_tick_and_does_not_follow_the_road() {
        let d = model();
        let w = Weather::new(0, 14., 1.);
        for kmh in [30., 100., 200., 260.] {
            for sign in [-1., 1.] {
                let mut c = moving(&d, kmh, 300., false);
                let mut input = keyboard(0);
                input.steering = Steering::Race;
                // Compare with the same unsteered car. The initial wheel
                // loads on a crowned road can differ left to right.
                input.pedal = 0.001;
                let mut free = c.clone();
                free.step(&d, input, &w, STEP);
                input.steer = sign;
                c.step(&d, input, &w, STEP);
                assert!(
                    sign * c.steer > 0. && sign * (c.yaw_rate - free.yaw_rate) > 0.,
                    "{kmh} {sign} steer={} yaw={} free={}",
                    c.steer,
                    c.yaw_rate,
                    free.yaw_rate
                );
                // At a bend a freshly released wheel must have no lane target.
                input.steer = 0.;
                for _ in 1..96 {
                    free.step(&d, input, &w, STEP);
                }
                assert!(free.steering_target.is_none());
                assert!(
                    free.steer.abs() < 0.001 && free.yaw_rate.abs() < 0.002,
                    "{kmh} {sign} steer={} yaw={}",
                    free.steer,
                    free.yaw_rate
                );
            }
        }
    }

    #[test]
    fn race_countersteer_is_faster_than_release_and_preserves_full_lock() {
        let d = model();
        let w = Weather::new(0, 14., 1.);
        let mut input = keyboard(0);
        input.steering = Steering::Race;
        input.pedal = 0.;
        let mut car = Car::spawn(0.);
        for gain in [0.4, 1., 1.8] {
            input.steer = gain;
            for _ in 0..180 {
                car.step(&d, input, &w, STEP);
            }
            assert!(car.steer > 0.69);
            let mut reversing = car.clone();
            for _ in 0..17 {
                input.steer = 0.;
                car.step(&d, input, &w, STEP);
                input.steer = -gain;
                reversing.step(&d, input, &w, STEP);
            }
            assert!(reversing.steer < 0. && car.steer > 0.);
            input.steer = 0.;
            for _ in 0..45 {
                car.step(&d, input, &w, STEP);
            }
            assert!(car.steer.abs() < 0.001);
        }
    }

    #[test]
    fn race_taps_and_reversals_at_speed() {
        let d = model();
        for preset in [0, 2, 4] {
            let w = Weather::new(preset, 14., 1.);
            for kmh in [100., 160., 200., 260.] {
                for trim in 0..2 {
                    let mut last = 0.;
                    for held in [24, 60, 120] {
                        let mut car = moving(&d, kmh, 2., false);
                        let mut input = keyboard(trim);
                        input.steering = Steering::Race;
                        let start = car.yaw;
                        for tick in 0..(held + 240) {
                            input.pedal = ((kmh / 3.6 - car.speed()) * 0.52).clamp(0.001, 1.);
                            input.steer = if tick < held { 1. } else { 0. };
                            car.step(&d, input, &w, STEP);
                        }
                        let delta = (car.yaw - start).to_degrees();
                        assert!(
                            delta > last && car.yaw_rate.abs() < 0.025 && car.damage == 0.,
                            "weather {preset} {kmh} trim {trim} held {held} heading {delta} prev {last} yaw {}",
                            car.yaw_rate
                        );
                        last = delta;
                    }
                    let mut car = moving(&d, kmh, 2., false);
                    let mut input = keyboard(trim);
                    input.steering = Steering::Race;
                    for tick in 0..360 {
                        input.steer = if tick % 48 < 24 { 1. } else { -1. };
                        car.step(&d, input, &w, STEP);
                        assert!(car.yaw_rate.abs() < 0.3 && car.damage == 0.);
                    }
                }
            }
        }
    }

    #[test]
    fn highway_changes_on_two_drivetrains() {
        let d = model();
        for trim in 0..2 {
            for (preset, kmh) in [
                (0, 200.),
                (0, 260.),
                (1, 230.),
                (2, 200.),
                (2, 230.),
                (4, 180.),
            ] {
                for reverse in [false, true] {
                    let dir = if reverse { -1. } else { 1. };
                    let mut c = moving(&d, kmh, if reverse { 1230. } else { 30. }, reverse);
                    let w = Weather::new(preset, 14., 1.);
                    let mut input = keyboard(trim);
                    let mut tick = 0;
                    while c.distance < 1200. && tick < 8400 {
                        input.pedal = ((kmh / 3.6 - c.speed()) * 0.52).clamp(0.001, 1.);
                        input.steer = match tick % 1440 {
                            0..=239 => 1.,
                            720..=959 => -1.,
                            _ => 0.,
                        };
                        c.step(&d, input, &w, STEP);
                        let offset = dir * road::offset(c.pos);
                        assert!(
                            (0.3..road::ASPHALT_EDGE).contains(&offset),
                            "trim={trim} weather={preset} {kmh} dir={dir} tick={tick} x={offset}"
                        );
                        if tick % 720 == 719 {
                            let expected = if tick % 1440 == 719 {
                                road::OUTER
                            } else {
                                road::INNER
                            };
                            assert!(
                                (offset - expected).abs() < 1.25,
                                "trim={trim} weather={preset} {kmh} dir={dir} tick={tick} x={offset} expected {expected}"
                            );
                        }
                        tick += 1;
                    }
                    assert!(c.damage == 0. && c.distance >= 1200.);
                }
            }
        }
    }

    #[test]
    fn centering_does_not_cancel_an_unfinished_lane_change() {
        let d = model();
        for trim in 0..2 {
            let mut c = moving(&d, 210., 30., false);
            let w = Weather::new(1, 12., 1.);
            let mut input = keyboard(trim);
            input.center_lane = true;
            for tick in 0..840 {
                input.steer = if tick < 160 { 1. } else { 0. };
                if tick == 160 {
                    assert!(road::offset(c.pos) < road::LANE_WIDTH);
                }
                c.step(&d, input, &w, STEP);
            }
            assert!((road::offset(c.pos) - road::OUTER).abs() < 0.45);
            assert_eq!(c.damage, 0.);
        }
    }

    #[test]
    fn sustained_throttle_and_rapid_reversals() {
        let d = model();
        for preset in [0, 1, 2, 4, 7] {
            let w = Weather::new(preset, 14., 1.);
            for trim in 0..2 {
                let mut c = Car::spawn(0.);
                let mut input = keyboard(trim);
                let mut peak = 0f32;
                for i in 0..15600 {
                    input.steer = if i < 3200 {
                        0.
                    } else {
                        match (i - 3200) % 648 {
                            0..=56 => 1.,
                            57..=165 => -1.,
                            166..=217 => 1.,
                            _ => 0.,
                        }
                    };
                    c.step(&d, input, &w, STEP);
                    peak = peak.max(c.speed() * 3.6);
                    assert!(c.pos.is_finite() && c.yaw_rate.abs() < 1.);
                    assert!(road::offset(c.pos).abs() < road::ASPHALT_EDGE);
                }
                assert!(
                    peak > 190. && c.damage == 0.,
                    "trim={trim} weather={preset} peak={peak}"
                );
            }
        }
    }

    #[test]
    fn arcade_taps_are_small_and_release_settles_without_countersteer() {
        let d = model();
        for preset in [0, 4, 7] {
            let w = Weather::new(preset, 14., 1.);
            for dir in [-1., 1.] {
                let mut c = moving(&d, 200., 30., false);
                let mut input = keyboard(0);
                input.steering = Steering::Arcade;
                input.pedal = 0.15;
                for _ in 0..144 {
                    c.step(&d, input, &w, STEP);
                }
                let x = road::offset(c.pos);
                for i in 0..288 {
                    input.steer = if i < 24 { dir } else { 0. };
                    c.step(&d, input, &w, STEP);
                    let delta = (road::offset(c.pos) - x) * dir;
                    if i == 95 {
                        assert!(delta > 0.11, "{delta}");
                    }
                    assert!(delta < 0.44);
                }
                assert!((0.16..0.34).contains(&((road::offset(c.pos) - x) * dir)));
                assert_eq!(c.damage, 0.);
            }
        }
    }

    #[test]
    fn arcade_is_manual_at_parking_speed_and_resets_after_handbrake() {
        let d = model();
        let w = Weather::new(0, 14., 1.);
        let mut c = Car::spawn(0.);
        let mut input = keyboard(0);
        input.steering = Steering::Arcade;
        input.steer = 1.;
        input.pedal = 0.;
        for _ in 0..120 {
            c.step(&d, input, &w, STEP);
        }
        assert!(c.steer > 0.68 && c.arcade.is_none());
        c = moving(&d, 200., 30., false);
        for _ in 0..20 {
            c.step(&d, input, &w, STEP);
        }
        assert!(c.wheels[2].steer.abs() > 0.01);
        input.handbrake = true;
        c.step(&d, input, &w, STEP);
        assert!(c.arcade.is_none() && c.wheels[2].steer == 0. && c.wheels[3].steer == 0.);
        input.handbrake = false;
        input.steer = 0.;
        input.steering = Steering::Race;
        c.step(&d, input, &w, STEP);
        assert!(c.arcade.is_none());
    }

    #[test]
    fn arcade_releases_and_sustained_lane_changes() {
        let d = model();
        for trim in 0..2 {
            for (preset, kmh) in [
                (0, 160.),
                (7, 200.),
                (0, 240.),
                (7, 240.),
                (4, 180.),
                (2, 205.),
            ] {
                for reverse in [false, true] {
                    let mut car = moving(&d, kmh, if reverse { 1230. } else { 30. }, reverse);
                    let dir = if reverse { -1. } else { 1. };
                    let w = Weather::new(preset, 14., 1.);
                    let mut input = keyboard(trim);
                    input.steering = Steering::Arcade;
                    let mut worst = 0f32;
                    let mut excursion = 0f32;
                    for i in 0..4800 {
                        input.pedal = ((kmh / 3.6 - car.speed()) * 0.52).clamp(0.001, 1.);
                        input.steer = if i % 600 < 204 {
                            if (i / 600) % 2 == 0 { 1. } else { -1. }
                        } else {
                            0.
                        };
                        car.step(&d, input, &w, STEP);
                        let x = dir * road::offset(car.pos);
                        excursion = excursion.max((x - road::LANE_WIDTH).abs());
                        if i % 600 == 599 {
                            let expected = if (i / 600) % 2 == 0 {
                                road::OUTER
                            } else {
                                road::INNER
                            };
                            worst = worst.max((x - expected).abs());
                        }
                    }
                    let tolerance = if preset == 0 || preset == 7 {
                        0.5
                    } else {
                        1.25
                    };
                    assert!(
                        worst < tolerance && excursion < 3.6,
                        "{trim} {preset} {kmh} {dir} error={worst:.2} excursion={excursion:.2}"
                    );
                    assert_eq!(car.damage, 0.);
                }
            }
        }
    }

    #[test]
    fn arcade_reversal_with_a_brief_gap_unwinds_without_a_handwheel_kick() {
        let d = model();
        for preset in [7, 6] {
            let w = Weather::new(preset, 23., 1.);
            let mut initial = moving(&d, 200., 30., false);
            let mut input = Controls {
                steering: Steering::Arcade,
                pedal: 0.16,
                ..keyboard(0)
            };
            for _ in 0..144 {
                initial.step(&d, input, &w, STEP);
            }
            for sign in [-1., 1.] {
                for ticks in [36, 204] {
                    for gap in [0, 4, 12] {
                        let mut car = initial.clone();
                        let reverse = ticks + gap;
                        for t in 0..reverse + ticks + 576 {
                            input.steer = if t < ticks {
                                sign
                            } else if (reverse..reverse + ticks).contains(&t) {
                                -sign
                            } else {
                                0.
                            };
                            let before = car.steering_input();
                            car.step(&d, input, &w, STEP);
                            let travel = (car.steering_input() - before).abs() * 12.7;
                            assert!(travel.to_degrees() <= 3.01);
                            if t == ticks - 1 {
                                assert!(car.steering_input() * sign > 0.03);
                            }
                            if t == reverse + 17 {
                                assert!(car.steering_input() * sign < 0.);
                            }
                        }
                        let error = road::offset(car.pos) - road::offset(initial.pos);
                        assert!(
                            error.abs() < 0.09 && car.damage == 0.,
                            "preset={preset} dir={sign} ticks={ticks} gap={gap} offset={error}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn arcade_quick_reversals_with_throttle() {
        let d = model();
        for trim in 0..2 {
            for preset in [0, 2, 4, 7] {
                let w = Weather::new(preset, 14., 1.);
                let mut c = moving(&d, 200., 30., false);
                let mut input = keyboard(trim);
                input.steering = Steering::Arcade;
                let mut peak = 0f32;
                let mut worst = 0f32;
                let mut peak_step = 0;
                for _ in 0..144 {
                    c.step(&d, input, &w, STEP);
                }
                for i in 0..5400 {
                    input.steer = match i % 600 {
                        0..=59 | 180..=239 => 1.,
                        60..=179 => -1.,
                        _ => 0.,
                    };
                    c.step(&d, input, &w, STEP);
                    if c.yaw_rate.abs() > peak {
                        peak_step = i;
                    }
                    peak = peak.max(c.yaw_rate.abs());
                    worst = worst.max((road::offset(c.pos) - road::INNER).abs());
                }
                assert!(
                    worst < road::INNER && peak < 0.44 && c.damage == 0. && c.speed() * 3.6 > 185.,
                    "trim={trim} preset={preset} delta={worst:.2} yaw={peak:.2} tick={peak_step} damage={} v={}",
                    c.damage,
                    c.speed() * 3.6
                );
            }
        }
    }

    #[test]
    fn steering_lock_decreases_with_speed_and_keeps_parking_range() {
        assert_eq!(steering_lock(0.), 0.70);
        for v in 10..85 {
            assert!(steering_lock(v as f32) > steering_lock(v as f32 + 1.));
        }
    }
}
