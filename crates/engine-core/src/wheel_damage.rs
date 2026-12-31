//! Permanent wheel damage from the impulse which reached each corner.
use crate::{Car, Wheel};
use glam::{Vec2, Vec3};

#[derive(Default, Debug, Clone, Copy)]
pub struct WheelDamage {
    /// Plastic deformation, normalised from intact to a collapsed upright.
    pub bend: f32,
    /// Direction of the strongest dent in the unspun rim's YZ plane.
    pub sector: Vec2,
    pub flat: f32,
    axial: f32,
    strongest: f32,
}

impl Car {
    pub(crate) fn strike_wheels(&mut self, local: Vec3, outward: Vec3, dv: f32) {
        for (i, w) in self.wheels.iter_mut().enumerate() {
            let side = if i % 2 == 0 { -1. } else { 1. };
            let end = if i < 2 { -1. } else { 1. };
            // A central strike shares the impulse across the two chassis
            // rails. A side strike can reach both wheels on that side.
            let axial = (end * outward.z).max(0.) * (0.78 + side * local.x * 0.94).clamp(0., 1.);
            let transverse =
                (side * outward.x).max(0.) * (0.78 + end * local.z * 0.66).clamp(0., 1.);
            let impulse = dv * axial.hypot(transverse);
            let severity = ((impulse - 4.2) / 12.6).clamp(0., 1.);
            if severity <= 0. {
                continue;
            }
            let damage = &mut w.damage;
            if severity > damage.strongest {
                // Undo the wheel's rotation at impact. This mark must
                // rotate with the spokes, even while rolling backwards.
                let yz = Vec2::new(0.31, end * (0.42 + axial)).normalize();
                damage.sector = Vec2::from_angle(w.angle).rotate(yz);
                damage.strongest = severity;
            }
            damage.axial = (damage.axial + severity * axial).min(1.);
            damage.bend += (1. - damage.bend) * severity;
        }
    }

    /// The suspension solver, contact trail, brakes and renderer use the
    /// same displaced steering axis. Vertical motion is applied separately.
    pub fn bent_hub(&self, def: &crate::Definition, i: usize) -> Vec3 {
        let hub = def.hub(i);
        let d = self.wheels[i].damage;
        hub - Vec3::new(
            hub.x.signum() * (0.013 * self.corner_damage(i) + 0.029 * d.bend),
            0.,
            hub.z.signum() * 0.066 * d.axial,
        )
    }
}

impl Wheel {
    pub(crate) fn leak(&mut self, dt: f32) {
        let d = &mut self.damage;
        // A pinched sidewall deflates faster under rolling load. A light
        // scrape never starts a leak, and taking off does not reinflate it.
        let cut = ((d.bend - 0.55) / 0.45).max(0.);
        let flex = (self.omega.abs() / 90.).min(1.) * (self.normal / 4400.).clamp(0., 1.);
        d.flat = (d.flat + dt * cut * (0.47 + 0.38 * flex)).min(1.);
    }

    pub fn loaded_radius(&self, radius: f32) -> f32 {
        let d = self.damage;
        if d.bend == 0. {
            return radius;
        }
        // The dent passes the contact patch once per revolution. Rubber
        // filters most of the runout until the pressure is lost.
        let down = -Vec2::from_angle(-self.angle).rotate(d.sector).x;
        let runout = d.bend * (0.0025 + 0.0045 * d.flat) * down.max(0.).powi(8);
        radius - 0.048 * d.flat - runout
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Controls, Definition, STEP, Weather, road};

    fn hit(c: &mut Car, side: f32, end: f32, strength: f32) {
        let q = c.rot();
        c.strike(
            q * Vec3::new(side * 0.94, 0., end * 2.29),
            q * Vec3::Z * (-end),
            strength,
            true,
        );
    }

    #[test]
    fn corner_impulses_deform_only_the_loaded_wheel() {
        let def = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        for (i, (side, end)) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)]
            .into_iter()
            .enumerate()
        {
            let mut c = Car::spawn(30.);
            hit(&mut c, side, end, 2.7);
            assert!(c.wheels.iter().all(|w| w.damage.bend == 0.));
            c.wheels[i].angle = 1.97;
            hit(&mut c, side, end, 18.);
            let delta = c.bent_hub(&def, i) - def.hub(i);
            assert!(delta.z * end < -0.06 && delta.x * side < -0.03);
            let d = c.wheels[i].damage;
            assert!(d.bend > 0.99 && d.flat == 0. && d.sector.is_normalized());
            for step in 1..=720 {
                c.step(&def, Default::default(), &Weather::new(0, 14., 1.), STEP);
                if step == 120 {
                    assert!((0.2..0.3).contains(&c.wheels[i].damage.flat));
                }
            }
            let w = c.wheels[i];
            assert_eq!(w.damage.flat, 1.);
            assert!(w.loaded_radius(def.radius) < def.radius - 0.045);
            let at = c.pos
                + c.body()
                    * (c.bent_hub(&def, i)
                        + Vec3::Y * (w.compression - w.loaded_radius(def.radius)));
            assert!((at.y - road::height(-at.z, road::offset(at))).abs() < 0.004);
            assert!(
                c.wheels
                    .iter()
                    .enumerate()
                    .all(|(k, w)| i == k || (w.damage.bend == 0. && w.damage.flat == 0.))
            );
            assert!(w.traction_limit < c.wheels[i ^ 1].traction_limit * 0.55);
        }
    }

    #[test]
    fn asymmetric_damage_changes_yaw_and_braking() {
        let def = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        let brake = |side: f32| {
            let mut c = Car::spawn(30.);
            if side != 0. {
                hit(&mut c, side, -1., 18.);
            }
            let w = Weather::new(0, 14., 1.);
            for _ in 0..650 {
                c.step(&def, Default::default(), &w, STEP);
            }
            let initial = c.yaw;
            c.vel = c.rot() * Vec3::NEG_Z * 24.;
            for wheel in &mut c.wheels {
                wheel.omega = 24. / wheel.loaded_radius(def.radius);
            }
            let input = Controls {
                pedal: -1.,
                abs: true,
                ..Default::default()
            };
            for _ in 0..156 {
                c.step(&def, input, &w, STEP);
            }
            assert!(c.vel.is_finite() && c.hit.serial <= 1);
            (c.yaw - initial, c.vel.length())
        };
        let base = brake(0.);
        let left = brake(-1.);
        let right = brake(1.);
        eprintln!("after 650 ms, yaw and speed {base:?} {left:?} {right:?}");
        assert!((left.0 - base.0) * (right.0 - base.0) < -0.00001);
        assert!(left.1 > base.1 && right.1 > base.1);
    }
}
