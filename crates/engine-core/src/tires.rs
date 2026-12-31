//! Combined slip, force saturation and one rotational degree of freedom per wheel.
use crate::{Wheel, road::Surface};

pub struct Contact {
    pub longitudinal: f32,
    pub lateral: f32,
    pub radius: f32,
    pub motor: f32,
    pub brake: f32,
    pub regeneration: f32,
    pub locked: bool,
    pub abs: bool,
    pub tc: bool,
    pub surface: Surface,
}
pub struct Reaction {
    pub traction: f32,
    pub lateral: f32,
    pub recovered_watts: f32,
    pub shaft_watts: f32,
}

impl Surface {
    pub(crate) fn cornering(self) -> f32 {
        self.properties().0 * 0.96
    }
    fn properties(self) -> (f32, f32, f32) {
        // Reference slopes per unit load, rolling coefficient, residual sliding grip.
        match self {
            Self::Asphalt => (13.8, 0.011, 0.84),
            Self::Wet => (11.3, 0.014, 0.78),
            Self::Packed => (6.2, 0.022, 0.78),
            Self::Snow => (3.7, 0.081, 0.88),
            Self::Ice => (2.9, 0.009, 0.62),
        }
    }
}

impl Wheel {
    pub(crate) fn grip_factor(&self, surface: Surface, speed: f32) -> f32 {
        let fast = (speed.abs() / 48.).min(1.);
        let compound = match (self.compound, surface) {
            (1, Surface::Packed | Surface::Snow) => 1.24,
            (1, Surface::Ice) => 1.29,
            (2, Surface::Packed | Surface::Snow) => 1.17,
            (2, Surface::Ice) => 1.67,
            (1, Surface::Asphalt) => 0.955,
            (2, Surface::Asphalt | Surface::Wet) => 0.91,
            _ => 1.,
        };
        let surface_factor = match surface {
            Surface::Snow | Surface::Packed => {
                1. - (self.powder * 2.15).min(0.24) * (0.5 + 0.5 * fast)
            }
            Surface::Ice => 1. - 0.085 * fast,
            Surface::Wet => 1. - 0.075 * self.film * ((speed.abs() - 34.) / 28.).clamp(0., 1.),
            Surface::Asphalt => 1.,
        };
        surface_factor * compound * (1. - self.alignment * 0.31) * (1. - self.damage.flat * 0.56)
    }

    pub(crate) fn resolve(&mut self, c: Contact, dt: f32) -> Reaction {
        let (slope, rolling, residual) = c.surface.properties();
        let vx = c.longitudinal;
        let vy = c.lateral;
        let denom = vx.abs().max(2.4);
        let radius = c.radius;
        let inertia = 1.82;
        let old = self.omega;
        let slip = (radius * old - vx) / denom;
        let demand = (vy / denom).atan();
        // Lateral force builds over contact travel. A short relaxation
        // length vanishes at crawl speeds and on airborne wheels.
        let snow = matches!(c.surface, Surface::Snow | Surface::Packed);
        let relax = if snow {
            0.12 + self.powder * 2.3
        } else if c.surface == Surface::Ice {
            0.105
        } else {
            0.
        };
        if self.normal <= 0. || vx.abs() < 2. || relax == 0. {
            self.lateral_slip = if self.normal > 0. { demand } else { 0. };
        } else {
            let response = 1. - (-vx.abs() * dt / relax).exp();
            self.lateral_slip += (demand - self.lateral_slip) * response;
        }
        let angle = self.lateral_slip;
        let load = self.normal;
        // A small loss of effective friction under load. Keep the circle bounded.
        let grip = self.grip_factor(c.surface, vx);
        let limit =
            load * c.surface.grip() * grip * (1. - 0.07 * (load / 4500. - 1.)).clamp(0.82, 1.05);
        self.traction_limit = limit;
        let cap = limit * radius;
        let angle_use = (angle.abs() * c.surface.cornering() / c.surface.grip()).min(0.93);
        let remaining = (1. - angle_use * angle_use).sqrt();
        let mut drive = c.motor;
        let mut brakes = c.brake + c.regeneration;
        let limit_torque = cap * 0.96 * remaining;
        self.traction_control = c.tc && drive.abs() > limit_torque;
        if self.traction_control {
            let relief = (1. - (slip * drive.signum() - 0.10).max(0.) * 4.8).max(0.);
            drive = limit_torque.copysign(drive) * relief;
        }
        self.abs_active = c.abs && !c.locked && brakes > limit_torque && vx.abs() > 1.4;
        if self.abs_active {
            let relief = (1. - (-slip * vx.signum() - 0.105).max(0.) * 7.5).max(0.);
            brakes = limit_torque * relief;
        }
        if c.locked {
            drive = 0.;
        }
        let free = old + drive * dt / inertia;
        let braked = free.signum() * (free.abs() - brakes * dt / inertia).max(0.);
        let rotating = if c.locked { 0. } else { braked };
        // Backward integration prevents the tyre spring exciting wheel hop at low speeds.
        let k = load * slope / denom;
        let raw_x = (rotating * radius - vx) * k / (1. + k * dt * radius * radius / inertia);
        let raw_y = -load * c.surface.cornering() * angle * grip;
        let raw = raw_x.hypot(raw_y);
        let peak = (c.surface.grip() / slope).max(0.045);
        let slide = ((slip.hypot(angle) - peak * 1.35) / (0.52 - peak)).clamp(0., 1.);
        let available = limit * (1. - slide * slide * (3. - 2. * slide) * (1. - residual));
        let saturated = (available / raw.max(0.0001)).min(1.);
        let fx = raw_x * saturated;
        let fy = raw_y * saturated;
        let reacted = rotating - fx * radius * dt / inertia;
        // Clamp across zero if the brake can also oppose the contact torque.
        let static_brake = brakes >= ((free * inertia / dt) - fx * radius).abs();
        self.omega = if c.locked || (braked == 0. && static_brake) {
            0.
        } else {
            reacted
        };
        self.angle = (self.angle + self.omega * dt).rem_euclid(std::f32::consts::TAU);
        self.slip = ((self.omega * radius - vx).hypot(vy) / denom).min(1.);
        let average = 0.5 * (self.omega + old);
        let regen = if c.locked || load <= 0. {
            0.
        } else {
            brakes.min(c.regeneration)
        };
        // Work expended compressing new snow and pushing a berm aside.
        let plough = if snow {
            self.powder * (0.21 + 0.14 * (vx.abs() / 24.).min(1.))
        } else {
            0.
        };
        Reaction {
            traction: fx
                - load
                    * (rolling + plough + self.alignment * 0.052 + self.damage.flat * 0.105)
                    * (vx * 3.).tanh(),
            lateral: fy,
            recovered_watts: regen * average.abs() * 0.79,
            shaft_watts: (drive * average).max(0.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn contact() -> Contact {
        Contact {
            longitudinal: 15.,
            lateral: 0.,
            radius: 0.36,
            motor: 0.,
            brake: 0.,
            regeneration: 0.,
            locked: false,
            abs: true,
            tc: true,
            surface: Surface::Ice,
        }
    }
    #[test]
    fn no_load_no_grip() {
        let mut w = Wheel::default();
        let f = w.resolve(
            Contact {
                motor: 250.,
                lateral: 4.,
                tc: false,
                ..contact()
            },
            crate::STEP,
        );
        assert!(w.omega > 0. && f.traction == 0. && f.lateral == 0. && f.recovered_watts == 0.);
    }
    #[test]
    fn anti_lock_recovers_speed_on_ice() {
        let mut w = Wheel {
            normal: 4400.,
            omega: 15. / 0.36,
            ..Default::default()
        };
        let mut locked = w;
        for _ in 0..96 {
            w.resolve(
                Contact {
                    brake: 1800.,
                    ..contact()
                },
                crate::STEP,
            );
            locked.resolve(
                Contact {
                    brake: 1800.,
                    abs: false,
                    ..contact()
                },
                crate::STEP,
            );
        }
        assert!(w.abs_active && w.omega > 34.);
        assert_eq!(locked.omega, 0.);
    }
    #[test]
    fn spinning_wheel_loses_cornering_force() {
        let mut w = Wheel {
            normal: 4500.,
            omega: 15. / 0.36,
            ..Default::default()
        };
        let mut spinning = Wheel { omega: 140., ..w };
        let straight = w.resolve(
            Contact {
                lateral: 1.9,
                ..contact()
            },
            crate::STEP,
        );
        let sliding = spinning.resolve(
            Contact {
                lateral: 1.9,
                ..contact()
            },
            crate::STEP,
        );
        assert!(straight.lateral < 0. && sliding.lateral.abs() < straight.lateral.abs() * 0.45);
    }
}
