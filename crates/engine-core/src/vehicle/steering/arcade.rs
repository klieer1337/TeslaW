//! Speed-sensitive four-wheel steering for short keyboard manoeuvres.
//! The road supplies a moving reference frame, never a position correction.
use super::{Car, Command, Vec3, Weather, road, steering_lock};

pub(super) const RACK_RATE: f32 = 45.;

#[derive(Clone, Copy, Debug)]
pub(in crate::vehicle) struct Arcade {
    pub(in crate::vehicle) rear: f32,
    pub(in crate::vehicle) cornering: f32,
    held: f32,
    balance: f32,
    idle: f32,
    unwind: f32,
    target: f32,
    wheel: f32,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Car {
    /// Driver-facing steering angle, before automatic rack corrections.
    /// Use the actual rack for manually positioned cars and manual modes.
    pub fn steering_input(&self) -> f32 {
        self.arcade.map_or(self.steer, |a| a.wheel)
    }

    pub(super) fn arcade_turn(
        &mut self,
        key: f32,
        center: bool,
        dt: f32,
        w: &Weather,
    ) -> Option<Command> {
        let v = self.speed();
        if v <= 7. || self.impact > 1. || self.wheelbase <= 0. {
            return None;
        }
        let s = -self.pos.z;
        let heading = road::heading(s);
        let alignment = (heading - self.yaw).cos();
        if alignment.abs() < 0.72 {
            return None;
        }
        let dir = alignment.signum();
        let blend = smooth((v - 7.) / 10.) * smooth((alignment.abs() - 0.72) / 0.22);
        let x = road::offset(self.pos) * dir;
        let (sin, cos) = heading.sin_cos();
        let across = (self.vel.x * cos + self.vel.z * sin) * dir;
        let side = self.vel.dot(self.rot() * Vec3::X);
        let (grip, stiffness) = self.tread.unwrap_or_else(|| {
            let surface = road::Surface::at(self.pos, w);
            (surface.grip(), surface.cornering())
        });
        let preview = s + v * dir * cos * 0.12;
        let curve = dir * cos * (road::heading(preview + 4.) - road::heading(preview - 4.)) / 8.;
        let state = self.arcade.get_or_insert(Arcade {
            rear: 0.,
            cornering: 1.,
            held: 0.,
            balance: 0.,
            idle: 1.,
            unwind: 0.,
            target: x,
            wheel: self.steer,
        });
        // Briefly favour lateral grip while actively arresting a slide.
        // The extra response fades before crossing zero and is unavailable on ice.
        let counter = smooth((-across * key.signum() - 0.15) / 1.8) * smooth((grip - 0.18) / 0.22);
        let counter = if key == 0. { 0. } else { counter };
        state.unwind += (counter - state.unwind) * (1. - (-dt * 24.).exp());
        let cornering = 1.
            + blend
                * (0.14
                    + 0.18 * smooth((v - 27.) / 41.)
                    + 0.31 * state.unwind * (1. - smooth((grip - 0.72) / 0.26)));
        let reserve = grip * 9.81 * cornering;
        let limit = reserve * 0.93;
        let bend = v * v * curve;
        state.cornering = cornering;
        // Balance is for the destination only. A reversal gets a fresh
        // velocity ramp, even if a key was held for several seconds.
        let demand = if key != 0. {
            // Blend out the previous manoeuvre instead of switching behaviour
            // on a single frame when the gap happens to exceed 100 ms.
            let fresh = smooth((state.idle - 0.10) / 0.12);
            state.balance *= 1. - fresh;
            let error = x - state.target;
            state.target += error * fresh * smooth((error.abs() - 0.15) / 0.18);
            state.held = if state.held * key < 0. {
                0.
            } else {
                state.held * (1. - fresh)
            };
            state.idle = 0.;
            let next = state.balance + key.signum() * dt;
            let ramp = smooth(((state.balance + next).abs() * 0.5 - 0.065) / 0.27);
            state.balance = next.clamp(-2., 2.);
            let intent = (2.45 + 2.52 * ramp) * key;
            state.target = (state.target + intent * dt).clamp(x - 3.9, x + 3.9);
            state.held = (state.held + key.signum() * dt).clamp(-1., 1.);
            let ramp = smooth((state.held.abs() - 0.065) / 0.27);
            let lead = (state.target - x) * key.signum();
            let pace = (2.45 + 1.82 * ramp * smooth(lead / 0.85)) * key.abs();
            let stop_budget = (limit + bend * key.signum()).max(0.7);
            let pace = pace.min(1.5 * stop_budget.sqrt()).copysign(key);
            // After a fast left/right chord the car can still be moving
            // away from the requested offset. Unwind first, without making
            // the next key fight a stale target.
            pace * cos * (1. - smooth(-lead / 0.85))
        } else {
            // Keep the intended tap distance, but discard excess travel
            // queued on a slippery surface. The tyres have to brake the slide.
            if state.idle == 0. {
                let decel = (limit * 0.88 + bend * across.signum()).max(0.9);
                let coast = across * (0.032 + 0.5 * across.abs() / decel) / cos;
                let stop = x + coast.clamp(-2.3, 2.3);
                // A long countersteer can end before the chassis is moving
                // back. Keep a little more of that deliberately requested return.
                let reversal = smooth((state.held.abs() - state.balance.abs()) / 0.42);
                let travel = 2.15 + reversal;
                state.target = state.target.clamp(stop - travel, stop + travel);
            }
            state.idle = (state.idle + dt).min(1.);
            if center && state.target > 0.35 {
                state.target +=
                    (road::nearest_lane(state.target) - state.target) * (1. - (-dt * 3.2).exp());
            }
            let error = (state.target - x) * cos;
            let decel = (limit * 0.82 + bend * error.signum()).max(0.9);
            let braking = (2. * decel * error.abs()).sqrt();
            (error * 4.1).clamp(-braking, braking).clamp(-4.2, 4.2)
        };
        let ay = (bend + (demand - across) * 8.5).clamp(-limit, limit);
        // Common rack angle produces lateral tyre force. The differential
        // angle turns the chassis into the new course and damps excess yaw.
        let half = self.wheelbase * 0.5;
        let slip = ay / (9.81 * cornering * stiffness);
        let lateral = -0.10 * slip * v;
        // On a cross-over the previous sideslip must not add another
        // full turn on top of the new one.
        let yaw = (ay + 3.2 * (side - lateral)).clamp(-reserve, reserve) / v;
        let common = side / v + slip;
        let delta = half * self.yaw_rate / v + (yaw - self.yaw_rate) * 0.061;
        let rear = (common - delta).clamp(-0.084, 0.084) * blend;
        state.rear += (rear - state.rear) * (1. - (-dt * RACK_RATE).exp());
        let front = (common + delta).clamp(-0.16, 0.16);
        let manual = key * steering_lock(v);
        // Rear steer and ESP can flip the front rack twice in one lane
        // change. The driver's handwheel follows the requested turn instead.
        let driver = (key.clamp(-1., 1.) * (0.045 + 0.013 * (1. - smooth((v - 20.) / 32.)))
            + curve * self.wheelbase)
            .clamp(-0.078, 0.078);
        let goal = manual + blend * (driver - manual);
        let travel = if goal * state.wheel < 0. { 0.99 } else { 0.78 };
        state.wheel +=
            ((goal - state.wheel) * (1. - (-dt * 21.).exp())).clamp(-travel * dt, travel * dt);
        let effort = (ay.abs() / reserve).min(1.);
        Some(Command {
            angle: manual + blend * (front - manual),
            drive: 1. - blend * 0.82 * effort * effort,
            yaw,
            lateral,
            blend,
        })
    }
}
