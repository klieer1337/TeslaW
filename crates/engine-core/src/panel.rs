//! Detached bumper dynamics. Contacts are in vehicle space, from the two
//! segmented shells (metres). Keep both the inner cut and the outer lip:
//! the concave side can land facing down. Mirror the half profile about X.
use crate::{Car, Weather, road};
use glam::{Quat, Vec3};

const FRONT: &[[f32; 3]] = &[
    [0., 0.2074, -2.1898],
    [0.0166, 0.3851, -2.2261],
    [0.14532, 0.32920, -2.22438],
    [0.15351, 0.33740, -2.22438],
    [0., 0.588, -2.2257],
    [0.162, 0.2472, -2.017],
    [0.2111, 0.5847, -2.2079],
    [0.1893, 0.2074, -2.1831],
    [0.296, 0.2074, -2.1736],
    [0.3076, 0.3429, -2.0006],
    [0.3959, 0.2074, -2.1591],
    [0.3785, 0.588, -2.1781],
    [0.587, 0.2073, -2.1038],
    [0.5755, 0.588, -2.0845],
    [0.7281, 0.1985, -2.002],
    [0.7238, 0.588, -1.988],
    [0.7453, 0.1964, -1.9792],
    [0.8004, 0.1845, -1.836],
    [0.8774, 0.514, -1.8259],
    [0.8607, 0.5829, -1.8292],
    [0.8209, 0.588, -1.8889],
];
const REAR: &[[f32; 3]] = &[
    [0., 0.636, 2.3352],
    [0., 0.529, 2.3677],
    [0., 0.2408, 2.2786],
    [0., 0.30615, 2.30794],
    [0., 0.31279, 2.31002],
    [0.07378, 0.30629, 2.30502],
    [0.1688, 0.2354, 1.9481],
    [0.2049, 0.5306, 2.3528],
    [0.3735, 0.5326, 2.3279],
    [0.3937, 0.2382, 2.2206],
    [0.3765, 0.636, 2.3017],
    [0.507, 0.2342, 1.9041],
    [0.5632, 0.2347, 2.1502],
    [0.5811, 0.5365, 2.2645],
    [0.6306, 0.636, 2.2248],
    [0.7504, 0.636, 2.0884],
    [0.7635, 0.2337, 2.0105],
    [0.8401, 0.2352, 1.8608],
    [0.8904, 0.4058, 1.8542],
    [0.8548, 0.6322, 1.8589],
];

const SAMPLES: usize = 2 * if FRONT.len() > REAR.len() {
    FRONT.len()
} else {
    REAR.len()
};

#[derive(Clone, Copy, Debug)]
pub struct LoosePanel {
    pub center: Vec3,
    pub orientation: Quat,
    velocity: Vec3,
    spin: Vec3,
    index: usize,
    quiet: f32,
    cover: f32,
}

impl LoosePanel {
    pub fn pivot(index: usize) -> Vec3 {
        if index == 0 {
            Vec3::new(0., 0.39, -2.06)
        } else {
            Vec3::new(0., 0.42, 2.11)
        }
    }
    pub fn is_resting(&self) -> bool {
        self.quiet >= 0.18
    }
    pub(crate) fn release(car: &Car, index: usize, local: Vec3, dv: f32) -> Self {
        let body = car.body();
        let outward = if index == 0 { -1. } else { 1. };
        let kick = Vec3::new(-local.x * 1.8, 0.65 + 0.065 * dv.min(22.), outward * 2.45);
        Self {
            center: car.pos + body * Self::pivot(index),
            orientation: body,
            velocity: car.vel * 0.72 + body * kick,
            spin: body * Vec3::new(1.6 * outward, local.x * 4.6, local.x * 0.95),
            index,
            quiet: 0.,
            cover: 0.,
        }
    }

    /// Sample the shell against the same triangles as tyre tracks. Near
    /// simultaneous contacts must stay in the solver to prevent rocking
    /// from side to side when a long edge lands nearly flat.
    fn support(&self, cover: f32) -> (f32, [(Vec3, f32); SAMPLES]) {
        let pivot = Self::pivot(self.index);
        let mut depth = f32::NEG_INFINITY;
        let mut points = [(Vec3::ZERO, f32::NEG_INFINITY); SAMPLES];
        for (&[x, y, z], pair) in [FRONT, REAR][self.index]
            .iter()
            .zip(points.as_chunks_mut::<2>().0)
        {
            for (side, dst) in [-x, x].into_iter().zip(pair) {
                let r = self.orientation * (Vec3::new(side, y, z) - pivot);
                let p = self.center + r;
                let penetration = road::snow_height(p, cover) - p.y;
                depth = depth.max(penetration);
                *dst = (r, penetration);
            }
        }
        (depth, points)
    }

    pub(crate) fn advance(&mut self, dt: f32, w: &Weather) {
        let scale = road::bank_scale(w.cover);
        if self.is_resting() {
            if (self.cover - scale).abs() < 0.001 || road::offset(self.center).abs() < 6.7 {
                return;
            }
            // Follow snow accumulation and melt even after the piece settles.
            self.quiet = 0.;
        }
        self.cover = scale;
        self.velocity.y -= 9.81 * dt;
        self.center += self.velocity * dt;
        self.orientation = (Quat::from_scaled_axis(self.spin * dt) * self.orientation).normalize();
        let (depth, contacts) = self.support(w.cover);
        if depth < -0.0002 {
            self.quiet = 0.;
            return;
        }
        self.center.y += depth;
        // A ground reaction at one end must rotate the other end down.
        // Inverse moments, per unit mass, of the long, hollow plastic shell.
        let mut active = [(Vec3::ZERO, Vec3::ZERO, 0_f32, 0_f32, 0_f32); SAMPLES];
        let mut count = 0;
        let axis = (self.orientation * Vec3::X) * Vec3::new(1., 0., 1.);
        let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
        for (arm, penetration) in contacts {
            // The compliant lip can rock between neighbouring contact
            // points. Use a 4 mm support band for sleep only, while the
            // impulse solver still enforces the narrower hard surface.
            if depth - penetration <= 0.004 {
                let offset = arm.dot(axis);
                left = left.min(offset);
                right = right.max(offset);
            }
            if depth - penetration > 0.0015 {
                continue;
            }
            let torque = arm.cross(Vec3::Y);
            let response = self.orientation
                * ((self.orientation.conjugate() * torque) * Vec3::new(25., 3.45, 3.45));
            let closing = -(self.velocity.y + self.spin.dot(torque));
            let rebound = if closing > 0.85 {
                closing * (0.24 - 0.16 * scale)
            } else {
                0.
            };
            active[count] = (
                torque,
                response,
                (1. + torque.dot(response)).recip(),
                rebound,
                0.,
            );
            count += 1;
        }
        // Keep the rebound speed fixed across iterations. A contact can
        // redistribute the load but cannot pull a free edge into the ground.
        for _ in 0..5 {
            for (torque, response, inv_mass, rebound, total) in &mut active[..count] {
                let speed = self.velocity.y + self.spin.dot(*torque);
                let impulse = ((*rebound - speed) * *inv_mass).max(-*total);
                self.velocity.y += impulse;
                self.spin += *response * impulse;
                *total += impulse;
            }
        }
        let slip = (-dt * (3.6 + 2.6 * scale)).exp();
        self.velocity.x *= slip;
        self.velocity.z *= slip;
        self.spin *= (-dt * 5.2).exp();
        // Do not freeze on a single unsupported end. A curved panel can
        // rest on the middle of its lip or bridge two areas of snow.
        let supported = left <= 0.02 && right >= -0.02;
        if supported
            && self.velocity.length_squared() < 0.008
            && self.spin.length_squared() < 0.0225
        {
            self.quiet += dt;
            if self.is_resting() {
                self.spin = Vec3::ZERO;
                self.velocity = Vec3::ZERO;
            }
        } else {
            self.quiet = 0.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::STEP;

    fn dropped(index: usize, x: f32, tilt: f32) -> LoosePanel {
        let c = Car::spawn(34.);
        let mut p = LoosePanel::release(&c, index, Vec3::new(0.65, 0., 0.), 12.);
        p.center = road::point(34., x) + Vec3::Y * 1.08;
        p.orientation = Quat::from_rotation_z(tilt) * Quat::from_rotation_x(0.47);
        p.velocity = Vec3::ZERO;
        p.spin = Vec3::ZERO;
        p
    }

    #[test]
    fn both_covers_tip_off_the_end_and_settle_on_the_slope() {
        for index in 0..2 {
            for tilt in [-1.57, -1.2, -0.75, 0., 0.74, 1.19, 1.57] {
                for (preset, x) in [(0, 2.), (4, 8.85)] {
                    let mut p = dropped(index, x, tilt);
                    let w = Weather::new(preset, 23., 1.);
                    for _ in 0..1440 {
                        p.advance(STEP, &w);
                    }
                    let axis = p.orientation * Vec3::X;
                    let edge = axis * 0.78;
                    // Compare to local grade, not the horizon on a snowbank.
                    let grade = (road::snow_height(p.center + edge, w.cover)
                        - road::snow_height(p.center - edge, w.cover))
                        / 1.56;
                    let rise = (axis.y - grade).abs();
                    assert!(
                        p.is_resting() && rise < 0.20,
                        "end={index}, tilt={tilt}, offset={x}, rise={rise}, {p:?}"
                    );
                    let (d, contacts) = p.support(w.cover);
                    let offsets = contacts
                        .iter()
                        .filter(|(_, pen)| d - pen < 0.0041)
                        .map(|(r, _)| r.dot(axis * Vec3::new(1., 0., 1.)));
                    assert!(
                        offsets.clone().any(|a| a < 0.021) && offsets.clone().any(|a| a > -0.021)
                    );
                    assert!(p.support(w.cover).0.abs() < 0.0001);
                    let still = p;
                    for _ in 0..240 {
                        p.advance(STEP, &w);
                    }
                    assert_eq!(p.center, still.center);
                    assert_eq!(p.orientation, still.orientation);
                }
            }
        }
    }

    #[test]
    fn thaw_cannot_leave_debris_floating() {
        let mut p = dropped(1, 9.55, 0.83);
        let mut height = f32::MAX;
        for preset in [4, 0] {
            let w = Weather::new(preset, 14., 1.);
            for _ in 0..1440 {
                p.advance(STEP, &w);
            }
            assert!(
                p.is_resting() && p.support(w.cover).0.abs() < 0.0001,
                "{p:?}"
            );
            assert!(p.center.y < height - 0.08);
            height = p.center.y;
        }
    }
}
