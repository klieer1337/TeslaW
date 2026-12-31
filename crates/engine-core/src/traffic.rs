//! Lane-relative driver control and planar rigid body contacts with the player.
use crate::{
    BodyDamage, Car, Definition, STEP, Weather,
    contact::{HALF_LENGTH, HALF_WIDTH},
    road::{self, Surface},
};
use bevy_ecs::prelude::*;
use glam::Vec3;
use std::f32::consts::PI;

const LOOP: f32 = 430.;
const LENGTH: f32 = 2. * HALF_LENGTH;
const WIDTH: f32 = 2. * HALF_WIDTH;

#[derive(Clone, Copy, Component, Debug)]
pub struct Driver {
    pub s: f32,
    pub dir: f32,
    pub speed: f32,
    pub cruise: f32,
    pub brake: bool,
    pub dents: BodyDamage,
    knock: f32,
    knock_speed: f32,
    spin: f32,
    spin_rate: f32,
    home: f32,
    shift: f32,
    lateral: f32,
    passing: bool,
    hold: f32,
}

fn forward(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0., -yaw.cos())
}

impl Driver {
    pub fn new(s: f32, dir: f32, speed: f32) -> Self {
        Self {
            s,
            dir,
            speed,
            cruise: speed,
            brake: false,
            dents: BodyDamage::default(),
            knock: 0.,
            knock_speed: 0.,
            spin: 0.,
            spin_rate: 0.,
            home: road::INNER,
            shift: 0.,
            lateral: 0.,
            passing: false,
            hold: 0.,
        }
    }
    pub(crate) fn outer(mut self) -> Self {
        self.home = road::OUTER;
        self
    }
    pub fn offset(self) -> f32 {
        (self.home - self.shift) * self.dir + self.knock
    }
    pub fn pos(self) -> Vec3 {
        road::point(self.s, self.offset())
    }
    pub fn yaw(self) -> f32 {
        road::heading(self.s) + if self.dir < 0. { PI } else { 0. }
            - self.lateral.atan2(self.speed.max(5.))
            + self.spin
    }
    pub fn velocity(self) -> Vec3 {
        forward(road::heading(self.s)) * (self.dir * self.speed)
            + Vec3::X * (self.knock_speed - self.lateral * self.dir)
    }

    /// Signed lane change relative to the driver, independent of travel direction.
    pub fn indicators(self) -> [bool; 2] {
        [self.lateral > 0.15, self.lateral < -0.15]
    }
    /// True while the AI is occupying the passing lane.
    pub fn passing(self) -> bool {
        self.passing
    }

    fn advance(&mut self, snapshot: &[Driver], me: usize, car: &Car, w: &Weather) {
        // The lane follower regains control gradually after an off-centre hit.
        self.knock_speed -= (self.knock * 9. + self.knock_speed * 5.) * STEP;
        self.knock += self.knock_speed * STEP;
        self.spin_rate -= (self.spin * 10. + self.spin_rate * 4.2) * STEP;
        self.spin += self.spin_rate * STEP;
        let s = -car.pos.z;
        let tread_grip = |station| {
            let sample = |x| Surface::at(road::point(station, self.offset() + x), w).grip();
            sample(-0.787).min(sample(0.787))
        };
        let grip = tread_grip(self.s);
        // Look ahead for the ice band as well, so braking starts on the grippier surface.
        let preview = self.s + self.dir * self.speed * 2.;
        let ahead = tread_grip(preview);
        let decel = (grip * 8.).min(7.);
        let following = 1.1 + (1. - grip.min(ahead)) * 1.6;
        let curvature = (road::heading(preview + 5.) - road::heading(preview - 5.)).abs() * 0.1;
        let bend_speed = (grip.min(ahead) * 9.81 * 0.45 / curvature.max(0.0001)).sqrt();
        let visibility = (0.018 / w.fog.max(0.001)).sqrt().min(1.);
        let mut target = (self.cruise * visibility).min(bend_speed);
        let mut pass_target = None;
        let mut lane_free = true;
        let mut can_return = true;
        let mut complete = true;
        // Change only between lanes travelling in our direction.
        let shift = if self.home == road::OUTER {
            road::LANE_WIDTH
        } else {
            -road::LANE_WIDTH
        };
        let mut consider = |distance: f32, offset: f32, speed: f32| {
            let across = self.home - offset * self.dir;
            if distance > 0. && (self.shift - across).abs() < 2.12 {
                let space = (distance - LENGTH - 2.8).max(0.);
                // Stop within available distance even for a stationary obstacle.
                let safe = (speed.max(0.).powi(2) + 2. * decel * space).sqrt();
                let follow =
                    (space / following).max((speed + (space - speed * following) * 0.45).max(0.));
                target = target.min(safe).min(follow);
            }
            if across.abs() < 2.15 {
                if (-10.0..14.0).contains(&distance) {
                    can_return = false;
                }
                if (-10.0..36.0).contains(&distance) {
                    complete = false;
                }
                if (7.0..30.0).contains(&distance) && speed >= -0.1 && speed < self.cruise - 5. {
                    pass_target = Some((distance, speed));
                }
            }
            if (across - shift).abs() < 2.15
                && distance > -15. - (speed - self.speed).max(0.) * 3.
                && distance < 18. + (self.speed - speed).max(0.) * 6.
            {
                lane_free = false;
            }
        };
        let player_speed = car.vel.dot(forward(road::heading(s))) * self.dir;
        consider((s - self.s) * self.dir, road::offset(car.pos), player_speed);
        for (i, d) in snapshot.iter().enumerate() {
            if i == me {
                continue;
            }
            let delta = (d.s - self.s) * self.dir;
            consider(delta, d.offset(), d.speed * d.dir * self.dir);
            if delta < -15. {
                consider(delta + LOOP, d.offset(), d.speed * d.dir * self.dir);
            }
        }

        // Overtake only on a visible, nearly straight stretch with room to merge.
        if self.passing {
            if can_return && (complete || !lane_free) {
                self.passing = false;
            }
        } else if let Some((gap, speed)) = pass_target {
            let time = (gap + 11.) / (self.speed - speed).max(0.1) + 1.55;
            let turn = (road::heading(self.s + self.dir * 65.) - road::heading(self.s)).abs();
            self.passing = self.hold <= 0.
                && lane_free
                && time < 5.9
                && turn < 0.105
                && grip.min(ahead) > 0.5
                && w.fog < 0.012
                && self.shift.abs() < 0.05;
        }
        let goal = if self.passing { shift } else { 0. };
        let rate = ((goal - self.shift) * 2.8).clamp(-2.2, 2.2);
        self.lateral += (rate - self.lateral).clamp(-STEP * 4.5, STEP * 4.5);
        self.shift = (self.shift + self.lateral * STEP).clamp(shift.min(0.), shift.max(0.));
        self.hold = (self.hold - STEP).max(0.);
        if self.hold > 0. {
            target = 0.;
        }
        // Coast down after an overspeed. Reserve the grip-limited emergency
        // deceleration for obstacles and corners that actually require it.
        let slowing = if target >= self.cruise - 0.05 {
            0.65
        } else {
            decel
        };
        self.brake = (target < self.speed - 0.1 && slowing > 0.9) || self.hold > 0.;
        self.speed += (target - self.speed).clamp(-STEP * slowing, STEP * 1.6);
        self.s += self.dir * self.speed * STEP * road::heading(self.s).cos();
        if self.s < s - 190. || self.s > s + 240. {
            self.s = s + (self.s - s + 190.).rem_euclid(LOOP) - 190.;
            self.shift = 0.;
            self.lateral = 0.;
            self.passing = false;
            self.dents = BodyDamage::default();
            self.knock = 0.;
            self.knock_speed = 0.;
            self.spin = 0.;
            self.spin_rate = 0.;
            self.hold = 0.;
        }
    }
}

// Minimum translation separating the two oriented footprints in the road plane.
fn overlap(a: Vec3, b: Vec3, delta: Vec3) -> Option<(Vec3, f32)> {
    let right_a = a.cross(Vec3::Y);
    let right_b = b.cross(Vec3::Y);
    let mut result = (Vec3::ZERO, f32::INFINITY);
    for axis in [a, right_a, b, right_b] {
        let span = LENGTH * 0.5 * (axis.dot(a).abs() + axis.dot(b).abs())
            + WIDTH * 0.5 * (axis.dot(right_a).abs() + axis.dot(right_b).abs());
        let dot = axis.dot(delta);
        let depth = span - dot.abs();
        if depth <= 0. {
            return None;
        }
        if depth < result.1 {
            result = (axis * dot.signum(), depth);
        }
    }
    Some(result)
}

// Centre the impulse on the overlapping portions of the two faces. At an
// oblique impact the incident corner is the only point touching the other car.
fn contact_arm(a: Vec3, b: Vec3, delta: Vec3, normal: Vec3, depth: f32) -> Vec3 {
    let tangent = normal.cross(Vec3::Y);
    let support = |fwd: Vec3, n: Vec3| {
        let edge = |axis: Vec3, half: f32| {
            let alignment = axis.dot(n);
            if alignment.abs() < 0.035 {
                (Vec3::ZERO, half * axis.dot(tangent).abs())
            } else {
                (axis * half * alignment.signum(), 0.)
            }
        };
        let (x, dx) = edge(fwd.cross(Vec3::Y), HALF_WIDTH);
        let (z, dz) = edge(fwd, HALF_LENGTH);
        (x + z, dx + dz)
    };
    let (p, l) = support(a, -normal);
    let (q, r) = support(b, normal);
    let s = p.dot(tangent);
    let t = (q - delta).dot(tangent);
    let lo = (s - l).max(t - r);
    let hi = (s + l).min(t + r);
    let along = (0.5 * (lo + hi)).clamp(s - l, s + l);
    p + tangent * (along - s) + normal * (depth * 0.5)
}

fn collide(car: &mut Car, d: &mut Driver, def: &Definition) {
    if (car.pos.z + d.s).abs() > 5.1 {
        return;
    }
    let delta = car.pos - d.pos();
    let b = forward(d.yaw());
    let a = forward(car.yaw);
    let Some((normal, depth)) = overlap(a, b, delta) else {
        return;
    };
    let axis = forward(road::heading(d.s)) * d.dir;
    let alignment = normal.dot(axis);
    let arm = contact_arm(a, b, delta, normal, depth);
    let other_arm = arm + delta;
    let lever = -arm.cross(normal).y;
    let other = -other_arm.cross(normal).y;
    let across = normal.x - alignment * axis.x;
    let inv_mass = (1. + alignment * alignment + normal.x * across) / def.mass
        + (lever * lever + other * other) / def.inertia;
    let closing =
        -(car.vel - d.velocity()).dot(normal) - car.yaw_rate * lever + d.spin_rate * other;
    car.pos += normal * (depth + 0.0001);
    if closing <= 0. {
        return;
    }
    let impulse = 1.06 * closing / inv_mass;
    let dv = impulse / def.mass;
    car.vel += normal * dv;
    car.yaw_rate += (lever * impulse / def.inertia).clamp(-2.6, 2.6);
    d.spin_rate = (d.spin_rate - other * impulse / def.inertia).clamp(-2.8, 2.8);
    d.knock_speed = (d.knock_speed - dv * across).clamp(-8., 8.);
    d.speed = (d.speed - dv * alignment).max(0.);
    if closing > 1.5 {
        car.strike(arm, normal, dv, false);
        let local = |v: Vec3| Vec3::new(v.dot(b.cross(Vec3::Y)), 0., -v.dot(b));
        d.dents
            .dent(local(other_arm), local(normal), (dv / 13.).min(1.));
        // A rear impact accelerates the lead car. It should coast back to cruise
        // instead of stopping in front of the player at every contact.
        if alignment > -0.5 {
            d.hold = (closing * 0.18).min(3.);
            d.brake = true;
        }
    }
}

pub(crate) fn traffic(
    mut drivers: Query<&mut Driver>,
    mut car: Single<&mut Car>,
    def: Res<Definition>,
    weather: Res<Weather>,
) {
    let mut snapshot = [Driver::new(0., 1., 0.); 5];
    for (dst, d) in snapshot.iter_mut().zip(drivers.iter()) {
        *dst = *d;
    }
    for (i, mut d) in drivers.iter_mut().enumerate() {
        d.advance(&snapshot, i, &car, &weather);
        collide(&mut car, &mut d, &def);
    }
    // A hit can push the car through the guardrail after the dynamics pass.
    car.rail_contact(&def, 0.);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn definition() -> Definition {
        Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap()
    }

    #[test]
    fn head_on_impulse_and_no_damage_when_separating() {
        let def = definition();
        let mut d = Driver::new(0., -1., 16.);
        let mut car = Car::spawn(0.);
        let fwd = forward(car.yaw);
        car.pos = d.pos() - fwd * 4.55;
        car.vel = fwd * 16.;
        collide(&mut car, &mut d, &def);
        assert!(car.damage > 0.5 && car.speed().abs() < 1.1 && d.speed < 1.1);
        assert!(car.dents.ends[0] > 0.8 && car.dents.ends[1] > 0.8);
        assert!(d.dents.ends[0] > 0.8 && d.dents.ends[1] > 0.8);
        assert!(car.yaw_rate.abs() < 0.001 && d.spin_rate.abs() < 0.001);
        let previous = car.damage;
        car.pos = d.pos() - fwd * 4.57;
        collide(&mut car, &mut d, &def);
        assert_eq!(car.damage, previous);
        assert_eq!(car.hit.serial, 1);
    }

    #[test]
    fn offset_rear_end_hit_crushes_opposite_corners_and_spins_both_cars() {
        let def = definition();
        for side in [-1., 1.] {
            let mut d = Driver::new(0., 1., 12.);
            let mut car = Car::spawn(0.);
            let fwd = forward(car.yaw);
            car.pos = d.pos() - fwd * 4.55 + fwd.cross(Vec3::Y) * side * 1.14;
            car.vel = fwd * 24.;
            collide(&mut car, &mut d, &def);
            assert!(d.speed > 12. && car.speed() < 24.);
            // Positive yaw steers right. Braking the left corner turns both cars left.
            assert!(car.yaw_rate * side < 0. && d.spin_rate * side < 0.);
            assert!(car.hit.local.x * side < -0.5);
            assert_eq!(car.dents.ends[2..], [0., 0.]);
            assert_eq!(d.dents.ends[..2], [0., 0.]);
            assert!((car.dents.ends[0] - car.dents.ends[1]) * side > 0.2);
            assert!((d.dents.ends[3] - d.dents.ends[2]) * side > 0.2);
            let mut player = Car::spawn(1200.);
            player.pos.x += 3.;
            d.advance(&[d], 0, &player, &Weather::new(0, 12., 1.));
            assert_eq!(d.dents.ends, [0.; 4]);
            assert_eq!(d.spin_rate, 0.);
        }
    }

    #[test]
    fn sideswipe_retains_tangential_velocity() {
        let mut d = Driver::new(0., -1., 16.);
        let mut car = Car::spawn(0.);
        let fwd = forward(car.yaw);
        let right = fwd.cross(Vec3::Y);
        car.pos = d.pos() + right * 1.86;
        car.vel = fwd * 18. - right * 3.;
        collide(&mut car, &mut d, &definition());
        assert!((car.speed() - 18.).abs() < 0.01);
        assert!((car.vel - d.velocity()).dot(right) >= 0. && d.knock_speed < 0.);
        assert!(car.dents.sides[0] > 0. && car.dents.sides[2] == 0.);
        assert_eq!(car.dents.ends, [0.; 4]);
        assert!(car.damage > 0. && car.damage < 0.2);
    }

    #[test]
    fn sustained_throttle_does_not_pin_lead_vehicle() {
        let weather = Weather::new(2, 15., 1.);
        let mut sim = crate::Simulation::new(definition(), weather);
        let mut damage = 0.;
        let mut strikes = 0;
        for _ in 0..2100 {
            let c = sim.car();
            let input = crate::Controls {
                pedal: ((21. - c.speed()) * 0.38).clamp(0., 1.),
                steer: c.lane_input(),
                abs: true,
                tc: true,
                esp: true,
                ..Default::default()
            };
            sim.tick(1. / 60., input, weather);
            let car = sim.car();
            if car.damage > damage {
                strikes += 1;
                damage = car.damage;
            }
        }
        let leader = sim.drivers()[3];
        let car = sim.car();
        eprintln!(
            "after 35 s: leader {:.2} m/s, player {:.2} m/s, distance {:.2} m, damage {:.3}",
            leader.speed,
            car.speed(),
            car.distance,
            car.damage
        );
        assert_eq!(strikes, 1);
        assert!(leader.speed > 11. && car.speed() > 10. && car.distance > 500. && car.damage < 0.5);
    }

    #[test]
    fn passes_parked_car_and_returns_when_road_is_clear() {
        let mut d = Driver::new(0., 1., 14.);
        let car = Car::spawn(29.);
        let mut pass = false;
        for _ in 0..1800 {
            d.advance(&[], 0, &car, &Weather::new(0, 12., 1.));
            if (d.s - 29.).abs() < 4.6 {
                assert!(d.offset() > road::LANE_WIDTH);
                pass = true;
            }
        }
        assert!(pass && (d.offset() - road::INNER).abs() < 0.05 && !d.passing);
    }

    #[test]
    fn waits_behind_parked_car_when_adjacent_lane_is_blocked() {
        let mut d = Driver::new(0., 1., 14.);
        let car = Car::spawn(29.);
        for _ in 0..2400 {
            d.advance(
                &[d, Driver::new(14., 1., 0.).outer()],
                0,
                &car,
                &Weather::new(0, 12., 1.),
            );
            assert!(!d.passing && d.s < 24.);
        }
        assert!(d.speed < 0.1);
    }
}
