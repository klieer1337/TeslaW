//! Both blades share a motor. A change of speed takes effect at the next
//! park so neither the linkage nor the cleared area jumps during a stroke.
use crate::Weather;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WiperMode {
    #[default]
    Auto,
    Intermittent,
    Frequent,
    Slow,
    Fast,
    Off,
}
impl WiperMode {
    pub fn next_mode(self) -> Self {
        match self {
            Self::Auto => Self::Intermittent,
            Self::Intermittent => Self::Frequent,
            Self::Frequent => Self::Slow,
            Self::Slow => Self::Fast,
            Self::Fast => Self::Off,
            Self::Off => Self::Auto,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "AUTO",
            Self::Intermittent => "I",
            Self::Frequent => "II",
            Self::Slow => "III",
            Self::Fast => "IIII",
            Self::Off => "OFF",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Wipers {
    mode: WiperMode,
    indicator: f32,
    elapsed: f32,
    duration: f32,
    since_park: f32,
    last_duration: f32,
    // Integrated snowfall per stroke. Elapsed time alone causes the
    // wiped area to ice over again when it has stopped snowing.
    snow_since_park: f32,
    stroke_snow: f32,
    last_snow: f32,
}
impl Default for Wipers {
    fn default() -> Self {
        Self {
            mode: WiperMode::Auto,
            indicator: 0.,
            elapsed: 0.,
            duration: 0.,
            since_park: 15.,
            last_duration: 1.,
            snow_since_park: 15.,
            stroke_snow: 0.,
            last_snow: 0.,
        }
    }
}

impl Wipers {
    pub fn mode(self) -> WiperMode {
        self.mode
    }
    pub fn cycle(&mut self) {
        self.select(self.mode.next_mode());
    }
    pub fn select(&mut self, mode: WiperMode) {
        self.mode = mode;
        self.indicator = 2.2;
    }
    pub fn indicator(self) -> f32 {
        self.indicator
    }
    pub fn moving(self) -> bool {
        self.duration > 0.
    }
    pub fn position(self) -> f32 {
        if self.moving() {
            0.5 - 0.5 * (TAU * self.elapsed / self.duration).cos()
        } else {
            0.
        }
    }
    pub fn clock(self) -> [f32; 4] {
        [
            self.elapsed,
            self.duration,
            self.since_park,
            self.last_duration,
        ]
    }
    pub fn exposure(self) -> [f32; 4] {
        [self.snow_since_park, self.stroke_snow, self.last_snow, 0.]
    }
    pub fn sound(self) -> (f32, f32) {
        if !self.moving() {
            return (0., 1.);
        }
        let phase = self.elapsed / self.duration * TAU;
        let speed = phase.sin().abs();
        let rubber = 0.76 * speed + 0.32 * (-50. * speed * speed).exp();
        (rubber, 0.64 + 0.46 * speed + 0.24 / self.duration)
    }
    fn cycle_times(self, w: Weather, speed: f32) -> Option<(f32, f32)> {
        match self.mode {
            WiperMode::Off => None,
            WiperMode::Intermittent => Some((1.56, 4.6)),
            WiperMode::Frequent => Some((1.56, 1.8)),
            WiperMode::Slow => Some((1.56, 0.)),
            WiperMode::Fast => Some((0.91, 0.)),
            WiperMode::Auto if w.precip < 0.035 => None,
            WiperMode::Auto => {
                let amount = (w.precip * (0.91 + 0.009 * speed.abs().min(55.))).min(1.);
                let delay = if w.temp > 0. { 2.4 } else { 5.8 };
                Some((1.66 - 0.68 * amount, delay * (1. - amount).powi(2)))
            }
        }
    }
    pub fn advance(&mut self, dt: f32, w: Weather, speed: f32) {
        if !dt.is_finite() || dt <= 0. {
            return;
        }
        let mut left = dt.min(0.25);
        let snowfall =
            (w.precip * (0.93 + 0.012 * speed.abs())).clamp(0., 1.) * (-w.temp * 1.6).clamp(0., 1.);
        self.indicator = (self.indicator - left).max(0.);
        while left > 0. {
            if !self.moving() {
                let Some((period, delay)) = self.cycle_times(w, speed) else {
                    self.since_park = (self.since_park + left).min(15.);
                    self.snow_since_park = (self.snow_since_park + left * snowfall).min(15.);
                    return;
                };
                let wait = left.min((delay - self.since_park).max(0.));
                self.since_park += wait;
                self.snow_since_park = (self.snow_since_park + wait * snowfall).min(15.);
                left -= wait;
                if left <= 0. {
                    return;
                }
                self.duration = period;
            }
            let step = left.min(self.duration - self.elapsed);
            self.elapsed += step;
            self.stroke_snow += step * snowfall;
            self.snow_since_park = (self.snow_since_park + step * snowfall).min(15.);
            self.since_park = (self.since_park + step).min(15.);
            left -= step;
            if self.elapsed >= self.duration {
                self.since_park = 0.;
                self.last_duration = self.duration;
                self.snow_since_park = 0.;
                self.last_snow = self.stroke_snow;
                self.stroke_snow = 0.;
                self.duration = 0.;
                self.elapsed = 0.;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleared_snow_cannot_reappear_during_a_dry_spell() {
        let mut w = Wipers::default();
        for _ in 0..80 {
            w.advance(0.02, Weather::new(4, 14., 1.), 0.);
        }
        for _ in 0..90 {
            w.advance(0.02, Weather::new(0, 14., 1.), 0.);
        }
        let before = w.exposure();
        assert!(!w.moving() && before[0] == 0. && before[2] > 0.);
        for _ in 0..1200 {
            w.advance(0.02, Weather::new(0, 14., 1.), 0.);
        }
        assert_eq!(before, w.exposure());
    }
    #[test]
    fn switch_off_finishes_the_current_stroke_and_parks() {
        let snow = Weather::new(4, 16., 1.);
        let mut m = Wipers::default();
        m.advance(0.21, snow, 0.);
        let v = m.position();
        for _ in 0..5 {
            m.cycle();
        }
        assert_eq!(m.mode(), WiperMode::Off);
        assert!(v > 0. && v == m.position());
        for _ in 0..240 {
            m.advance(1. / 60., snow, 0.);
        }
        assert!(!m.moving() && m.position() == 0. && m.sound().0 == 0.);
    }
    #[test]
    fn automatic_linkage_is_frame_rate_independent() {
        let mut poses = vec![];
        for hz in [30, 60, 144, 240] {
            let mut m = Wipers::default();
            m.advance(0.2, Weather::new(0, 12., 1.), 28.);
            assert!(!m.moving());
            for _ in 0..hz * 7 {
                m.advance(1. / hz as f32, Weather::new(7, 12., 1.), 23.);
            }
            poses.push(m.position());
        }
        assert!(poses[0] > 0.);
        assert!(poses.iter().all(|v| (*v - poses[0]).abs() < 0.0001));
    }
    #[test]
    fn manual_speed_does_not_change_the_current_motor_phase() {
        let w = Weather::new(0, 12., 1.);
        let mut m = Wipers::default();
        for _ in 0..3 {
            m.cycle();
        }
        m.advance(0.2, w, 22.);
        let clock = m.clock();
        m.cycle();
        assert_eq!(clock, m.clock());
        for _ in 0..7 {
            m.advance(0.2, w, 22.);
        }
        let [elapsed, period, _, prev] = m.clock();
        assert!((period - 0.91).abs() < 0.0001 && (elapsed - 0.04).abs() < 0.0001);
        assert_eq!(prev, clock[1]);
    }
    #[test]
    fn four_manual_speeds_have_distinct_cadences() {
        let mut mode = WiperMode::Auto;
        let mut previous = 0;
        for text in ["I", "II", "III", "IIII"] {
            mode = mode.next_mode();
            assert_eq!(mode.label(), text);
            let mut m = Wipers {
                mode,
                ..Default::default()
            };
            let mut count = 0;
            let mut last = 0.;
            for _ in 0..1200 {
                m.advance(1. / 60., Weather::new(0, 12., 1.), 0.);
                let new = m.position();
                if last < 0.5 && new >= 0.5 {
                    count += 1;
                }
                last = new;
            }
            assert!(count > previous);
            previous = count;
        }
        assert_eq!(mode.next_mode(), WiperMode::Off);
        assert_eq!(WiperMode::Off.next_mode(), WiperMode::Auto);
    }
    #[test]
    fn heavier_precipitation_shortens_the_rest() {
        let mut m = Wipers::default();
        let w = Weather::new(2, 12., 1.);
        for _ in 0..110 {
            m.advance(1. / 60., w, 4.);
        }
        assert!(!m.moving());
        m.advance(1. / 60., Weather::new(4, 12., 1.), 35.);
        assert!(m.moving());
    }
}
