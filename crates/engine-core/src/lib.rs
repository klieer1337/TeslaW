mod body_snow;
pub use body_snow::BodySnow;
mod winter;
pub use winter::{Customization, Winter};
mod panel;
pub use panel::LoosePanel;
mod cabin;
pub use cabin::{Cabin, HANGER};
mod contact;
pub use contact::{BodyDamage, Impact};
pub mod road;
mod tires;
mod wheel_damage;
pub use wheel_damage::WheelDamage;
mod traffic;
pub use traffic::Driver;
use traffic::traffic;
mod vehicle;
mod weather;
mod wipers;
use bevy_ecs::prelude::*;
pub use vehicle::*;
pub use weather::*;
pub use wipers::{WiperMode, Wipers};

pub const STEP: f32 = 1. / 240.;
fn dynamics(
    mut car: Single<&mut Car>,
    def: Res<Definition>,
    controls: Res<Controls>,
    weather: Res<Weather>,
) {
    car.step(&def, *controls, &weather, STEP);
}
pub struct Simulation {
    world: World,
    schedule: Schedule,
    player: Entity,
    drivers: [Entity; 5],
    acc: f32,
}
impl Simulation {
    pub fn new(def: Definition, weather: Weather) -> Self {
        let mut world = World::new();
        let mut car = Car::spawn(0.);
        car.settle(&def);
        let player = world.spawn(car).id();
        let drivers = [
            Driver::new(76., -1., 16.),
            Driver::new(210., -1., 20.).outer(),
            Driver::new(-62., -1., 18.),
            Driver::new(114., 1., 14.),
            Driver::new(-109., 1., 21.).outer(),
        ]
        .map(|d| world.spawn(d).id());
        world.insert_resource(def);
        world.insert_resource(weather);
        world.insert_resource(Controls::default());
        let mut schedule = Schedule::default();
        schedule.add_systems((dynamics, traffic).chain());
        Self {
            world,
            schedule,
            player,
            drivers,
            acc: 0.,
        }
    }
    pub fn car(&self) -> &Car {
        self.world.get(self.player).unwrap()
    }
    pub fn equip(&mut self, setup: Customization) {
        if self.car().setup != setup {
            self.world.get_mut::<Car>(self.player).unwrap().equip(setup);
        }
    }
    pub fn drivers(&self) -> [Driver; 5] {
        self.drivers.map(|e| *self.world.get(e).unwrap())
    }
    pub fn reset(&mut self) {
        let s = -self.car().pos.z;
        let dir = self.car().road_direction();
        let lane = road::nearest_lane(road::offset(self.car().pos).abs());
        let lanes = [lane, road::INNER + road::OUTER - lane];
        let traffic = self.drivers().map(|driver| driver.pos());
        // A vehicle can block at most one row. Try the other lane before moving back.
        for row in 0..=traffic.len() {
            let station = s - dir * row as f32 * 12.;
            for x in lanes {
                let pos = road::point(station, x * dir);
                if traffic
                    .iter()
                    .all(|other| other.distance_squared(pos) > 5.5 * 5.5)
                {
                    let mut car = Car::spawn(station);
                    let setup = self.car().setup;
                    car.pos = pos;
                    if dir < 0. {
                        car.yaw += std::f32::consts::PI;
                    }
                    car.equip(setup);
                    car.settle(self.world.resource::<Definition>());
                    *self.world.get_mut::<Car>(self.player).unwrap() = car;
                    return;
                }
            }
        }
    }
    /// Returns true if at least one physics step consumed the sampled input.
    pub fn tick(&mut self, dt: f32, controls: Controls, weather: Weather) -> bool {
        self.acc += dt.clamp(0., 0.1);
        let stepped = self.acc >= STEP;
        *self.world.resource_mut::<Controls>() = controls;
        *self.world.resource_mut::<Weather>() = weather;
        while self.acc >= STEP {
            // The final velocity includes railing and traffic impulses.
            let before = self.car().vel;
            let braking = controls.brakes_against(self.car().speed());
            self.schedule.run(&mut self.world);
            let mut car = self.world.get_mut::<Car>(self.player).unwrap();
            let (body, dv, yaw) = (car.body(), car.vel - before, car.yaw_rate);
            car.cabin.step(controls.pedal, braking, body, dv, yaw, STEP);
            self.acc -= STEP;
        }
        stepped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn def() -> Definition {
        Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap()
    }
    fn drive() -> Controls {
        Controls {
            pedal: 1.,
            tc: true,
            abs: true,
            esp: true,
            ..Default::default()
        }
    }
    #[test]
    fn pedal_and_ornament_follow_the_moving_car() {
        use glam::{Quat, Vec2, Vec3};
        let dry = Weather::new(0, 12., 0.);
        let mut sim = Simulation::new(def(), dry);
        for _ in 0..6 {
            sim.tick(0.1, drive(), dry);
        }
        assert!(sim.car().speed() > 1.);
        assert_eq!(sim.car().cabin.pedals(), Vec2::X);
        assert!((sim.car().cabin.rotation() * Vec3::NEG_Y).z > 0.1);
        sim.tick(
            0.1,
            Controls {
                pedal: -1.,
                ..drive()
            },
            dry,
        );
        assert_eq!(sim.car().cabin.pedals(), Vec2::Y);
        sim.tick(
            0.1,
            Controls {
                handbrake: true,
                ..Default::default()
            },
            dry,
        );
        assert_eq!(sim.car().cabin.pedals(), Vec2::ZERO);
        sim.reset();
        assert_eq!(sim.car().cabin.rotation(), Quat::IDENTITY);
        sim.tick(
            0.1,
            Controls {
                pedal: -1.,
                ..drive()
            },
            dry,
        );
        assert_eq!(sim.car().cabin.pedals(), Vec2::X);
    }
    #[test]
    fn rain_film_only_reduces_fast_wet_grip_in_rain() {
        use road::Surface;
        let d = def();
        for (preset, amount, film) in [(1, 1., 0.), (7, 0., 0.), (7, 1., 1.)] {
            let mut car = Car::spawn(100.);
            let weather = Weather::new(preset, 13., amount);
            // Let the suspension settle before sampling the four contact patches.
            for _ in 0..240 {
                car.step(&d, Controls::default(), &weather, STEP);
            }
            for wheel in car.wheels {
                assert_eq!(wheel.surface, Some(Surface::Wet));
                assert_eq!(wheel.film, film);
                assert_eq!(wheel.grip_factor(Surface::Wet, 20.), 1.);
                assert_eq!(wheel.grip_factor(Surface::Wet, 62.), 1. - 0.075 * film);
            }
        }
    }

    #[test]
    fn race_highway_returns_inside_after_passing() {
        let w = Weather::new(1, 13., 1.);
        let mut sim = Simulation::new(def(), w);
        for tick in 1..1242 {
            let mut input = Controls {
                steering: Steering::Race,
                ..drive()
            };
            input.steer = match tick {
                300..=319 => 1.,
                373..=404
                | 500..=513
                | 584..=600
                | 660..=679
                | 737..=796
                | 843..=859
                | 925..=945
                | 1010..=1031
                | 1090..=1108 => -1.,
                _ => 0.,
            };
            sim.tick(1. / 60., input, w);
        }
        let car = sim.car();
        let delta = road::offset(car.pos) - road::INNER;
        assert!(
            car.damage == 0. && car.speed() * 3.6 > 215. && delta.abs() < 0.8,
            "damage {}, speed {}, lane error {delta}",
            car.damage,
            car.speed() * 3.6
        );
    }

    #[test]
    fn rest_and_load() {
        let mut car = Car::spawn(0.);
        let d = def();
        for _ in 0..1200 {
            car.step(&d, Controls::default(), &Weather::new(0, 12., 1.), STEP);
        }
        assert!(car.speed().abs() < 0.01);
        let load: f32 = car.wheels.iter().map(|w| w.normal).sum();
        assert!((load - d.mass * 9.81).abs() < 10.);
    }
    #[test]
    fn tire_contact_accel_and_brake() {
        let mut dry = Car::spawn(0.);
        let mut snow = dry.clone();
        let d = def();
        let w = Weather::new(0, 10., 1.);
        for _ in 0..720 {
            dry.step(&d, drive(), &w, STEP);
            snow.step(&d, drive(), &Weather::new(4, 10., 1.), STEP);
        }
        assert!(dry.speed() > 10. && dry.speed() > snow.speed());
        assert!(dry.wheels.iter().all(|w| w.omega > 10. && w.normal > 0.));
        for _ in 0..240 {
            dry.step(
                &d,
                Controls {
                    pedal: -1.,
                    ..drive()
                },
                &w,
                STEP,
            );
        }
        assert!(dry.speed() < 9.);
    }
    #[test]
    fn lane_centering_on_winding_road() {
        let d = def();
        let w = Weather::new(2, 15., 1.);
        let mut c = Car::spawn(0.);
        for _ in 0..14400 {
            let controls = Controls {
                steer: c.lane_input(),
                pedal: ((20. - c.speed()) * 0.35).clamp(0., 1.),
                ..drive()
            };
            c.step(&d, controls, &w, STEP);
            assert!(c.pos.is_finite() && c.vel.is_finite());
        }
        assert!(
            c.distance > 950. && c.damage == 0.,
            "distance {} damage {}",
            c.distance,
            c.damage
        );
    }
    #[test]
    fn recovery_keeps_return_direction_and_clears_traffic() {
        let w = Weather::new(0, 15., 1.);
        let mut sim = Simulation::new(def(), w);
        let mut c = Car::spawn(76.);
        c.yaw += std::f32::consts::PI;
        *sim.world.get_mut::<Car>(sim.player).unwrap() = c;
        sim.reset();
        let car = sim.car();
        assert_eq!(car.road_direction(), -1.);
        assert!(
            sim.drivers()
                .iter()
                .all(|d| d.pos().distance(car.pos) > 5.5)
        );
        assert!(road::offset(car.pos) < 0.);
    }
    #[test]
    fn lane_centering_on_return_trip() {
        let w = Weather::new(2, 15., 1.);
        let d = def();
        let mut c = Car::spawn(650.);
        c.pos = road::point(650., -road::OUTER);
        c.yaw += std::f32::consts::PI;
        for _ in 0..14400 {
            let controls = Controls {
                steer: c.lane_input(),
                pedal: ((20. - c.speed()) * 0.35).clamp(0., 1.),
                ..drive()
            };
            c.step(&d, controls, &w, STEP);
            assert!((road::offset(c.pos) + road::OUTER).abs() < 1.3);
        }
        assert!(c.distance > 950. && c.damage == 0.);
    }
    #[test]
    fn ice_limits_motor_and_handbrake_locks_rear() {
        let mut c = Car::spawn(702.);
        let d = def();
        let w = Weather::new(0, 12., 1.);
        for _ in 0..480 {
            c.step(&d, drive(), &w, STEP);
        }
        assert_eq!(c.surface, Some(road::Surface::Ice));
        assert!(c.speed() > 0. && c.speed() < 4.);
        c.step(
            &d,
            Controls {
                handbrake: true,
                ..Default::default()
            },
            &w,
            STEP,
        );
        assert!(c.wheels[2..].iter().all(|w| w.omega == 0.));
    }
    #[test]
    fn regeneration_returns_only_a_fraction_of_energy() {
        let d = def();
        let mut c = Car::spawn(0.);
        let w = Weather::new(0, 12., 1.);
        for _ in 0..720 {
            c.step(&d, drive(), &w, STEP);
        }
        let spent = c.consumed_wh;
        assert!(spent > 0. && c.battery_kw > 0. && c.recovered_wh == 0.);
        for _ in 0..240 {
            c.step(
                &d,
                Controls {
                    pedal: 0.,
                    ..drive()
                },
                &w,
                STEP,
            );
        }
        assert!(c.battery_kw < 0. && c.recovered_wh > 0. && c.consumed_wh == spent);
        for _ in 0..6000 {
            c.step(
                &d,
                Controls {
                    pedal: 0.,
                    ..drive()
                },
                &w,
                STEP,
            );
        }
        assert!(c.recovered_wh < spent && c.speed().abs() < 0.1);
        assert!(c.battery_kw.abs() < 0.01);
    }
    #[test]
    fn traction_control_reduces_wheelspin_on_ice() {
        let d = def();
        let mut helped = Car::spawn(702.);
        let mut free = helped.clone();
        let w = Weather::new(0, 12., 1.);
        for _ in 0..360 {
            helped.step(&d, drive(), &w, STEP);
            free.step(
                &d,
                Controls {
                    tc: false,
                    ..drive()
                },
                &w,
                STEP,
            );
        }
        assert!(helped.wheels.iter().any(|w| w.traction_control));
        assert!(helped.slip() < 0.18 && free.slip() > 0.9);
        assert!(helped.speed() > free.speed());
    }

    #[test]
    fn weather_wraps_midnight_and_accumulates_snow() {
        let mut w = Weather::new(0, 23.99, 1.);
        let target = Weather::new(6, 23., 1.);
        for _ in 0..600 {
            w.advance(1. / 60., target);
        }
        assert!(w.hour < 1. && w.precip > 0.6 && w.cover > 0. && w.cover < target.cover);
    }
    #[test]
    fn input_is_consumed_only_on_physics_steps() {
        let w = Weather::new(0, 14., 1.);
        let mut sim = Simulation::new(def(), w);
        assert!(!sim.tick(0.5 * STEP, drive(), w));
        assert!(sim.tick(0.5 * STEP, drive(), w));
        assert!(!sim.tick(0., drive(), w));
    }
    #[test]
    fn fixed_step_and_traffic() {
        let w = Weather::new(2, 12., 1.);
        let mut a = Simulation::new(def(), w);
        let mut b = Simulation::new(def(), w);
        for _ in 0..120 {
            a.tick(1. / 60., drive(), w);
            for _ in 0..2 {
                b.tick(1. / 120., drive(), w);
            }
        }
        assert!(a.car().pos.distance(b.car().pos) < 0.06);
        assert!(a.drivers()[0].s < 60.);
        for _ in 0..3600 {
            a.tick(
                1. / 60.,
                Controls {
                    steer: 0.3,
                    ..drive()
                },
                w,
            );
        }
        assert!(
            a.car().pos.is_finite()
                && a.car().roll.abs() < 0.6
                && road::offset(a.car().pos).abs() <= road::RAIL_FACE - 0.94
        );
    }
}
