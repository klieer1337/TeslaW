use bevy_ecs::prelude::*;
pub const PRESETS: [&str; 8] = [
    "Clear",
    "Overcast",
    "Light snow",
    "Heavy snow",
    "Blizzard",
    "Fog",
    "Night storm",
    "Rain",
];
#[derive(Clone, Copy, Debug, Resource)]
pub struct Weather {
    pub hour: f32,
    pub precip: f32,
    /// Liquid equivalent in mm/h per unit of visual precipitation.
    water_per_flux: f32,
    pub fog: f32,
    pub wind: f32,
    pub clouds: f32,
    pub temp: f32,
    pub cover: f32,
}
impl Weather {
    // Weather time also runs when the clock is locked for a drive.
    pub const HOURS_PER_SECOND: f32 = 0.018;

    /// Fresh snow on a level collection surface (mm per weather hour).
    /// The presets are calibrated at full intensity. Changing the slider
    /// scales the flux linearly, independently of existing road cover.
    pub fn snow_mm_per_hour(&self) -> f32 {
        let snow_fraction = (-self.temp * 1.6).clamp(0., 1.);
        let ratio = (6. + 0.75 * (-self.temp)).clamp(6., 15.);
        self.precip.max(0.) * self.water_per_flux * ratio * snow_fraction
    }

    pub fn new(preset: usize, hour: f32, amount: f32) -> Self {
        let (snow, fog, wind, clouds, temp, cover) = match preset {
            0 => (0., 0.003, 0.2, 0.08, -7., 0.),
            1 => (0., 0.006, 0.6, 0.97, -4., 0.13),
            2 => (0.35, 0.008, 0.7, 0.52, -5., 0.29),
            3 => (0.76, 0.014, 1.8, 0.85, -8., 0.56),
            4 | 6 => (1., 0.029, 5.6, 1., -12., 0.94),
            5 => (0., 0.039, 0.3, 1., -1., 0.21),
            _ => (0.67, 0.012, 1.9, 0.96, 2., 0.0),
        };
        Self {
            hour,
            precip: snow * amount,
            water_per_flux: match preset {
                2 => 0.60 / 0.35,
                3 => 2.8 / 0.76,
                4 | 6 => 3.6,
                _ => 2.8,
            },
            fog,
            wind,
            clouds,
            temp,
            cover,
        }
    }
    pub fn advance(&mut self, dt: f32, target: Self) {
        self.hour = (self.hour + dt * Self::HOURS_PER_SECOND).rem_euclid(24.);
        let k = 1. - (-dt * 0.16).exp();
        self.precip += (target.precip - self.precip) * k;
        self.water_per_flux += (target.water_per_flux - self.water_per_flux) * k;
        self.fog += (target.fog - self.fog) * k;
        self.wind += (target.wind - self.wind) * k;
        self.clouds += (target.clouds - self.clouds) * k;
        self.temp += (target.temp - self.temp) * k;
        self.cover += (target.cover - self.cover) * dt * 0.024;
    }
    pub fn day(&self) -> f32 {
        (((self.hour - 6.) * std::f32::consts::PI / 12.).sin() * 2.2 + 0.28).clamp(0., 1.)
    }
}
