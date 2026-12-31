//! Player-specific equipment, persistent local snow compression and broken parts.
use crate::{Car, Weather, road};
use glam::Vec3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Customization {
    pub rims: u8,
    pub tint: u8,
    pub suspension: u8,
    pub tires: u8,
    pub trim: u8,
}
impl Customization {
    pub fn lift(self) -> f32 {
        match self.suspension {
            1 => -0.025,
            2 => 0.030,
            _ => 0.,
        }
    }
    pub(crate) fn springs(self) -> (f32, f32) {
        match self.suspension {
            1 => (1.23, 1.14),
            2 => (0.91, 1.08),
            _ => (1., 1.),
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
struct Print {
    x: f32,
    at: f32,
    row: i32,
    pressure: f32,
}

#[derive(Default, Clone, Debug)]
pub struct Winter {
    /// Accumulation on the bodywork and the exposed, unwiped glass.
    pub deposit: f32,
    pub glass_snow: f32,
    pub buried: f32,
    time: f32,
    // Half-metre strips on a bounded, rolling local grid. Each axle
    // follows the same pair of tracks in either direction of travel.
    tracks: Vec<[Print; 2]>,
}

impl Winter {
    pub(crate) fn advance(&mut self, w: &Weather, speed: f32, dt: f32) {
        self.time += dt;
        let snowfall = w.precip.clamp(0., 1.35) * (-w.temp * 1.6).clamp(0., 1.);
        let wind = (speed.abs() / 52.).min(1.35);
        let melt = w.temp.clamp(0., 5.) * (0.044 + 0.10 * w.precip);
        // Accretion and loss act together, including at motorway speeds.
        // Integrate analytically so the time course is frame-rate independent.
        let layer = |mass: f32, fall: f32, loss: f32| {
            let rate = fall + loss;
            let target = fall / rate;
            (mass + (target - mass) * -(-rate * dt).exp_m1()).clamp(0., 1.)
        };
        self.deposit = layer(
            self.deposit,
            0.049 * snowfall * (1. + 0.32 * wind),
            0.003 + 0.096 * wind * wind + melt,
        );
        self.glass_snow = layer(
            self.glass_snow,
            0.31 * snowfall * (1. + 0.7 * wind),
            0.037 + 0.057 * wind + 2. * melt,
        );
    }

    pub(crate) fn compact(
        &mut self,
        point: Vec3,
        index: usize,
        weight: f32,
        velocity: f32,
        dt: f32,
    ) -> f32 {
        const ROWS: usize = 256;
        if self.tracks.is_empty() {
            self.tracks.resize(ROWS, [Print::default(); 2]);
        }
        let row = (point.z * 2.).floor() as i32;
        let old = &mut self.tracks[row.rem_euclid(ROWS as i32) as usize][index % 2];
        let overlap = (1. - (point.x - old.x).abs() / 0.32).clamp(0., 1.);
        let age = (1. - (self.time - old.at) / 36.).max(0.);
        let previous = if old.row == row {
            overlap * age * old.pressure
        } else {
            0.
        };
        if weight > 0. && velocity.abs() > 0.15 {
            let press = weight.min(1.25) * velocity.abs() * dt * 2.35;
            *old = Print {
                x: point.x,
                at: self.time,
                row,
                pressure: (previous + press).min(1.),
            };
        }
        previous
    }
}

impl Car {
    /// Establish the same contact patch before the first simulation step
    /// that the dynamic suspension will see. Garage and recovery can both
    /// render while physics is paused, including on an incline.
    pub(crate) fn settle(&mut self, def: &crate::Definition) {
        let ground = |i| {
            let at = self.pos + self.rot() * (def.hub(i) - Vec3::Y * def.radius);
            road::height(-at.z, road::offset(at))
        };
        let [fl, fr, rl, rr] = std::array::from_fn(ground);
        self.pitch = ((fl + fr - rl - rr) * 0.5 / def.wheelbase).atan();
        self.roll = ((fr + rr - fl - rl) * 0.5 / def.track).atan();
        self.pos.y = (fl + fr + rl + rr) * 0.25 + self.setup.lift();
        for i in 0..4 {
            let at = self.pos + self.body() * (def.hub(i) - Vec3::Y * def.radius);
            let travel = road::height(-at.z, road::offset(at)) - at.y;
            self.wheels[i].compression = travel.min(crate::BUMP_STOP);
            self.wheels[i].bump = travel - self.wheels[i].compression;
        }
    }

    pub fn equip(&mut self, setup: Customization) {
        let delta = setup.lift() - self.setup.lift();
        self.pos.y += delta;
        for w in &mut self.wheels {
            let travel = w.compression + w.bump - delta;
            w.compression = travel.min(crate::BUMP_STOP);
            w.bump = travel - w.compression;
            w.compound = setup.tires;
        }
        self.setup = setup;
    }
    pub fn corner_damage(&self, i: usize) -> f32 {
        let side = self.dents.sides[(i % 2) * 2 + i / 2];
        ((self.dents.ends[i] * 0.79 + side * 0.85 - 0.41) / 0.67)
            .clamp(0., 1.)
            .max(self.wheels[i].damage.bend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Definition, STEP, Simulation};
    #[test]
    fn tracks_follow_the_footprint_and_refill() {
        let mut winter = Winter::default();
        for _ in 0..18 {
            winter.compact(Vec3::Z, 0, 1., 9., STEP);
        }
        assert!(winter.compact(Vec3::Z, 2, 1., 0., STEP) > 0.9);
        assert_eq!(winter.compact(Vec3::Z + Vec3::X, 2, 1., 0., STEP), 0.);
        assert_eq!(winter.compact(Vec3::Z * 129., 2, 1., 0., STEP), 0.);
        winter.time += 40.;
        assert_eq!(winter.compact(Vec3::Z, 0, 1., 0., STEP), 0.);
    }
    #[test]
    fn snow_collects_and_sheds_with_wind_and_thaw() {
        let mut winter = Winter::default();
        for _ in 0..1200 {
            winter.advance(&Weather::new(6, 23., 1.), 0., 1. / 30.);
        }
        let parked = winter.deposit;
        assert!(parked > 0.6);
        for _ in 0..600 {
            winter.advance(&Weather::new(7, 12., 1.), 32., 1. / 30.);
        }
        assert!(winter.deposit < parked * 0.25);
    }
    #[test]
    fn light_snow_builds_gradually_even_on_a_fast_car() {
        for preset in [2, 3, 4, 6] {
            for speed in [0., 32., 68.] {
                let w = Weather::new(preset, 14., 1.);
                let mut winter = Winter::default();
                let mut reference = Winter::default();
                for _ in 0..15 {
                    let before = winter.deposit;
                    for _ in 0..240 {
                        winter.advance(&w, speed, STEP);
                    }
                    assert!(winter.deposit > before && winter.deposit - before < 0.09);
                    reference.advance(&w, speed, 1.);
                }
                assert!(winter.deposit > 0.09 && winter.glass_snow > 0.4);
                assert!((winter.deposit - reference.deposit).abs() < 0.00002);
                let covered = winter.deposit;
                winter.advance(&Weather::new(0, 14., 1.), speed, STEP);
                assert!(winter.deposit <= covered && winter.deposit > covered - 0.002);
            }
        }
        let mut clear = Winter::default();
        for preset in [0, 1, 5, 7] {
            clear.advance(&Weather::new(preset, 14., 1.), 22., 30.);
        }
        clear.advance(&Weather::new(4, 14., 0.), 22., 30.);
        assert_eq!((clear.deposit, clear.glass_snow), (0., 0.));
    }

    #[test]
    fn damaged_springs_respect_the_wheel_well_at_every_height() {
        let def = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        for suspension in 0..3 {
            for corner in 0..4 {
                let mut c = Car::spawn(30.);
                c.equip(Customization {
                    suspension,
                    ..Default::default()
                });
                c.dents.ends[corner] = 1.;
                c.dents.sides[corner % 2 * 2 + corner / 2] = 1.;
                c.vel.y = -0.75;
                for _ in 0..720 {
                    c.step(&def, Default::default(), &Weather::new(0, 13., 1.), STEP);
                    assert!(
                        c.wheels
                            .iter()
                            .all(|w| w.compression <= crate::BUMP_STOP + 0.00001)
                    );
                }
                assert!(c.wheels[corner].alignment > 0.99);
                for (i, w) in c.wheels.iter().enumerate() {
                    let foot =
                        c.pos + c.body() * (def.hub(i) - Vec3::Y * (def.radius - w.compression));
                    let gap = foot.y - road::snow_height(foot, 0.);
                    assert!(
                        gap.abs() < 0.019,
                        "suspension {suspension}, wheel {i}, gap {gap}"
                    );
                }
            }
        }
    }

    #[test]
    fn recovery_restores_car_and_preserves_equipment() {
        let mut sim = Simulation::new(
            Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap(),
            Weather::new(6, 23., 1.),
        );
        let setup = Customization {
            suspension: 2,
            tires: 2,
            ..Default::default()
        };
        sim.equip(setup);
        sim.reset();
        assert_eq!(sim.car().setup, setup);
        assert!(sim.car().wheels.iter().all(|w| w.compound == 2));
        assert_eq!(sim.car().damage, 0.);
        let mean = sim.car().wheels.iter().map(|w| w.compression).sum::<f32>() * 0.25;
        assert!((mean + 0.03).abs() < 0.001);
    }

    #[test]
    fn garage_tyres_touch_the_road_at_all_ride_heights() {
        let def = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        let mut sim = Simulation::new(def.clone(), Weather::new(0, 12., 1.));
        for suspension in [0, 1, 2, 0] {
            sim.equip(Customization {
                suspension,
                ..Default::default()
            });
            let c = sim.car();
            for (i, w) in c.wheels.iter().enumerate() {
                let ground =
                    c.pos + c.body() * (def.hub(i) + Vec3::Y * (w.compression - def.radius));
                let clearance = ground.y - road::height(-ground.z, road::offset(ground));
                assert!(
                    clearance.abs() < 0.001,
                    "wheel {i}, height {suspension}, gap {clearance}"
                );
            }
        }
    }
    #[test]
    fn broken_bumper_separates_and_settles() {
        let mut car = Car::spawn(88.);
        car.strike(Vec3::new(0.64, 0., -2.2), Vec3::Z, 15., false);
        assert!(car.corner_damage(1) > 0.4 && car.loose[1].is_none());
        let mut part = car.loose[0].unwrap();
        let start = part.center;
        for _ in 0..1400 {
            part.advance(STEP, &Weather::new(0, 12., 1.));
        }
        assert!(part.is_resting() && part.center.distance(start) > 0.5);
        assert!(part.orientation.is_normalized());
    }
}
