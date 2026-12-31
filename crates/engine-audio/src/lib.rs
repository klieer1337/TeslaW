mod detail;
#[cfg(test)]
mod preview;
use engine_core::{AudioProfile, Car, Definition, Driver, Weather, road::Surface};
use kira::{
    AudioManager, DefaultBackend, Frame, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
};
use std::{f32::consts::TAU, time::Duration};
const RATE: u32 = 24000;
fn source(id: usize, hz: f32) -> StaticSoundData {
    let mut seed = 31529 + id as u32 * 132;
    let (mut bass, mut mid, mut low) = (0., 0., 0.);
    let count = match id {
        8 => 1800,
        9 | 15 => RATE * 3 / 4,
        _ => RATE * 3,
    };
    let frames = (0..count)
        .map(|i| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let n = seed as f32 / 2147483648. - 1.;
            let t = i as f32 / RATE as f32;
            bass += 0.012 * (n - bass);
            mid += 0.32 * (n - mid);
            low += 0.065 * (n - low);
            let theta = t * TAU;
            let x = match id {
                0 => {
                    (theta * hz).sin() * 0.16
                        + (theta * hz * 2.).sin() * 0.042
                        + (theta * hz * 4.).sin() * 0.012
                }
                1 => low * 1.6 + mid * 0.44,
                2 => bass * 3.1 + (mid - low) * 0.073,
                3 => (mid - low) * 0.43 + (n - mid) * 0.12,
                4 => (theta * 860.).sin() * 0.079 + (n - mid) * 0.28,
                5 => bass * 4.5 + low * 1.2,
                6 => {
                    (theta * hz * 1.27).sin() * 0.13
                        + (theta * hz * 2.54).sin() * 0.036
                        + low * 0.18
                }
                9 => {
                    (bass * 3.1 + low * 1.6 + (theta * (85. - t * 62.)).sin() * 0.35)
                        * (-t * 14.).exp()
                        + (n - mid) * 0.43 * (-t * 52.).exp()
                        + (0.32 * mid + 0.12 * (theta * 178.).sin() + 0.06 * (theta * 357.).sin())
                            * (-t * 8.).exp()
                }
                // Delayed, increasingly sparse rattles of loose trim and glass.
                15 => {
                    let burst = ((theta * 16.).sin() + (theta * 23.).cos() - 0.45).max(0.);
                    let glass = (theta * 2347.).sin() * 0.16 + (theta * 3773.).sin() * 0.11;
                    ((n - low) * 0.63 + glass) * burst * (t * 45.).min(1.) * (-t * 5.2).exp()
                }
                16 => {
                    let rasp = (mid - low) * 0.72 + (n - mid) * 0.19;
                    let squeal = (theta * 771. + 2.4 * (theta * 9.).sin()).sin() * 0.082;
                    (rasp + squeal)
                        * (0.58 + 0.38 * (theta * 7.).sin() + 0.22 * (theta * 19.).cos())
                }
                17 => {
                    // Soft rubber friction with a low geared motor underneath.
                    (low - bass) * 0.82
                        + (mid - low) * 0.12
                        + 0.034 * (theta * 138.).sin()
                        + 0.013 * (theta * 276. + 0.19 * n).sin()
                }
                18.. => detail::detail(id, i, seed, [n, low, mid, bass]),
                10.. => {
                    low * 1.35 + mid * 0.36 + (theta * (66. + (id - 10) as f32 * 6.)).sin() * 0.048
                }
                7 => bass * 2.9 + low * 0.61,
                _ => (mid + (theta * 1320.).sin() * 0.36) * (-t * 109.).exp(),
            };
            let env = if id == 8 {
                1.
            } else {
                (i.min(count - i) as f32 / 120.).min(1.)
            };
            Frame::from_mono(x.clamp(-1., 1.) * env)
        })
        .collect();
    StaticSoundData {
        frames,
        sample_rate: RATE,
        settings: Default::default(),
        slice: None,
    }
}
pub struct Audio<B: kira::backend::Backend = DefaultBackend> {
    detail: detail::Detail,
    ears: detail::Ears,
    manager: AudioManager<B>,
    layers: Vec<StaticSoundHandle>,
    click: StaticSoundData,
    impact: StaticSoundData,
    previous_impact: u32,
    fragments: StaticSoundData,
    scrape: StaticSoundHandle,
    wiper: StaticSoundHandle,
    profile: AudioProfile,
    traffic: Vec<StaticSoundHandle>,
}
fn db(v: f32) -> f32 {
    20. * v.clamp(0.00001, 1.).log10()
}
#[cfg(test)]
fn pass_by(car: &Car, d: Driver) -> (f32, f32, f32) {
    detail::Ears::from_view(car.pos, car.pos + car.rot() * glam::Vec3::NEG_Z).traffic(car, d)
}

impl Audio {
    pub fn new(def: &Definition) -> anyhow::Result<Self> {
        Self::prepare(
            def,
            AudioManager::<DefaultBackend>::new(Default::default())?,
        )
    }
}
impl<B: kira::backend::Backend> Audio<B> {
    fn prepare(def: &Definition, mut manager: AudioManager<B>) -> anyhow::Result<Self> {
        let hz = def.motor_hz;
        let mut layers = Vec::new();
        for i in 0..8 {
            layers.push(manager.play(source(i, hz).loop_region(..).volume(-100.))?);
        }
        let mut traffic = Vec::with_capacity(5);
        for id in 10..15 {
            traffic.push(manager.play(source(id, hz).loop_region(..).volume(-100.))?);
        }
        let wiper = manager.play(source(17, hz).loop_region(..).volume(-100.))?;
        let scrape = manager.play(source(16, hz).loop_region(..).volume(-100.))?;
        Ok(Self {
            detail: detail::Detail::new(&mut manager, def.radius)?,
            ears: Default::default(),
            manager,
            traffic,
            previous_impact: 0,
            impact: source(9, hz),
            fragments: source(15, hz),
            scrape,
            wiper,
            profile: def.audio,
            layers,
            click: source(8, hz),
        })
    }
    pub fn click(&mut self, vol: [u8; 4]) {
        let _ = self.manager.play(
            self.click
                .volume(db(vol[0] as f32 * vol[3] as f32 * 0.00004)),
        );
    }
    pub fn relay(&mut self, vol: [u8; 4], on: bool, inside: bool) {
        let level = vol[0] as f32 * vol[1] as f32 * if inside { 0.000024 } else { 0.000007 };
        let _ = self.manager.play(
            self.click
                .playback_rate(if on { 0.69 } else { 0.49 })
                .volume(db(level)),
        );
    }
    pub fn wipers(
        &mut self,
        wipers: engine_core::Wipers,
        volume: [u8; 4],
        active: bool,
        inside: bool,
    ) {
        let tween = Tween {
            duration: Duration::from_millis(32),
            ..Default::default()
        };
        let (gain, pitch) = wipers.sound();
        let mix = if !active {
            0.
        } else if inside {
            0.30
        } else {
            0.045
        };
        let level = volume[0] as f32 * volume[1] as f32 * 0.0001;
        self.wiper.set_volume(db(level * gain * mix), tween);
        self.wiper.set_playback_rate(pitch as f64, tween);
        self.wiper
            .set_panning(0.27 - 0.48 * wipers.position(), tween);
    }
    pub fn listener(&mut self, eye: glam::Vec3, aim: glam::Vec3) {
        self.ears = detail::Ears::from_view(eye, aim);
    }
    pub fn update(
        &mut self,
        car: &Car,
        w: Weather,
        traffic: &[Driver],
        volume: [u8; 4],
        drive: bool,
        inside: bool,
    ) {
        let t = Tween {
            duration: Duration::from_millis(55),
            ..Default::default()
        };
        let [master, vehicle, ambient, _] = volume.map(|x| x as f32 / 100.);
        let profile = self.profile;
        let cabin = if inside {
            profile.cabin_transmission
        } else {
            1.
        };
        let speed = if drive { car.speed().abs() } else { 0. };
        let k = (speed / 27.).min(1.2);
        let level = if drive { master } else { 0. };
        self.detail.mix(
            car,
            w,
            profile,
            [level * vehicle, level * ambient, cabin],
            self.ears,
            t,
        );
        let quick = Tween {
            duration: Duration::from_millis(19),
            ..Default::default()
        };
        for (i, handle) in self.traffic.iter_mut().enumerate() {
            if let Some(&d) = traffic.get(i).filter(|_| drive) {
                let (gain, pan, doppler) = self.ears.traffic(car, d);
                let relative = ((car.vel - d.velocity()).length() / 47.).min(1.35);
                let whoosh = master * ambient * cabin * gain * relative * (0.62 + 0.29 * w.precip);
                self.detail
                    .rush(i, whoosh, pan, doppler * (0.7 + 0.45 * relative), quick);
                handle.set_volume(db(master * ambient * gain * 0.67 * cabin.sqrt()), quick);
                handle.set_playback_rate(((0.64 + d.speed * 0.021) * doppler) as f64, t);
                handle.set_panning(pan, quick);
            } else {
                self.detail.rush(i, 0., 0., 1., t);
                handle.set_volume(-100., t);
            }
        }
        let hit = car.hit;
        if drive && hit.serial != self.previous_impact && hit.strength > 0. {
            let gain = (hit.strength * 0.095).min(0.94);
            let pan = hit.local.x.clamp(-0.88, 0.88);
            let pitch = if hit.rail { 1.19 } else { 1.04 } - 0.24 * gain;
            let _ = self.manager.play(
                self.impact
                    .volume(db(master * vehicle * gain))
                    .panning(pan)
                    .playback_rate(pitch as f64),
            );
            if hit.strength > 4.5 {
                let debris = ((hit.strength - 4.5) * 0.058).min(0.50);
                let _ = self.manager.play(
                    self.fragments
                        .volume(db(master * vehicle * cabin * debris))
                        .panning(pan)
                        .playback_rate((pitch + 0.14) as f64),
                );
            }
        }
        self.previous_impact = hit.serial;
        let grind = if drive { car.scrape } else { 0. };
        self.scrape
            .set_volume(db(master * vehicle * cabin * grind * 0.68), t);
        self.scrape.set_playback_rate((0.71 + 0.53 * k) as f64, t);
        let side = (car.rot().conjugate() * (car.scrape_point - car.pos))
            .x
            .clamp(-0.88, 0.88);
        self.scrape.set_panning(side, t);
        let regen = if drive {
            (-car.battery_kw / 42.).clamp(0., 1.)
        } else {
            0.
        };
        let load = (car.battery_kw / 130.).clamp(0., 1.);
        let loose = matches!(car.surface, Some(Surface::Packed | Surface::Snow));
        let rumble = (car.vel.y.abs() * 0.25 + car.impact * 0.24).min(1.) * drive as u8 as f32;
        let layers = [
            (
                vehicle
                    * profile.motor_gain
                    * (0.08 + 0.11 * car.power + 0.21 * load)
                    * (speed * 0.45).min(1.),
                0.22 + speed * 0.093,
            ),
            (
                vehicle * profile.tire_gain * k * if loose { 0.24 } else { 0.42 } * cabin,
                0.64 + k,
            ),
            (
                ambient * (0.08 + 0.023 * w.wind + 0.29 * k * k) * cabin,
                0.8 + k * 0.48,
            ),
            (
                ambient * (w.precip * 0.16 + if loose { k * 0.19 } else { k * 0.09 }) * cabin,
                1. + k,
            ),
            (
                vehicle
                    * k
                    * (car.cabin.pedals().y * 0.24 + car.slip() * if loose { 0.18 } else { 0.48 })
                    * cabin.sqrt(),
                0.73 + k * 0.5,
            ),
            (vehicle * profile.suspension_gain * rumble, 0.65 + k * 0.35),
            (
                vehicle * profile.regeneration_gain * regen * 0.41,
                0.28 + speed * 0.074,
            ),
            (
                vehicle * k * if inside { 0.53 } else { 0.04 },
                0.86 + k * 0.36,
            ),
        ];
        for (i, (level, pitch)) in layers.iter().enumerate() {
            let handle = &mut self.layers[i];
            handle.set_volume(db(master * level), t);
            handle.set_playback_rate(*pitch as f64, t);
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn approach_and_recession_have_different_pitch() {
        let mut car = super::Car::spawn(100.);
        car.vel.z = -16.;
        let (gain, pan, approach) = super::pass_by(&car, super::Driver::new(109., -1., 16.));
        let (_, _, recede) = super::pass_by(&car, super::Driver::new(91., -1., 16.));
        let (far, _, _) = super::pass_by(&car, super::Driver::new(180., -1., 16.));
        assert!(approach > 1. && recede < 1. && pan < 0. && gain > far);
        let stopped = super::Driver::new(102., -1., 0.);
        assert_eq!(super::pass_by(&car, stopped).0, 0.);
    }
    #[test]
    fn sources_are_finite_and_audible() {
        for i in 0..37 {
            let s = super::source(i, 310.);
            assert!(
                s.frames
                    .iter()
                    .all(|f| f.left.is_finite() && f.left.abs() <= 1.)
            );
            assert!(s.frames.iter().any(|f| f.left.abs() > 0.05));
        }
    }
}
