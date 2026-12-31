//! Driver-operated switches, light sensor and the inner surface of the glass.
//! All timers run on simulation time. A photo or a pause freezes the relay too.
use engine_core::{Car, Driver, Weather, road};
use engine_renderer::Optics;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Beam {
    Off,
    Auto,
    Low,
    High,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Signal {
    #[default]
    Off,
    Left,
    Right,
    Hazard,
}

const PERIOD: f32 = 0.72;

pub struct Night {
    pub mode: Beam,
    pub lit: bool,
    pub signal: Signal,
    pub heating: bool,
    pub dome_on: bool,
    pub optics: Optics,
    clear: f32,
    raised: bool,
    flash_time: f32,
    start_offset: f32,
    turned: bool,
    damp: f32,
    pub feedback: f32,
}

impl Night {
    pub fn new(auto: bool, w: Weather) -> Self {
        Self {
            mode: if auto { Beam::Auto } else { Beam::Low },
            lit: !auto || needs_light(w, false),
            clear: 0.,
            raised: false,
            signal: Signal::Off,
            flash_time: 0.,
            start_offset: 0.,
            turned: false,
            heating: false,
            dome_on: false,
            feedback: 0.,
            damp: 0.12 * w.precip,
            optics: Optics::default(),
        }
    }

    pub fn set_mode(&mut self, mode: Beam, w: Weather) {
        self.mode = mode;
        self.lit = match mode {
            Beam::Off => false,
            Beam::Auto => needs_light(w, false),
            _ => true,
        };
        self.clear = 0.;
        self.raised = mode == Beam::High;
        self.feedback = 2.2;
        if !self.lit {
            self.optics.high = 0.;
        }
    }

    pub fn power(&mut self, auto: bool, w: Weather) {
        let next = if self.lit {
            Beam::Off
        } else if auto && self.mode == Beam::Off && needs_light(w, false) {
            Beam::Auto
        } else {
            Beam::Low
        };
        self.set_mode(next, w);
    }

    pub fn cycle(&mut self, auto: bool, w: Weather) {
        self.set_mode(
            match self.mode {
                Beam::High => Beam::Low,
                Beam::Low if auto => Beam::Auto,
                _ => Beam::High,
            },
            w,
        );
    }

    pub fn indicate(&mut self, next: Signal, car: &Car) {
        self.signal = if next == self.signal {
            Signal::Off
        } else {
            next
        };
        self.start_offset = road::offset(car.pos) * car.road_direction();
        self.turned = false;
        self.flash_time = 0.;
        self.flash();
    }

    fn flash(&mut self) {
        let lit = self.flash_time < PERIOD * 0.49;
        self.optics.blink = [
            lit && matches!(self.signal, Signal::Left | Signal::Hazard),
            lit && matches!(self.signal, Signal::Right | Signal::Hazard),
        ];
    }

    fn relay(&mut self, dt: f32, car: &Car) {
        if self.signal == Signal::Off {
            return;
        }
        self.flash_time = (self.flash_time + dt).rem_euclid(PERIOD);
        if self.signal != Signal::Hazard {
            let sign = if self.signal == Signal::Left { -1. } else { 1. };
            let across = sign * (road::offset(car.pos) * car.road_direction() - self.start_offset);
            let lock = car.steering_input() * sign;
            self.turned |= car.speed() > 1. && (lock > 0.135 || across > 1.8);
            if self.turned && lock.abs() < 0.045 && (across > 2.7 || car.speed() < 10.) {
                self.signal = Signal::Off;
            }
        }
        self.flash();
    }

    fn climate(&mut self, dt: f32, w: Weather, speed: f32) {
        let cold = ((6. - w.temp) / 16.).clamp(0., 1.);
        let humidity = (0.12 + 0.54 * w.precip + 8. * w.fog).min(1.);
        let vent = (speed.abs() / 45.).min(1.);
        let heat = &mut self.optics.heat;
        let target = if self.heating { 1. } else { 0. };
        *heat += (target - *heat) * (1. - (-dt * if self.heating { 0.82 } else { 0.15 }).exp());
        let target = humidity * (0.39 + 0.61 * cold) * (1. - 0.42 * vent) * (1. - *heat);
        let rate = if target > self.damp {
            0.074
        } else {
            0.12 + 0.70 * *heat
        };
        self.damp += (target - self.damp) * (1. - (-dt * rate).exp());
        self.optics.mist = self.damp.clamp(0., 1.);
    }

    pub fn update(&mut self, dt: f32, w: Weather, car: &Car, traffic: &[Driver]) {
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        self.feedback = (self.feedback - dt).max(0.);
        self.climate(dt, w, car.speed());
        self.relay(dt, car);
        let turn = match self.signal {
            Signal::Left => -1.,
            Signal::Right => 1.,
            _ => 0.,
        };
        self.optics.lever += (turn - self.optics.lever) * (1. - (-dt * 24.).exp());
        self.optics.dome +=
            (self.dome_on as u8 as f32 - self.optics.dome) * (1. - (-dt * 8.).exp());
        if self.mode == Beam::Auto {
            self.lit = needs_light(w, self.lit);
            let clear = w.day() < 0.32
                && w.fog < 0.013
                && w.precip < 0.58
                && car.speed() > if self.raised { 7. } else { 11. }
                && !dazzle_risk(car, traffic);
            // Dip immediately, wait out short gaps in a convoy before restoring.
            self.clear = if clear { (self.clear + dt).min(2.) } else { 0. };
            self.raised = self.clear >= 1.15;
        }
        let target = if self.raised && self.lit { 1. } else { 0. };
        let rate = if self.raised { 6.5 } else { 32. };
        self.optics.high += (target - self.optics.high) * (1. - (-rate * dt).exp());
    }
}

fn needs_light(w: Weather, was_on: bool) -> bool {
    w.day() < if was_on { 0.66 } else { 0.50 }
        || w.fog > 0.011
        || w.precip > 0.09
        || w.clouds > 0.93
}

fn dazzle_risk(car: &Car, traffic: &[Driver]) -> bool {
    let dir = car.road_direction();
    let station = -car.pos.z;
    let forward = car.rot() * glam::Vec3::NEG_Z;
    traffic.iter().any(|d| {
        let distance = (d.s - station) * dir;
        let relative = d.pos() - car.pos;
        let along = forward.dot(relative);
        let range = if d.dir * dir < 0. { 125. } else { 76. };
        distance < range
            && along > 0.
            && along < range
            && relative.dot(forward.cross(glam::Vec3::Y)).abs() < 10. + 0.23 * along
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn step(n: &mut Night, c: &Car, w: Weather, seconds: f32, traffic: &[Driver]) {
        for _ in 0..(seconds * 60.).round() as usize {
            n.update(1. / 60., w, c, traffic);
        }
    }
    #[test]
    fn auto_dips_in_both_directions_and_ignores_trailing_cars() {
        let w = Weather::new(0, 23., 1.);
        for dir in [1., -1.] {
            let mut car = Car::spawn(8300.);
            if dir < 0. {
                car.yaw += std::f32::consts::PI;
            }
            car.vel = car.rot() * glam::Vec3::NEG_Z * 26.;
            let mut n = Night::new(true, w);
            step(
                &mut n,
                &car,
                w,
                2.,
                &[Driver::new(8300. - dir * 18., dir, 20.)],
            );
            assert!(n.optics.high > 0.99);
            for (lane, s) in [(-dir, 115.), (dir, 45.)] {
                step(
                    &mut n,
                    &car,
                    w,
                    0.12,
                    &[Driver::new(8300. + dir * s, lane, 15.)],
                );
                assert!(n.lit && n.optics.high < 0.04);
                step(&mut n, &car, w, 1., &[]);
                assert!(n.optics.high < 0.04);
                step(&mut n, &car, w, 1., &[]);
                assert!(n.optics.high > 0.99);
            }
            step(&mut n, &car, Weather::new(6, 23., 1.), 1., &[]);
            assert!(n.lit && n.optics.high < 0.01);
            step(&mut n, &car, Weather::new(0, 12., 1.), 1., &[]);
            assert!(!n.lit);
        }
    }
    #[test]
    fn lamps_cycle_and_manual_selection_is_stable() {
        let w = Weather::new(0, 23., 1.);
        let mut n = Night::new(true, w);
        n.power(true, w);
        assert!(!n.lit);
        n.power(true, w);
        assert_eq!(n.mode, Beam::Auto);
        n.cycle(true, w);
        step(&mut n, &Car::spawn(0.), w, 1., &[]);
        assert!(n.lit && n.optics.high > 0.99);
        n.cycle(true, w);
        assert_eq!(n.mode, Beam::Low);
        n.cycle(true, w);
        assert_eq!(n.mode, Beam::Auto);
        n.cycle(false, w);
        n.cycle(false, w);
        assert_eq!(n.mode, Beam::Low);
    }
    #[test]
    fn hazards_share_a_clock_and_turns_cancel_after_lane_change() {
        let w = Weather::new(6, 23., 1.);
        let mut c = Car::spawn(0.);
        let mut n = Night::new(true, w);
        n.indicate(Signal::Hazard, &c);
        assert_eq!(n.optics.blink, [true, true]);
        step(&mut n, &c, w, 0.4, &[]);
        assert_eq!(n.optics.blink, [false, false]);
        step(&mut n, &c, w, 0.4, &[]);
        assert_eq!(n.optics.blink, [true, true]);
        n.indicate(Signal::Right, &c);
        assert_eq!(n.optics.blink, [false, true]);
        c.vel = c.rot() * glam::Vec3::NEG_Z * 20.;
        c.pos = road::point(0., road::OUTER);
        n.update(0.016, w, &c, &[]);
        assert_eq!(n.signal, Signal::Off);
        assert_eq!(n.optics.blink, [false, false]);
    }
    #[test]
    fn wet_cold_glass_drives_condensation_and_heat_clears_it() {
        let w = Weather::new(6, 23., 1.);
        let mut n = Night::new(true, w);
        let c = Car::spawn(0.);
        step(&mut n, &c, w, 30., &[]);
        assert!(n.optics.mist > 0.70);
        n.heating = true;
        step(&mut n, &c, w, 7., &[]);
        assert!(n.optics.mist < 0.05 && n.optics.heat > 0.99);
        n.heating = false;
        step(&mut n, &c, w, 30., &[]);
        assert!(n.optics.mist > 0.65);
    }
}
