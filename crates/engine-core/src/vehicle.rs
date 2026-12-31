mod steering;
use crate::{
    BodyDamage, Impact, Weather,
    road::{self, Surface},
    tires::Contact,
};
use bevy_ecs::prelude::*;
use glam::{Quat, Vec3};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
pub struct AudioProfile {
    pub motor_gain: f32,
    pub regeneration_gain: f32,
    pub tire_gain: f32,
    pub cabin_transmission: f32,
    pub suspension_gain: f32,
}
impl Default for AudioProfile {
    fn default() -> Self {
        Self {
            motor_gain: 1.,
            regeneration_gain: 1.,
            tire_gain: 1.,
            cabin_transmission: 0.47,
            suspension_gain: 1.,
        }
    }
}
impl AudioProfile {
    fn valid(self) -> bool {
        [
            self.motor_gain,
            self.regeneration_gain,
            self.tire_gain,
            self.suspension_gain,
        ]
        .into_iter()
        .all(|gain| (0.0..=2.0).contains(&gain))
            && (0.0..=1.0).contains(&self.cabin_transmission)
    }
}
#[derive(Clone, Deserialize, Debug)]
pub struct Trim {
    pub name: String,
    pub front_share: f32,
    pub wheel_torque: f32,
    pub power_kw: f32,
}
#[derive(Clone, Deserialize, Resource, Debug)]
pub struct Definition {
    pub name: String,
    pub file: String,
    pub meters_per_unit: f32,
    pub origin: [f32; 3],
    pub steering_center: [f32; 3],
    pub eye: [f32; 3],
    pub mass: f32,
    pub inertia: f32,
    pub cg_height: f32,
    pub cda: f32,
    pub wheelbase: f32,
    pub track: f32,
    pub radius: f32,
    pub spring: f32,
    pub damper: f32,
    pub travel: f32,
    pub trims: Vec<Trim>,
    pub motor_hz: f32,
    #[serde(default)]
    pub audio: AudioProfile,
}
/// Maximum upward hub travel relative to the stock hub position.
/// The bump stop is fixed to the chassis, independent of spring height.
pub const BUMP_STOP: f32 = 0.041;

impl Definition {
    pub fn read(path: &std::path::Path) -> anyhow::Result<Self> {
        let def: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        anyhow::ensure!(
            !def.trims.is_empty()
                && def.mass > 0.
                && def.inertia > 0.
                && def.radius > 0.
                && def.track > 0.
                && def.wheelbase > 0.
                && def.meters_per_unit > 0.
                && def.spring > 0.
                && def.travel > 0.
                && def.damper >= 0.
                && def.cg_height > 0.
                && def.cda >= 0.
                && (25.0..3000.).contains(&def.motor_hz)
                && def.audio.valid()
                && def
                    .trims
                    .iter()
                    .all(|t| (0.0..=1.0).contains(&t.front_share)
                        && t.power_kw > 0.
                        && t.wheel_torque > 0.),
            "Invalid vehicle definition"
        );
        Ok(def)
    }
    pub fn hub(&self, i: usize) -> Vec3 {
        Vec3::new(
            if i.is_multiple_of(2) { -0.5 } else { 0.5 } * self.track,
            self.radius,
            if i < 2 { -0.5 } else { 0.5 } * self.wheelbase,
        )
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, serde::Serialize, Deserialize)]
pub enum Steering {
    #[default]
    Direct,
    Guided,
    Race,
    Arcade,
}

#[derive(Resource, Default, Clone, Copy)]
pub struct Controls {
    pub pedal: f32,
    /// Signed keyboard demand. In Race its magnitude controls turn-in speed.
    pub steer: f32,
    /// A signed axis represents absolute rack demand, not a held key.
    pub analog: bool,
    pub steering: Steering,
    pub center_lane: bool,
    pub handbrake: bool,
    pub abs: bool,
    pub tc: bool,
    pub esp: bool,
    pub trim: usize,
}
impl Controls {
    /// The same key brakes first, then requests torque in reverse.
    pub(crate) fn brakes_against(&self, speed: f32) -> bool {
        self.pedal.signum() * speed < -0.5 && self.pedal != 0.
    }
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Wheel {
    pub surface: Option<Surface>,
    /// Depth of loose snow under the contact patch (metres).
    pub powder: f32,
    pub compound: u8,
    pub alignment: f32,
    pub damage: crate::WheelDamage,
    /// Liquid water film, normalised from damp (0) to heavy rain (1).
    pub film: f32,
    pub compression_speed: f32,
    pub lateral_slip: f32,
    pub traction_limit: f32,
    pub omega: f32,
    pub angle: f32,
    /// Travel of the rigid hub and compliant travel past the bump stop.
    pub compression: f32,
    pub bump: f32,
    pub normal: f32,
    pub steer: f32,
    pub slip: f32,
    pub abs_active: bool,
    pub traction_control: bool,
}
#[derive(Component, Default, Debug, Clone)]
pub struct Car {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub yaw_rate: f32,
    wheelbase: f32,
    steering_target: Option<f32>,
    steer_intent: f32,
    rack_input: f32,
    arcade: Option<steering::Arcade>,
    tread: Option<(f32, f32)>,
    pub pitch: f32,
    pub roll: f32,
    pitch_rate: f32,
    roll_rate: f32,
    pub steer: f32,
    pub wheels: [Wheel; 4],
    pub cabin: crate::Cabin,
    pub brake: f32,
    pub power: f32,
    /// Electrical power at the battery, negative during regeneration.
    pub battery_kw: f32,
    pub recovered_wh: f32,
    pub consumed_wh: f32,
    pub damage: f32,
    pub impact: f32,
    pub dents: BodyDamage,
    pub setup: crate::Customization,
    pub winter: crate::Winter,
    pub loose: [Option<crate::LoosePanel>; 2],
    pub hit: Impact,
    pub scrape: f32,
    pub scrape_point: Vec3,
    pub distance: f32,
    pub surface: Option<Surface>,
}
impl Car {
    pub fn spawn(s: f32) -> Self {
        Self {
            pos: road::point(s, road::INNER),
            yaw: road::heading(s),
            ..Default::default()
        }
    }
    pub fn rot(&self) -> Quat {
        Quat::from_rotation_y(-self.yaw)
    }
    pub fn body(&self) -> Quat {
        self.rot() * Quat::from_rotation_x(self.pitch) * Quat::from_rotation_z(self.roll)
    }
    /// Direction along the road that the nose points towards, even at a standstill.
    pub fn road_direction(&self) -> f32 {
        (self.yaw - road::heading(-self.pos.z)).cos().signum()
    }
    /// Track the nearest forward lane with curvature feedforward and cross-track correction.
    /// No throttle, braking, obstacle avoidance or lane change authority.
    pub fn lane_input(&self) -> f32 {
        let speed = self.speed();
        let offset = road::offset(self.pos);
        let dir = self.road_direction();
        if speed < 3. || offset * dir < 0.35 || self.wheelbase <= 0. {
            return 0.;
        }
        let cross_track =
            (road::nearest_lane(offset) - offset) * road::heading(-self.pos.z).cos() * dir;
        self.course_input(cross_track * 1.65 / (speed + 3.), dir)
            .clamp(-0.4, 0.4)
    }

    fn course_input(&self, requested: f32, dir: f32) -> f32 {
        let speed = self.speed();
        let s = -self.pos.z;
        let tangent = road::heading(s) + if dir < 0. { std::f32::consts::PI } else { 0. };
        let yaw_error = tangent - self.yaw;
        if yaw_error.cos() < 0.5 {
            return 0.;
        }
        let preview = s + dir * speed * 0.24;
        let curvature =
            (road::heading(preview + 3.) - road::heading(preview - 3.)) * tangent.cos() / 6.;
        let course_error = tangent - self.vel.x.atan2(-self.vel.z);
        let heading = 0.25 * yaw_error.sin() + 0.75 * course_error.sin();
        let correction = (heading + requested) * 0.47;
        let angle = (self.wheelbase * curvature).atan()
            + correction
            + (speed * curvature - self.yaw_rate) * 0.065;
        (angle / steering_lock(speed)).clamp(-1., 1.)
    }
    pub fn speed(&self) -> f32 {
        self.vel.dot(self.rot() * Vec3::NEG_Z)
    }
    pub fn slip(&self) -> f32 {
        self.wheels.iter().map(|w| w.slip).fold(0., f32::max)
    }
    pub fn step(&mut self, def: &Definition, input: Controls, w: &Weather, dt: f32) {
        let trim = &def.trims[input.trim];
        self.wheelbase = def.wheelbase;
        let speed = self.speed();
        let m = def.mass;
        let fwd = self.rot() * Vec3::NEG_Z;
        let right = self.rot() * Vec3::X;
        let lateral = right.dot(self.vel);
        let guidance = self.update_steering(input, dt, w);
        let rear_steer = self.arcade.map_or(0., |state| state.rear);
        let cornering = self.arcade.map_or(1., |state| state.cornering);
        let front = self.steer.tan();
        let rear = rear_steer.tan();
        let opposing = input.brakes_against(speed);
        let demand = if opposing || (speed < -13. && input.pedal < 0.) {
            0.
        } else {
            input.pedal
        };
        self.brake = if input.handbrake {
            1.
        } else if opposing {
            input.pedal.abs()
        } else if demand == 0. {
            (speed.abs() * 0.16).min(0.22)
        } else {
            0.
        };
        self.power = demand.abs();
        let total = trim
            .wheel_torque
            .min(trim.power_kw * 1000. * def.radius / speed.abs().max(1.));
        let drive = if input.tc {
            guidance.map_or(1., |cmd| cmd.drive)
        } else {
            1.
        };
        let mut force = Vec3::NEG_Y * m * 9.81;
        let (mut yaw_t, mut roll_t, mut pitch_t) = (0., 0., 0.);
        let mut recovered_watts = 0.;
        let mut shaft_watts = 0.;
        let mut available_grip = 0.;
        let mut cornering_load = 0.;
        let mut tire_load = 0.;
        let mut dominant_load = 0.;
        let (stiffness, damping) = self.setup.springs();
        let lift = self.setup.lift();
        self.winter.tick_tracks(dt);
        for part in self.loose.iter_mut().flatten() {
            part.advance(dt, w);
        }
        let mut bank_load = 0.;
        let bank_scale = road::bank_scale(w.cover);
        self.surface = None;
        for i in 0..4 {
            self.wheels[i].leak(dt);
            let hub = self.bent_hub(def, i);
            let radius = self.wheels[i].loaded_radius(def.radius);
            let arm = self.body() * (hub - Vec3::Y * radius);
            let contact = self.pos + arm;
            let surface = Surface::at(contact, w);
            let damage = self.corner_damage(i);
            let wh = &mut self.wheels[i];
            wh.alignment = damage;
            let x = road::offset(contact);
            let depth = road::bank(-contact.z, x) * bank_scale;
            let dy = road::height(-contact.z, x) + 0.16 * depth - contact.y;
            // The shortened spring can sag only into the remaining stroke.
            // Retain full droop on the unloaded side and load the stop on
            // the compressed side, including on the -25 mm sport springs.
            let rest = lift - damage * (0.023 + lift * 0.55);
            // The compliant part of the travel is still felt by the
            // spring/damper. Clipping its rate would unload the inside
            // tyre in rapid high-speed direction changes.
            let comp = (dy + rest).clamp(-def.travel, def.travel) - rest;
            let rate = (comp - (wh.compression + wh.bump)) / dt;
            wh.compression_speed +=
                (rate.clamp(-4., 4.) - wh.compression_speed) * (1. - (-dt * 46.).exp());
            let damp = def.damper * damping * (1. - 0.64 * damage) * rate;
            wh.compression = comp.min(BUMP_STOP);
            wh.bump = comp - wh.compression;
            wh.normal = if dy + rest < -def.travel {
                0.
            } else {
                (m * 9.81 * 0.25
                    + (comp + rest) * def.spring * stiffness * (1. - 0.31 * damage)
                    + damp
                    + (dy - comp).max(0.) * 150000.)
                    .clamp(0., m * 9.81 * 0.95)
            };
            wh.surface = (wh.normal > 0.).then_some(surface);
            // Polished winter ruts also use Wet, but have no standing rainwater.
            wh.film = if wh.surface == Some(Surface::Wet) && w.temp > 0. {
                (w.precip * 1.5).clamp(0., 1.)
            } else {
                0.
            };
            wh.powder = if wh.normal > 0. {
                let loose = road::powder(contact, w, surface) + depth;
                if loose > 0.006 {
                    let rut = self
                        .winter
                        .compact(contact, i, wh.normal / 4439., speed, dt);
                    let powder = loose * (1. - 0.48 * rut);
                    bank_load += wh.normal * (powder - 0.085 - lift).max(0.);
                    powder
                } else {
                    loose
                }
            } else {
                0.
            };
            force.y += wh.normal;
            roll_t += hub.x * wh.normal;
            pitch_t -= hub.z * wh.normal;
            // Both axles share a turning centre. Rear steer is zero outside Arcade.
            let rack = if i < 2 { front } else { rear };
            let lock = 1. - 0.46 * wh.damage.bend;
            wh.steer = (rack / (1. - hub.x * (front - rear) / def.wheelbase)).atan() * lock
                - hub.x.signum() * (damage * 0.074 + wh.damage.bend * 0.062);
            let (sn, cs) = wh.steer.sin_cos();
            let forward = fwd * cs + right * sn;
            let side = right * cs - fwd * sn;
            let vp = self.vel - self.yaw_rate * (right * hub.z + fwd * hub.x);
            let vx = vp.dot(forward);
            let vy = vp.dot(side);
            if wh.normal > dominant_load {
                self.surface = Some(surface);
                dominant_load = wh.normal;
            }
            let grip = wh.grip_factor(surface, vx);
            available_grip += wh.normal * surface.grip() * grip;
            cornering_load += wh.normal * surface.cornering() * grip;
            tire_load += wh.normal;
            let share = if i < 2 {
                trim.front_share
            } else {
                1. - trim.front_share
            };
            let omega = wh.omega.abs().max(1.);
            let motor = demand * drive * total.min(trim.power_kw * 1000. / omega) * share * 0.5;
            let regeneration = if demand == 0. {
                (speed.abs() * 115.).min(820.).min(65000. / omega) * share * 0.5
            } else {
                0.
            };
            let brake = if opposing {
                (if i < 2 { 2150. } else { 1380. }) * input.pedal.abs()
            } else {
                0.
            };
            let reaction = wh.resolve(
                Contact {
                    longitudinal: vx,
                    lateral: vy,
                    radius,
                    motor,
                    brake,
                    regeneration,
                    locked: input.handbrake && i >= 2,
                    abs: input.abs,
                    tc: input.tc,
                    surface,
                },
                dt,
            );
            wh.traction_control |= drive < 0.98 && demand > 0.;
            recovered_watts += reaction.recovered_watts;
            shaft_watts += reaction.shaft_watts;
            let f = forward * reaction.traction + side * (reaction.lateral * cornering);
            force += f;
            let (a, b) = (f.dot(fwd), f.dot(right));
            yaw_t -= hub.z * b + hub.x * a;
            pitch_t += def.cg_height * a;
            roll_t += def.cg_height * b;
        }
        // Relative airflow follows the same world direction as the flakes.
        // Sample all four contacts after the current tyre solve.
        let air = self.rot().conjugate() * (Vec3::new(w.wind, 0., 0.25) - self.vel);
        self.winter
            .snow
            .advance(w, air, speed, &self.wheels, def.radius, dt);
        // Progressive bump rubbers resist large body angles. An anti-roll
        // couple is internal to the axle, never extra vertical tyre load.
        let travel = self.roll.abs();
        let excess = (travel - 0.037).max(0.);
        roll_t -= self.roll.signum() * excess * excess * 219000.;
        let pitch_stop = (self.pitch.abs() - 0.041).max(0.);
        pitch_t -= self.pitch.signum() * pitch_stop * pitch_stop * 320000.;
        // Filter contact-weighted grip so the steering does not snap when
        // the dominant wheel changes between a wet rut and packed snow.
        if tire_load > 1. {
            let avg = (available_grip / tire_load, cornering_load / tire_load);
            let tread = self.tread.get_or_insert(avg);
            let k = 1. - (-dt * 14.).exp();
            tread.0 += (avg.0 - tread.0) * k;
            tread.1 += (avg.1 - tread.1) * k;
        }
        let drawn = shaft_watts / 0.90;
        self.battery_kw = (drawn - recovered_watts) / 1000.;
        self.consumed_wh += drawn * dt / 3600.;
        self.recovered_wh += recovered_watts * dt / 3600.;
        if input.esp && !input.handbrake {
            // The tyres cannot follow a requested yaw rate beyond lateral grip / speed.
            // Dampen the spin on quick reversals without steering towards a lane.
            let fast = ((speed.abs() - 7.) / 10.).clamp(0., 1.);
            let authority = (available_grip * (0.20 + fast * 0.25)).min(1750. + fast * 2750.);
            let max_yaw = (available_grip / (m * speed.abs().max(1.))).clamp(0.06, 1.15);
            let target = (speed * self.steer.tan() / def.wheelbase).clamp(-max_yaw, max_yaw);
            let target = guidance.map_or(target, |cmd| target + (cmd.yaw - target) * cmd.blend);
            let damping = (target - self.yaw_rate) * (3300. + 5500. * fast);
            let correction = (lateral - guidance.map_or(0., |cmd| cmd.lateral * cmd.blend))
                * (560. + fast * 900.)
                * speed.signum();
            yaw_t += (damping + correction).clamp(-authority, authority);
        }
        let planar = Vec3::new(self.vel.x, 0., self.vel.z);
        force -= planar * (0.62 * def.cda * planar.length());
        let s = -self.pos.z;
        force.z += m * 9.81 * (road::elevation(s + 0.5) - road::elevation(s - 0.5));
        // Beyond the sill, compacting a bow wave can consume all the available
        // thrust. Do not let a static resistance reverse the car by itself.
        self.winter.buried = (bank_load / (m * 9.81 * 0.135)).clamp(0., 1.);
        if bank_load > 0. {
            let after = planar + Vec3::new(force.x, 0., force.z) * (dt / m);
            let resistance = (bank_load * 2.15).min(after.length() * m / dt);
            force -= after.normalize_or_zero() * resistance;
        }
        self.vel += force * (dt / m);
        if demand == 0. && planar.length() < 0.12 {
            self.vel.x = 0.;
            self.vel.z = 0.;
            for wheel in &mut self.wheels {
                wheel.omega = 0.;
            }
        }
        self.yaw_rate += yaw_t / def.inertia * dt;
        self.yaw += self.yaw_rate * dt;
        self.roll_rate += roll_t / (m * 0.38) * dt;
        self.pitch_rate += pitch_t / (m * 1.62) * dt;
        self.roll += self.roll_rate * dt;
        self.pitch += self.pitch_rate * dt;
        self.distance += planar.length() * dt;
        self.pos += self.vel * dt;
        self.impact *= (-dt * 6.).exp();
        self.hit.age += dt;
        self.scrape = (self.scrape - dt * 8.).max(0.);
        self.rail_contact(def, dt);
    }
}

// Keep full lock for manoeuvres. A single curve governs both player and assist.
fn steering_lock(speed: f32) -> f32 {
    let above_crawl = (speed.abs() - 4.).max(0.);
    let t = ((speed.abs() - 10.) / 13.).clamp(0., 1.);
    let blend = t * t * (3. - 2. * t);
    let coefficient = 0.019 + 0.037 * blend;
    0.70 / (1. + above_crawl * above_crawl * coefficient)
        + (0.013 - 0.007 * blend) * (above_crawl / 20.).min(1.)
}

#[cfg(test)]
mod handling {
    use super::*;
    use crate::STEP;

    fn setup(trim: usize) -> (Definition, Car, Controls) {
        let d = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        let controls = Controls {
            pedal: 1.,
            steer: -1.,
            tc: true,
            abs: true,
            esp: true,
            trim,
            handbrake: false,
            steering: Steering::Direct,
            center_lane: false,
            analog: false,
        };
        (d, Car::spawn(30.), controls)
    }

    #[test]
    fn split_surface_load_and_snow_drag() {
        let (def, mut c, mut input) = setup(0);
        c.pos = road::point(112., 7.53);
        c.yaw = road::heading(112.);
        input.steer = 0.;
        let weather = Weather::new(0, 12., 1.);
        for _ in 0..52 {
            c.step(&def, input, &weather, STEP);
        }
        for axle in c.wheels.as_chunks::<2>().0 {
            assert_eq!(axle[0].surface, Some(Surface::Asphalt));
            assert_eq!(axle[1].surface, Some(Surface::Packed));
            assert!(axle[1].powder > 0.02 && axle[0].powder == 0.);
            assert!(axle[0].traction_limit > axle[1].traction_limit * 1.35);
        }
        assert!(c.wheels[2].normal + c.wheels[3].normal > c.wheels[0].normal + c.wheels[1].normal);
    }

    #[test]
    fn deep_snow_arrests_the_car_but_the_ploughed_lanes_stay_open() {
        let (def, mut car, mut input) = setup(0);
        let storm = Weather::new(4, 12., 1.);
        input.steer = 0.;
        let mut shoulder = car.clone();
        shoulder.pos = road::point(30., 9.54);
        for _ in 0..240 {
            shoulder.step(&def, input, &storm, STEP);
            car.step(&def, input, &storm, STEP);
        }
        assert!(
            car.winter.buried < 0.02 && car.speed() > 1.,
            "open lane {}",
            car.speed()
        );
        assert!(
            shoulder.winter.buried > 0.5 && shoulder.speed().abs() < 0.4,
            "bank {}, speed {}",
            shoulder.winter.buried,
            shoulder.speed()
        );
    }

    #[test]
    fn tyre_choice_changes_grip_on_ice_and_bare_asphalt() {
        let (def, _, mut input) = setup(0);
        input.steer = 0.;
        let weather = Weather::new(0, 12., 1.);
        let at = |s| {
            [0, 1, 2].map(|tires| {
                let mut car = Car::spawn(s);
                car.equip(crate::Customization {
                    tires,
                    ..Default::default()
                });
                car.settle(&def);
                for _ in 0..16 {
                    car.step(&def, input, &weather, STEP);
                }
                car.wheels.iter().map(|w| w.traction_limit).sum::<f32>()
            })
        };
        let [stock, friction, studs] = at(710.);
        assert!(studs > friction && friction > stock);
        let [stock, friction, studs] = at(45.);
        assert!(stock > friction && friction > studs);
    }

    #[test]
    fn small_trigger_input_brakes_before_reversing() {
        let (def, mut c, mut input) = setup(0);
        let weather = Weather::new(0, 14., 1.);
        c.vel = c.rot() * Vec3::NEG_Z * 3.;
        input.steer = 0.;
        input.pedal = -0.085;
        input.analog = true;
        c.step(&def, input, &weather, STEP);
        assert_eq!(c.power, 0.);
        assert_eq!(c.brake, 0.085);
        c.vel = Vec3::ZERO;
        c.step(&def, input, &weather, STEP);
        assert_eq!(c.power, 0.085);
    }

    #[test]
    fn partial_stick_does_not_ramp_to_full_lock() {
        let (def, mut c, mut input) = setup(0);
        input.steer = 0.25;
        input.analog = true;
        input.steering = Steering::Race;
        input.pedal = 0.;
        let weather = Weather::new(0, 14., 1.);
        for _ in 0..120 {
            c.step(&def, input, &weather, STEP);
        }
        assert!((0.115..0.155).contains(&c.steer));
        input.steer = -0.35;
        for _ in 0..4 {
            c.step(&def, input, &weather, STEP);
        }
        assert!(c.steer < 0.);
    }
    #[test]
    fn full_lock_turn_from_rest_clears_the_rails() {
        for trim in 0..2 {
            for preset in [0, 2, 4] {
                let (d, mut car, input) = setup(trim);
                let w = Weather::new(preset, 16., 1.);
                for _ in 0..1440 {
                    car.step(&d, input, &w, STEP);
                    if car.yaw - road::heading(-car.pos.z) <= -std::f32::consts::PI {
                        break;
                    }
                }
                assert!(car.yaw - road::heading(-car.pos.z) <= -std::f32::consts::PI);
                assert!(road::offset(car.pos) < -road::INNER);
                assert_eq!(car.damage, 0.);
            }
        }
    }

    #[test]
    fn guided_keys_tap_change_lanes_and_settle_without_countersteering() {
        for trim in 0..2 {
            for (preset, speed) in [(0, 16.), (2, 25.), (0, 120. / 3.6), (2, 120. / 3.6)] {
                for (held, expected) in [(36, road::INNER + 0.62), (216, road::OUTER)] {
                    for stride in [2, 4, 8] {
                        let (d, mut car, mut input) = setup(trim);
                        let w = Weather::new(preset, 16., 1.);
                        car.vel = car.rot() * Vec3::NEG_Z * speed;
                        for wheel in &mut car.wheels {
                            wheel.omega = speed / d.radius;
                        }
                        input.steering = Steering::Guided;
                        for i in 0..600 {
                            if i % stride == 0 {
                                input.steer = if i < held { 1. } else { 0. };
                            }
                            car.step(&d, input, &w, STEP);
                        }
                        let x = road::offset(car.pos);
                        assert!(
                            (x - expected).abs() < 0.90,
                            "{speed} {preset} {stride} {x} expected {expected}"
                        );
                        assert!((car.yaw - road::heading(-car.pos.z)).abs() < 0.05);
                        assert_eq!(car.damage, 0.);
                    }
                }
            }
        }
    }

    #[test]
    fn six_guided_lane_changes_through_the_bend() {
        for trim in 0..2 {
            for (preset, speed) in [(0, 120. / 3.6), (2, 25.), (2, 120. / 3.6), (4, 25.)] {
                let (d, mut c, mut input) = setup(trim);
                input.steering = Steering::Guided;
                let sky = Weather::new(preset, 16., 1.);
                c.vel = c.rot() * Vec3::NEG_Z * speed;
                for wheel in &mut c.wheels {
                    wheel.omega = speed / d.radius;
                }
                let mut marks = [0.; 6];
                for i in 0..2880 {
                    input.steer = match i % 960 {
                        0..=215 => 1.,
                        480..=695 => -1.,
                        _ => 0.,
                    };
                    input.pedal = ((speed - c.speed()) * 0.52).clamp(0., 1.);
                    c.step(&d, input, &sky, STEP);
                    let x = road::offset(c.pos);
                    assert!(
                        (0.5..road::ASPHALT_EDGE).contains(&x),
                        "trim {trim} preset {preset} tick {i} offset {x}"
                    );
                    if i % 480 == 479 {
                        marks[i / 480] = x;
                        let goal = if i % 960 == 479 {
                            road::OUTER
                        } else {
                            road::INNER
                        };
                        assert!(
                            (x - goal).abs() < 1.25,
                            "trim {trim} preset {preset} {marks:?}"
                        );
                    }
                }
                assert_eq!(c.damage, 0.);
                eprintln!(
                    "trim {trim}, preset {preset}, {:.0} km/h {marks:.2?}",
                    speed * 3.6
                );
            }
        }
    }

    #[test]
    fn guided_turn_and_handbrake_keep_manual_control() {
        for trim in 0..2 {
            let (d, mut car, mut input) = setup(trim);
            let sky = Weather::new(0, 16., 1.);
            input.steering = Steering::Guided;
            for _ in 0..1440 {
                car.step(&d, input, &sky, STEP);
                if car.yaw - road::heading(-car.pos.z) <= -std::f32::consts::PI {
                    break;
                }
            }
            assert!(
                car.yaw - road::heading(-car.pos.z) <= -std::f32::consts::PI && car.damage == 0.
            );
            car.vel = car.rot() * Vec3::NEG_Z * 25.;
            let mut other = car.clone();
            input.handbrake = true;
            for _ in 0..60 {
                car.step(&d, input, &sky, STEP);
                other.step(
                    &d,
                    Controls {
                        steering: Steering::Direct,
                        ..input
                    },
                    &sky,
                    STEP,
                );
            }
            assert_eq!(car.pos, other.pos);
            assert_eq!(car.steer, other.steer);
        }
    }

    #[test]
    fn lane_change_under_power_stays_stable() {
        for trim in 0..2 {
            for (preset, speed, right, left) in [(2, 25., 215, 190), (0, 120. / 3.6, 215, 190)] {
                let (d, mut car, mut input) = setup(trim);
                let w = Weather::new(preset, 16., 1.);
                car.vel = car.rot() * Vec3::NEG_Z * speed;
                for wheel in &mut car.wheels {
                    wheel.omega = speed / d.radius;
                }
                for frame in 0..540 {
                    input.steer = if frame < right {
                        1.
                    } else if frame < right + left {
                        -1.
                    } else {
                        0.
                    };
                    car.step(&d, input, &w, STEP);
                }
                let offset = road::offset(car.pos);
                eprintln!(
                    "trim {trim}, {:.0} km/h, offset {offset:.2}, final speed {:.0} km/h",
                    speed * 3.6,
                    car.speed() * 3.6
                );
                assert!((offset - road::OUTER).abs() < 1.);
                assert!((car.yaw - road::heading(-car.pos.z)).abs() < 0.1);
                assert!(car.speed() > speed && car.damage == 0.);
            }
        }
    }

    #[test]
    fn brushing_rail_preserves_tangential_speed() {
        let (d, mut car, mut input) = setup(0);
        input.steer = 0.;
        let forward = car.rot() * Vec3::NEG_Z;
        car.pos = road::point(30., road::RAIL_FACE - 0.95);
        car.vel = forward * 30. + car.rot() * Vec3::X * 2.;
        for wheel in &mut car.wheels {
            wheel.omega = 30. / d.radius;
        }
        car.step(&d, input, &Weather::new(0, 16., 1.), STEP);
        assert!(car.damage > 0. && car.vel.dot(forward) > 29.5);
        assert!(road::offset(car.pos) < road::RAIL_FACE - 0.94);
        assert!(car.scrape > 0. && car.hit.rail);
        assert_eq!(car.dents.ends, [0.; 4]);
        assert!(car.dents.sides[2] > 0. && car.dents.sides[0] == 0.);
    }

    #[test]
    fn a_rear_hit_leaves_the_nose_intact_and_releases_the_rail() {
        let (d, mut c, mut input) = setup(0);
        input.steer = 0.;
        let right = c.rot() * Vec3::X;
        c.yaw -= std::f32::consts::FRAC_PI_2;
        c.pos = road::point(30., road::RAIL_FACE - 2.31);
        c.vel = right * 12.;
        let sky = Weather::new(0, 16., 1.);
        c.step(&d, input, &sky, STEP);
        assert_eq!(c.dents.ends[..2], [0., 0.]);
        assert!(c.dents.ends[2] > 0.75 && c.dents.ends[3] > 0.75 && c.hit.rail);
        let mark = c.hit.point;
        for _ in 0..360 {
            c.step(&d, input, &sky, STEP);
        }
        assert_eq!(c.hit.point, mark);
        assert!(c.hit.age > 1.45 && c.impact < 0.01 && c.speed() > 1.);
        assert!(road::offset(c.pos) < 7.);
    }
}
