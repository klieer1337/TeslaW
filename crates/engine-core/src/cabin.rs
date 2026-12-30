//! Driver controls and the passive, two-axis mirror ornament. The cabin
//! only observes the vehicle. It never feeds forces into tyre simulation.
use glam::{Quat, Vec2, Vec3};

pub const HANGER: Vec3 = Vec3::new(0.053, 1.181, -0.278);
const CORD: f32 = 0.098;
#[derive(Clone, Debug)]
pub struct Cabin {
    pedals: Vec2,
    axis: Vec3,
    velocity: Vec3,
    heading: f32,
    twist: f32,
}
impl Default for Cabin {
    fn default() -> Self {
        Self {
            pedals: Vec2::ZERO,
            axis: Vec3::NEG_Y,
            velocity: Vec3::ZERO,
            heading: 0.,
            twist: 0.,
        }
    }
}

impl Cabin {
    /// Travel of accelerator and service brake, independent of regen
    /// lighting, parking brake, ABS pulses and traction-control cuts.
    pub fn pedals(&self) -> Vec2 {
        self.pedals
    }
    pub fn rotation(&self) -> Quat {
        Quat::from_rotation_arc(Vec3::NEG_Y, self.axis) * Quat::from_rotation_y(self.heading)
    }

    /// One fixed vehicle step. `delta_v` is measured in world space.
    pub fn step(
        &mut self,
        input: f32,
        opposing: bool,
        body: Quat,
        delta_v: Vec3,
        yaw_rate: f32,
        dt: f32,
    ) {
        let target = if opposing { Vec2::Y } else { Vec2::X } * input.abs().min(1.);
        let travel = target - self.pedals;
        self.pedals += travel.clamp(Vec2::splat(-dt * 13.), Vec2::splat(dt * 16.));
        // Impulses transfer momentum to the bob. A length constraint
        // removes radial speed, and the knot damps both swing and twist.
        let local = body.conjugate() * (Vec3::NEG_Y * (9.81 * dt) - delta_v);
        self.velocity += local.clamp_length_max(1.65) / CORD;
        self.velocity -= self.axis * self.velocity.dot(self.axis);
        self.velocity *= (-2.7 * dt).exp();
        self.axis = (self.axis + self.velocity * dt).normalize();
        // Soft rebound at the limit of travel keeps the head off the
        // glass and visor. The tether cannot turn over on a hard impact.
        if self.axis.y > -0.57 {
            let out = Vec3::new(self.axis.x, 0., self.axis.z).normalize();
            self.axis = out * (1.0_f32 - 0.57 * 0.57).sqrt() - Vec3::Y * 0.57;
            let tangent = out * 0.57 + Vec3::Y * (1.0_f32 - 0.57 * 0.57).sqrt();
            self.velocity -= 1.23 * self.velocity.dot(tangent).max(0.) * tangent;
        }
        self.velocity -= self.axis * self.velocity.dot(self.axis);
        self.twist += (-27. * self.heading - 3.4 * self.twist + 5.8 * yaw_rate.clamp(-2., 2.)
            - self.axis.x * 5.)
            * dt;
        self.heading = (self.heading + self.twist * dt).clamp(-0.74, 0.74);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::STEP;
    #[test]
    fn accelerator_braking_and_reverse_follow_actual_vehicle_state() {
        let mut c = Cabin::default();
        for (pedal, braking, want) in [
            (1., false, Vec2::X),
            (-1., true, Vec2::Y),
            (-1., false, Vec2::X),
            (0., false, Vec2::ZERO),
        ] {
            for _ in 0..28 {
                c.step(pedal, braking, Quat::IDENTITY, Vec3::ZERO, 0., STEP);
            }
            assert!(want.distance(c.pedals()) < 1e-5);
        }
    }
    #[test]
    fn weight_lags_and_returns_without_stretching() {
        for accel in [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z] {
            let mut c = Cabin::default();
            for _ in 0..56 {
                c.step(0., false, Quat::IDENTITY, accel * STEP * 5., 0., STEP);
            }
            assert!(c.axis.dot(accel) < -0.38);
            c.step(0., false, Quat::IDENTITY, accel * 27., 1., STEP);
            for _ in 0..1600 {
                c.step(0., false, Quat::IDENTITY, Vec3::ZERO, 0., STEP);
                assert!(
                    c.axis.y <= -0.569 && c.axis.is_normalized() && c.rotation().is_normalized()
                );
            }
            assert!(c.axis.distance(Vec3::NEG_Y) < 0.002);
        }
    }
}
