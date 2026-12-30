//! Persistent damage is in body space. The burst from the last hit stays in world space.
use crate::{Car, Definition, road};
use glam::Vec3;

pub(crate) const HALF_WIDTH: f32 = 0.94;
pub(crate) const HALF_LENGTH: f32 = 2.29;

#[derive(Clone, Copy, Default, Debug)]
pub struct BodyDamage {
    /// Front left/right, rear left/right.
    pub ends: [f32; 4],
    /// Left front/rear, right front/rear.
    pub sides: [f32; 4],
}

impl BodyDamage {
    pub(crate) fn dent(&mut self, local: Vec3, outward: Vec3, strength: f32) {
        // A centred bumper strike loads both rails. An offset hit crushes one corner.
        let pair = |values: &mut [f32; 4], second: bool, bias: f32, load: f32| {
            let base = if second { 2 } else { 0 };
            for (i, sign) in [-1., 1.].into_iter().enumerate() {
                let weight = (1. + sign * bias).clamp(0., 1.);
                let v = &mut values[base + i];
                *v = (*v + strength * load * weight).min(1.);
            }
        };
        let end = outward.z.abs();
        let side = outward.x.abs();
        let corner = ((local.z.abs() - 1.55) * 1.35).clamp(0., 1.);
        if end > 0.01 || corner > 0. {
            pair(
                &mut self.ends,
                local.z > 0.,
                local.x / 0.72,
                (end * end + corner * side * 0.32).min(1.),
            );
        }
        pair(
            &mut self.sides,
            local.x > 0.,
            local.z / 1.28,
            (side * side + end * (local.x.abs() - 0.5).max(0.) * 0.76).min(1.),
        );
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Impact {
    pub point: Vec3,
    pub normal: Vec3,
    pub drift: Vec3,
    pub local: Vec3,
    pub strength: f32,
    pub age: f32,
    pub serial: u32,
    pub rail: bool,
}

impl Car {
    /// Normal points away from the obstacle. Arm runs from our centre to contact.
    pub(crate) fn strike(&mut self, arm: Vec3, normal: Vec3, dv: f32, rail: bool) {
        let inverse = self.rot().conjugate();
        let local = inverse * arm;
        let load = (dv / 13.).min(1.);
        self.dents.dent(local, inverse * -normal, load);
        self.damage = (self.damage + dv * if rail { 0.056 } else { 0.046 }).min(1.);
        self.impact = self.impact.max(dv);
        if self.hit.age < 0.09 && dv < self.hit.strength {
            return;
        }
        self.hit = Impact {
            point: self.pos + arm + Vec3::Y * 0.59,
            normal,
            drift: (self.vel - normal * self.vel.dot(normal)).clamp_length_max(32.),
            local,
            strength: dv,
            age: 0.,
            serial: self.hit.serial.wrapping_add(1),
            rail,
        };
    }

    pub(crate) fn rail_contact(&mut self, def: &Definition, dt: f32) {
        let x = road::offset(self.pos);
        let h = road::heading(-self.pos.z);
        let (sn, cs) = (self.yaw - h).sin_cos();
        let extent = (HALF_WIDTH * cs.abs() + HALF_LENGTH * sn.abs()) / h.cos();
        let limit = road::RAIL_FACE - extent;
        if x.abs() <= limit {
            return;
        }
        self.pos.x = road::center(-self.pos.z) + x.signum() * limit;
        let normal = -Vec3::new(h.cos(), 0., h.sin()) * x.signum();
        let tangent = Vec3::new(h.sin(), 0., -h.cos());
        // A nearly parallel scrape shares load along the side instead of
        // inventing a long lever arm from tiny changes in the road tangent.
        let local = Vec3::new(
            HALF_WIDTH * (cs * 6.).clamp(-1., 1.),
            0.,
            -HALF_LENGTH * (sn * 6.).clamp(-1., 1.),
        ) * x.signum();
        let arm = self.rot() * local;
        let lever = -arm.cross(normal).y;
        let closing = -(self.vel.dot(normal) + self.yaw_rate * lever);
        if closing <= 0. {
            return;
        }
        let dv = 1.06 * closing / (1. + lever * lever * def.mass / def.inertia);
        let slide = self.vel.dot(tangent);
        let friction = slide.clamp(-0.15 * dv, 0.15 * dv);
        self.vel += normal * dv - tangent * friction;
        self.yaw_rate += (lever * dv * def.mass / def.inertia).clamp(-1.75, 1.75);
        if self.yaw_rate * sn * cs > 0. {
            self.yaw_rate *= (-dt * 16.).exp();
        }
        if closing > 1.5 {
            self.strike(arm, normal, dv, true);
        }
        if slide.abs() > 3. {
            self.scrape = (slide.abs() / 24.).min(1.);
            self.scrape_point = self.pos + arm + Vec3::Y * 0.54;
            self.dents.dent(
                local,
                self.rot().conjugate() * -normal,
                dt * self.scrape * 0.18,
            );
        }
    }
}
