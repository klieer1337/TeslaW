//! Contact and turbulent noise. Keep a separate seed and a physically
//! driven mix for every tyre rather than panning one copy four times.
use super::{RATE, db, source};
use engine_core::{AudioProfile, Car, Driver, Weather, Wheel, road::Surface};
use glam::Vec3;
use kira::{AudioManager, Tween, sound::static_sound::StaticSoundHandle};
use std::f32::consts::TAU;

pub(super) fn detail(id: usize, i: u32, seed: u32, bands: [f32; 4]) -> f32 {
    let [white, low, mid, bass] = bands;
    let t = i as f32 / RATE as f32;
    let p = t * TAU;
    match id {
        18..=21 => {
            // A stream of irregular short impacts with grit between them.
            let k = (i / (234 + id as u32 * 7))
                .wrapping_mul(1234567)
                .wrapping_add(id as u32 * 583);
            let f = k.wrapping_mul(747796405).rotate_left(13);
            let r = (f & 65535) as f32 / 65535.;
            let age = (i % (234 + id as u32 * 7)) as f32 / RATE as f32;
            let burst = (-age * (165. + 310. * r)).exp() * r * r;
            let chips = (p * (1260. + 1930. * r)).sin() * 0.13 + (white - mid) * 0.45;
            (chips + 1.35 * mid + 2.1 * low) * burst + 0.29 * (low - bass)
        }
        22..=25 => (mid - low) * 0.53 + (white - mid) * 0.115 + low * 0.43,
        26 | 27 => {
            let flutter = 0.73 + 0.16 * (p * 2.33).sin() + 0.08 * (p * 7.).sin();
            ((mid - low) * 0.184 + (low - bass) * 0.79 + 0.42 * bass) * flutter
        }
        28 => (bass * 2.23 + low * 0.83 + (p * 49.).sin() * 0.23) * (0.66 + 0.27 * (p * 5.).sin()),
        29 => {
            let knocks = (1. - (p * 14.).cos()).powi(5) * 0.03;
            ((p * 423.).sin() * 0.15 + mid * 0.67 + 0.23 * (p * 211.).sin()) * knocks
        }
        30 => {
            let bearing = p * 186. + 0.023 * (p * 11.).sin();
            (bearing.sin() * 0.24
                + (bearing * 2.).sin() * 0.135
                + (p * 565.).sin() * 0.052
                + 0.023 * (p * 739.).sin())
                * (0.95 + 0.05 * (p * 8.).cos())
        }
        31..=35 => (low - bass) * 1.44 + mid * 0.48 + (white - mid) * 0.111,
        _ => {
            let crack = if seed > 4275000000 { white * 0.62 } else { 0. };
            (mid - low) * 0.35 + (p * 643. + 0.24 * (p * 17.).sin()).sin() * 0.062 + crack
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Ears {
    pub eye: Vec3,
    pub right: Vec3,
    pub forward: Vec3,
}
impl Ears {
    pub fn from_view(eye: Vec3, aim: Vec3) -> Self {
        let forward = (aim - eye).normalize_or_zero();
        Self {
            eye,
            forward,
            right: forward.cross(Vec3::Y).normalize_or_zero(),
        }
    }
    pub fn traffic(self, car: &Car, d: Driver) -> (f32, f32, f32) {
        let delta = d.pos() - self.eye;
        let dir = delta.normalize_or_zero();
        let pan = self.right.dot(dir).clamp(-0.96, 0.96);
        // Keep Doppler tied to vehicle motion, not camera orbit/zoom.
        let closing = (car.vel - d.velocity()).dot((d.pos() - car.pos).normalize_or_zero());
        let pitch = 338. / (338. - closing.clamp(-90., 90.));
        let gain = (d.speed / 12.).clamp(0., 1.) / (1. + delta.length_squared() * 0.025);
        (gain * (0.85 + 0.15 * self.forward.dot(dir)), pan, pitch)
    }
}

#[derive(Clone, Copy, Default)]
struct ContactMix {
    powder: f32,
    water: f32,
    ice: f32,
    shock: f32,
}
fn contact(w: &Wheel, speed: f32) -> ContactMix {
    let Some(s) = w.surface else {
        return ContactMix::default();
    };
    let load = (w.normal / 4439.).clamp(0., 1.45).sqrt();
    let rolling = (speed / 10.).clamp(0., 1.).sqrt() * load;
    let snow = matches!(s, Surface::Packed | Surface::Snow);
    let skid = w.slip.clamp(0., 1.);
    ContactMix {
        powder: if snow {
            rolling * (0.33 + 6.6 * w.powder + skid * 0.36)
        } else {
            0.
        },
        water: if s == Surface::Wet {
            rolling * (0.21 + 0.72 * (speed / 39.).min(1.))
        } else {
            0.
        },
        ice: if s == Surface::Ice {
            rolling * (0.16 + 0.84 * skid)
        } else {
            0.
        },
        shock: ((w.compression_speed.abs() - 0.115) * 2.1).clamp(0., 1.) * load,
    }
}
pub(super) struct Detail {
    layers: Vec<StaticSoundHandle>,
    radius: f32,
}
impl Detail {
    pub fn new<B: kira::backend::Backend>(
        manager: &mut AudioManager<B>,
        radius: f32,
    ) -> anyhow::Result<Self> {
        let mut layers = Vec::new();
        for id in 18..=36 {
            layers.push(manager.play(source(id, 0.).loop_region(..).volume(-100.))?);
        }
        Ok(Self { layers, radius })
    }
    pub fn mix(
        &mut self,
        car: &Car,
        weather: Weather,
        profile: AudioProfile,
        levels: [f32; 3],
        ears: Ears,
        t: Tween,
    ) {
        let [vehicle, ambient, cabin] = levels;
        let speed = car.speed().abs();
        let fast = (speed / 56.).min(1.3);
        let mut shock = 0_f32;
        let mut bias = 0.;
        let mut ice = 0_f32;
        let mut rpm = 0_f32;
        let mut set = |id: usize, gain: f32, pitch: f32, pan: f32| {
            let h = &mut self.layers[id - 18];
            h.set_volume(db(gain), t);
            h.set_playback_rate(pitch as f64, t);
            h.set_panning(pan.clamp(-0.96, 0.96), t);
        };
        let right = ears.right.dot(car.rot() * Vec3::X);
        for (i, w) in car.wheels.iter().enumerate() {
            let wheel_speed = (w.omega.abs() * self.radius).min(89.);
            rpm += 0.25 * wheel_speed;
            let audio = contact(w, speed.max(wheel_speed * 0.78));
            let x = if i % 2 == 0 { -1. } else { 1. };
            let pan = x * right * if i < 2 { 0.64 } else { 0.43 };
            let pitch = 0.69 + 0.019 * wheel_speed + 0.013 * i as f32;
            let gain = profile.tire_gain * vehicle * cabin.sqrt();
            set(18 + i, gain * 0.41 * audio.powder, pitch, pan);
            set(22 + i, gain * 0.22 * audio.water, pitch * 0.84, pan);
            ice = ice.max(audio.ice);
            if audio.shock > shock {
                shock = audio.shock;
                bias = pan;
            }
        }
        let wind = (fast * fast * 0.44 + weather.wind * 0.021) * ambient * cabin;
        let cross = (weather.wind * right * 0.06 + car.yaw_rate * 0.2).clamp(-0.43, 0.43);
        set(26, wind * (1. + cross), 0.73 + fast * 0.63, -0.86);
        set(27, wind * (1. - cross), 0.79 + fast * 0.58, 0.86);
        let bump = vehicle * profile.suspension_gain * shock;
        set(28, bump * 0.26, 0.77 + 0.4 * shock, bias);
        set(
            29,
            bump * if cabin < 0.99 { 0.33 } else { 0.028 },
            1.05 + fast * 0.22,
            -bias * 0.6,
        );
        let torque = (car.battery_kw.abs() / 150.).min(1.);
        set(
            30,
            vehicle * profile.motor_gain * torque * 0.225,
            0.39 + rpm * 0.065,
            0.,
        );
        set(36, vehicle * cabin * ice * 0.53, 0.65 + fast * 0.51, 0.);
    }
    pub fn rush(&mut self, index: usize, gain: f32, pan: f32, pitch: f32, t: Tween) {
        let h = &mut self.layers[13 + index];
        h.set_volume(db(gain), t);
        h.set_panning(pan, t);
        h.set_playback_rate(pitch as f64, t);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tyres_mix_only_when_loaded() {
        let mut w = Wheel {
            surface: Some(Surface::Snow),
            powder: 0.077,
            normal: 4600.,
            ..Default::default()
        };
        assert!(contact(&w, 13.).powder > 0.6);
        assert_eq!(contact(&w, 0.).powder, 0.);
        w.surface = Some(Surface::Wet);
        assert_eq!(contact(&w, 13.).powder, 0.);
        assert!(contact(&w, 13.).water > 0.);
        w.normal = 0.;
        assert_eq!(contact(&w, 13.).water, 0.);
    }
    #[test]
    fn orbit_reverses_stereo_but_not_doppler() {
        let c = Car::spawn(100.);
        let d = Driver::new(108., -1., 16.);
        let hear = |dir| Ears::from_view(c.pos, c.pos + dir).traffic(&c, d);
        let a = hear(Vec3::Z);
        let b = hear(Vec3::NEG_Z);
        assert!(a.1 * b.1 < 0. && a.2 == b.2);
    }
}
