//! Keyboard input at the physics tick rate. No lane, heading or road preview.
use super::{Car, Command, Vec3, Weather, road, steering_lock};

impl Car {
    pub(super) fn racing_turn(
        &mut self,
        key: f32,
        dt: f32,
        weather: &Weather,
        analog: bool,
    ) -> Command {
        let v = self.speed();
        let fast = ((v.abs() - 10.) / 50.).clamp(0., 1.);
        let fast = fast * fast * (3. - 2. * fast);
        let turn_time = (0.175 + 0.11 * fast) / key.abs().clamp(0.4, 1.8);
        let u = &mut self.rack_input;
        if analog {
            *u = key.clamp(-1., 1.);
        } else if key == 0. {
            *u = approach(*u, 0., dt / 0.105);
        } else {
            // Spend only the part of this tick needed to cross neutral at
            // the faster countersteer rate. Do not lose an input at zero.
            let mut remaining = dt;
            if *u * key < 0. {
                let unwind = (u.abs() * 0.048).min(dt);
                *u = approach(*u, 0., unwind / 0.048);
                remaining -= unwind;
            }
            // Move promptly through the first portion of travel so a tap
            // has an effect even at high speed. Ease into the rest of lock.
            let initial = 1. + 0.85 * (1. - u.abs() / 0.36).max(0.);
            *u = approach(*u, key.signum(), initial * remaining / turn_time);
        }
        let input = *u * (0.72 + 0.28 * u.abs());
        let manual = input * steering_lock(v);
        let blend = ((v - 4.) / 6.).clamp(0., 1.);
        let blend = blend * blend * (3. - 2. * blend);
        if blend == 0. {
            return Command {
                angle: manual,
                drive: 1.,
                yaw: 0.,
                lateral: 0.,
                blend,
            };
        }
        let (grip, stiffness) = self.tread.unwrap_or_else(|| {
            let surface = road::Surface::at(self.pos, weather);
            (surface.grip(), surface.cornering())
        });
        // Use the loaded tyres' available grip to set the cornering demand.
        // On release the requested yaw is zero, not a stored compass heading.
        let ay = input * grip * 9.81 * (0.89 - 0.08 * fast);
        let yaw = ay / v;
        // A changing tyre slip angle is normal in a turn. Damp only the
        // excess instead of trying to impose steady-state slip on turn-in.
        let side_speed = self.vel.dot(self.rot() * Vec3::X);
        let free_slip = v * grip / stiffness * 0.96;
        let lateral = side_speed.clamp(-free_slip, free_slip);
        // When the rear steps out, steering into the slide gets the rack
        // back under the velocity vector. Blend out as the tyres recover.
        let slip_angle = side_speed.atan2(v);
        let drift = ((slip_angle.abs() - 0.115) / 0.28).clamp(0., 1.);
        let counter = if key * side_speed > 0. {
            key.abs().min(1.)
        } else {
            0.
        };
        let angle = (self.wheelbase * yaw / v).atan()
            + (side_speed - lateral) / v * (0.65 + 0.22 * drift * counter)
            + input * drift * 0.16
            + (yaw - self.yaw_rate) * (0.175 + 0.055 * fast);
        // Limit the torque request in hard turns, never pre-brake for a curve.
        let drive = 1. - blend * (0.50 + 0.27 * fast) * input * input;
        Command {
            angle: manual + (angle.clamp(-0.65, 0.65) - manual) * blend,
            yaw,
            lateral,
            blend,
            drive,
        }
    }
}

fn approach(current: f32, target: f32, step: f32) -> f32 {
    current + (target - current).clamp(-step, step)
}
