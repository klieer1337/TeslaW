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
    pub fog: f32,
    pub wind: f32,
    pub clouds: f32,
    pub temp: f32,
    pub cover: f32,
}
impl Weather {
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
            fog,
            wind,
            clouds,
            temp,
            cover,
        }
    }
    pub fn advance(&mut self, dt: f32, target: Self) {
        self.hour = (self.hour + dt * 0.018).rem_euclid(24.);
        let k = 1. - (-dt * 0.16).exp();
        self.precip += (target.precip - self.precip) * k;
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
