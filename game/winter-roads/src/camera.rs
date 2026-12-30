mod orbit;
mod photo;
use engine_core::{Car, Definition, Driver, road};
use engine_renderer::View;
use glam::{Quat, Vec3};
use orbit::{Orbit, above_ground, wrap};
pub use photo::Photo;
#[derive(Default)]
pub struct Rig {
    pub mode: usize,
    pub orbit: f32,
    pub inspect_angle: f32,
    free: Orbit,
    trim_pitch: f32,
    trim_distance: f32,
    heading: Option<f32>,
    road_pitch: f32,
    last_speed: Option<f32>,
    acceleration: f32,
    glance: f32,
}
impl Rig {
    pub fn mouse_motion(&mut self, dx: f32, dy: f32) {
        self.free.motion(dx, dy, self.mode);
    }
    pub fn dragging_view(&mut self, held: bool) {
        self.free.held = held;
    }
    pub fn auto_center(&mut self, on: bool) {
        self.free.auto = on;
    }
    pub fn drag_menu(&mut self, dx: f32, dy: f32, paused: bool) {
        if paused {
            self.inspect_angle = wrap(self.inspect_angle + dx * 0.0055);
        } else {
            self.orbit = wrap(self.orbit + dx * 0.0055);
        }
        self.trim_pitch = (self.trim_pitch - dy * 0.0024).clamp(-0.15, 0.84);
    }
    pub fn zoom(&mut self, lines: f32, driving: bool) {
        if driving {
            self.free.scroll(lines);
        } else {
            self.trim_distance = (self.trim_distance - lines * 0.44).clamp(-1.3, 4.);
        }
    }
    pub fn recenter(&mut self, driving: bool) {
        if driving {
            self.free.center();
        } else {
            self.trim_pitch = 0.;
            self.trim_distance = 0.;
            self.orbit = 0.;
            self.inspect_angle = 0.;
        }
    }
    pub fn next_mode(&mut self) {
        self.mode = (self.mode + 1) % 4;
        self.free = Orbit::default();
        self.glance = 0.;
    }
    pub fn reset(&mut self) {
        self.free = Orbit::default();
        self.trim_pitch = 0.;
        self.trim_distance = 0.;
        self.inspect_angle = 0.;
        self.heading = None;
        self.road_pitch = 0.;
        self.last_speed = None;
        self.acceleration = 0.;
        self.glance = 0.;
    }
    pub fn menu(&self, c: &Car, time: f32, garage: bool, aspect: f32) -> View {
        let a = if garage {
            self.orbit - 0.9
        } else {
            -0.70 + (time * 0.095).sin() * 0.11
        };
        let pitch = if garage { self.trim_pitch } else { 0. };
        let distance = if garage {
            7.0 + self.trim_distance
        } else {
            6.58
        } * (1.78 / aspect).max(1.);
        let radius = distance * pitch.cos();
        let eye = c.pos
            + c.rot()
                * Vec3::new(
                    a.sin() * radius,
                    if garage {
                        1.72 + distance * pitch.sin()
                    } else {
                        1.22
                    },
                    -a.cos() * radius,
                );
        let target = c.pos + Vec3::Y * 0.79;
        let right = (target - eye).cross(Vec3::Y).normalize();
        View {
            eye,
            aim: target - right * if garage { 1.28 } else { 1.3 },
            fov: 36.,
        }
    }
    pub fn inspect(&self, c: &Car, aspect: f32) -> View {
        let last = c.hit.local;
        let start = if c.hit.serial == 0 {
            0.62
        } else {
            last.x.atan2(-last.z) + if last.x > 0. { 0.46 } else { -0.46 }
        };
        let (sin, cos) = (start + self.inspect_angle).sin_cos();
        let distance = (6.85 + self.trim_distance) * (1.78 / aspect).max(1.);
        let radius = distance * self.trim_pitch.cos();
        let eye = above_ground(
            c.pos + Vec3::Y,
            c.pos
                + c.rot()
                    * Vec3::new(
                        sin * radius,
                        2.25 + distance * self.trim_pitch.sin(),
                        -cos * radius,
                    ),
        );
        let target = c.pos + Vec3::Y * 0.68;
        let right = (target - eye).cross(Vec3::Y).normalize();
        View {
            eye,
            aim: target - right * 0.92,
            fov: 35.,
        }
    }

    pub fn drive(
        &mut self,
        c: &Car,
        d: &Definition,
        traffic: &[Driver],
        dt: f32,
        look: f32,
    ) -> View {
        let speed = c.speed().abs().min(75.);
        let (orbit, zoom) = self.free.advance(dt, speed);
        // Keep the horizon steady during rapid corrections at motorway speeds.
        let slip = wrap(c.vel.x.atan2(-c.vel.z) - c.yaw);
        let align = ((c.speed() - 11.) / 27.).clamp(0., 1.) * (1. - (slip.abs() / 0.65).min(1.));
        // On the highway follow the travel direction through a correction.
        // A small bend preview keeps the exit in view when the chassis unwinds.
        let fast = ((c.speed() - 22.) / 32.).clamp(0., 1.);
        let fast = fast * fast * (3. - 2. * fast);
        let s = -c.pos.z;
        let tangent = road::heading(s);
        let alignment = (c.yaw - tangent).cos();
        let preview = fast * ((alignment.abs() - 0.80) / 0.18).clamp(0., 1.);
        let ahead = s + alignment.signum() * speed * 0.72;
        let bend = (road::heading(ahead) - tangent) * preview;
        let slope = (road::elevation(ahead) - road::elevation(s)) / (speed * 0.72).max(1.);
        self.road_pitch += (slope * preview - self.road_pitch) * (1. - (-dt * 5.5).exp());
        let chase = c.yaw
            + (0.28 + 0.52 * fast) * align * slip
            + (c.yaw_rate * (0.042 - 0.034 * fast)).clamp(-0.035, 0.035)
            + 0.35 * bend;
        let heading = self.heading.get_or_insert(chase);
        *heading += wrap(chase - *heading) * (1. - (-dt * 13.).exp());
        let acceleration =
            (speed - self.last_speed.replace(speed).unwrap_or(speed)) / dt.max(0.001);
        self.acceleration +=
            (acceleration.clamp(-8., 6.) - self.acceleration) * (1. - (-dt * 5.2).exp());
        self.glance += (look - self.glance) * (1. - (-dt * 11.).exp());
        let azimuth = wrap(orbit.x + self.glance * 1.04);
        let follow = Quat::from_rotation_y(-*heading - azimuth);
        // A short inertial kick along the impact normal. No per-frame randomness.
        let t = c.hit.age;
        let amount = (c.hit.strength / 13.).min(1.) * (-t * 8.5).exp();
        let kick = (-c.hit.normal * (0.25 * (t * 36.).sin()) + Vec3::Y * (0.11 * (t * 57.).sin()))
            * amount;
        let seat = d.eye.into();
        let (p, a, fov) = match self.mode {
            0 => {
                let rest = Vec3::new(
                    0.,
                    1.54 + 0.005 * speed - 0.012 * self.acceleration + 0.48 * fast,
                    6.45 + 0.015 * speed + 0.040 * self.acceleration,
                );
                let pitch = rest.y.atan2(rest.z) + orbit.y;
                let arm = Vec3::new(0., pitch.sin(), pitch.cos()) * (rest.length() + zoom);
                let pivot = c.pos + Vec3::Y * 0.98;
                let focus = (1. - (azimuth.abs() * 1.25 + orbit.y.abs() * 2.).min(1.)).powi(2);
                let lead = Quat::from_rotation_y(-*heading)
                    * Vec3::new(
                        c.steering_input() * (0.65 - 0.58 * fast),
                        0.10 + 0.11 * fast + 6.5 * self.road_pitch,
                        -3.3 - 0.65 * fast,
                    );
                return View {
                    eye: self
                        .free
                        .clear_view(pivot, pivot + kick + follow * arm, traffic, dt),
                    aim: pivot + lead * focus,
                    fov: 53. + 0.16 * speed + 1.8 * fast,
                };
            }
            1 => (seat, Vec3::new(-0.26, 0.64, -9.), 75.),
            2 => (Vec3::new(0., 1.16, -0.85), Vec3::new(0., 0.54, -8.), 65.),
            _ => (Vec3::new(0., 0.46, -2.36), Vec3::new(0., 0.52, -9.), 68.),
        };
        View {
            eye: c.pos + c.body() * p + kick * 0.16,
            aim: c.pos
                + c.body()
                    * (p + Quat::from_rotation_y(-(orbit.x + self.glance * 1.14).clamp(-2., 2.))
                        * Quat::from_rotation_x(orbit.y)
                        * (a - p))
                - kick * 0.65,
            fov: (fov + zoom * 5.).clamp(45., 95.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn highway_chase_filters_fast_wheel_reversals() {
        let d = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        let mut c = Car::spawn(300.);
        c.vel = c.rot() * Vec3::NEG_Z * 62.;
        let mut rig = Rig::default();
        let first = rig.drive(&c, &d, &[], 1. / 60., 0.);
        assert!(first.eye.y - c.pos.y > 3.1);
        let a = (first.aim - first.eye).normalize();
        for i in 0..60 {
            let side = if i % 2 == 0 { 1. } else { -1. };
            c.steer = side * 0.085;
            c.yaw_rate = side * 0.29;
            let view = rig.drive(&c, &d, &[], 1. / 60., 0.);
            let b = (view.aim - view.eye).normalize();
            assert!((b.x - a.x).abs() < 0.004);
        }
        rig.reset();
        assert_eq!(rig.road_pitch, 0.);
    }

    #[test]
    fn glancing_rotates_in_place_and_returns_to_center() {
        let d = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        let c = Car::spawn(0.);
        let mut rig = Rig {
            mode: 1,
            ..Default::default()
        };
        let neutral = rig.drive(&c, &d, &[], 1. / 60., 0.);
        let right = c.body() * Vec3::X;
        for side in [-1., 1.] {
            for _ in 0..45 {
                rig.drive(&c, &d, &[], 1. / 60., side);
            }
            let view = rig.drive(&c, &d, &[], 1. / 60., side);
            assert_eq!(view.eye, neutral.eye);
            assert!((view.aim - view.eye).normalize().dot(right) * side > 0.85);
            for _ in 0..75 {
                rig.drive(&c, &d, &[], 1. / 60., 0.);
            }
            assert!(
                rig.drive(&c, &d, &[], 1. / 60., 0.)
                    .aim
                    .distance(neutral.aim)
                    < 0.001
            );
        }
    }
}
