use engine_core::{Driver, road};
use glam::{Vec2, Vec3};
use std::f32::consts::{PI, TAU};

// Radians per raw count at 100%. Pitch has a shorter usable range than yaw.
pub(super) const YAW: f32 = 0.00145;
pub(super) const PITCH: f32 = 0.00105;

/// Apply raw mouse travel once. Only recentering and zoom use frame time.
#[derive(Default)]
pub(super) struct Orbit {
    recentering: bool,
    angles: Vec2,
    zoom: f32,
    distance: f32,
    idle: f32,
    pub held: bool,
    pub auto: bool,
    lift: f32,
}
pub(super) fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}
impl Orbit {
    pub fn motion(&mut self, dx: f32, dy: f32, mode: usize) {
        if !(dx.is_finite() && dy.is_finite()) || (dx == 0. && dy == 0.) {
            return;
        }
        self.recentering = false;
        // A narrower field of view magnifies the same angular movement.
        let gain = if mode == 0 {
            1.
        } else {
            (1. + self.distance * 0.08).clamp(0.8, 1.25)
        };
        let delta = Vec2::new(dx * YAW, -dy * PITCH) * gain;
        self.angles += delta;
        if mode == 0 {
            self.angles.x = wrap(self.angles.x);
            self.angles.y = self.angles.y.clamp(-0.31, 0.96);
        } else {
            self.angles.x = self.angles.x.clamp(-1.92, 1.92);
            self.angles.y = self.angles.y.clamp(-0.79, 0.73);
        }
        self.idle = 0.;
    }
    pub fn scroll(&mut self, lines: f32) {
        if lines.is_finite() {
            self.zoom = (self.zoom - lines * 0.52).clamp(-1.85, 4.6);
            self.idle = 0.;
        }
    }
    pub fn center(&mut self) {
        self.recentering = true;
        self.zoom = 0.;
        self.idle = 0.;
    }
    pub fn advance(&mut self, dt: f32, speed: f32) -> (Vec2, f32) {
        if self.held || speed < 2.8 {
            self.idle = 0.;
        } else {
            self.idle += dt;
        }
        if self.recentering || (self.auto && self.idle > 1.75) {
            let rate = if self.recentering { 21. } else { 5.8 };
            self.angles *= (-dt * rate).exp();
            if self.angles.length_squared() < 1e-8 {
                self.angles = Vec2::ZERO;
                self.recentering = false;
            }
        }
        self.distance += (self.zoom - self.distance) * (1. - (-dt * 12.).exp());
        (self.angles, self.distance)
    }
    // Follow the ground immediately on the way up, then ease back down.
    // Nearby traffic can otherwise swallow the lens during a side glance.
    pub fn clear_view(&mut self, pivot: Vec3, mut eye: Vec3, traffic: &[Driver], dt: f32) -> Vec3 {
        let mut floor = above_ground(pivot, eye).y;
        for driver in traffic {
            let pos = driver.pos();
            let delta = eye - pos;
            if delta.length_squared() > 25. {
                continue;
            }
            let (s, c) = driver.yaw().sin_cos();
            let across = (delta.x * c + delta.z * s).abs();
            let along = (delta.z * c - delta.x * s).abs();
            let gap = (across - 1.23).max(along - 2.55);
            let weight = 1. - gap.clamp(0., 1.);
            floor = floor.max(eye.y + (pos.y + 1.86 - eye.y) * weight);
        }
        self.lift = (floor - eye.y).max(self.lift * (-dt * 7.).exp());
        eye.y += self.lift;
        eye
    }
}

/// Raise the arm until its line of sight clears terrain and the steel rail.
/// This also handles a low camera on the uphill side of a bend.
pub(super) fn above_ground(origin: Vec3, mut eye: Vec3) -> Vec3 {
    let mut previous = road::offset(origin).abs();
    for j in 1..=16 {
        let t = j as f32 / 16.;
        let p = origin.lerp(eye, t);
        let x = road::offset(p);
        let rail = x.abs() - road::RAIL;
        let crosses = (previous - road::RAIL) * rail <= 0. || rail.abs() < 0.25;
        let floor = road::height(-p.z, x) + if crosses { 1.15 } else { 0.38 };
        if p.y < floor {
            eye.y += (floor - p.y) / t;
        }
        previous = x.abs();
    }
    eye
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_clears_the_rail_and_traffic() {
        let mut view = Orbit::default();
        let origin = road::point(42., 6.) + Vec3::Y;
        let side = road::point(42., 14.);
        let eye = view.clear_view(origin, side, &[], 0.016);
        assert!(eye.y > side.y + 0.36);
        let t = (road::RAIL - 6.) / 8.;
        assert!(origin.lerp(eye, t).y > road::point(42., road::RAIL).y + 0.80);
        let other = Driver::new(42., 1., 18.);
        let low = other.pos() + Vec3::Y * 0.68;
        let raised = view.clear_view(origin, low, &[other], 0.016);
        assert!(raised.y > other.pos().y + 1.7);
        assert!(view.clear_view(origin, low, &[], 0.016).y > low.y);
    }
    #[test]
    fn raw_motion_stops_on_the_same_frame_and_interrupts_reset() {
        let mut view = Orbit::default();
        view.motion(120., -100., 0);
        let (first, _) = view.advance(1. / 240., 55.);
        assert!((first.x - 120. * YAW).abs() < 1e-6);
        assert!((first.y - 100. * PITCH).abs() < 1e-6);
        assert_eq!(view.advance(0.4, 55.).0, first);
        view.center();
        let mid = view.advance(0.05, 55.).0;
        view.motion(10., 0., 0);
        assert!((view.advance(0.2, 55.).0.x - mid.x - 10. * YAW).abs() < 1e-6);
    }
    #[test]
    fn orbit_and_zoom_are_frame_rate_independent() {
        for rate in [30, 60, 144, 240] {
            let mut view = Orbit::default();
            for _ in 0..rate {
                view.motion(5400. / rate as f32, -1200. / rate as f32, 0);
                view.advance(1. / rate as f32, 45.);
            }
            view.scroll(100.);
            for _ in 0..rate {
                view.advance(1. / rate as f32, 45.);
            }
            assert!((view.angles.x - wrap(5400. * YAW)).abs() < 0.001);
            assert!((view.angles.y - 0.96).abs() < 0.001);
            assert!((view.distance + 1.85).abs() < 0.001);
            view.auto = true;
            view.held = true;
            view.advance(4., 50.);
            assert!(view.angles.length() > 1.);
            view.held = false;
            for _ in 0..4 * rate {
                view.advance(1. / rate as f32, 50.);
            }
            assert!(view.angles.length() < 0.001);
            assert!((view.distance + 1.85).abs() < 0.001);
            view.center();
            view.advance(1., 0.);
            assert!(view.distance.abs() < 0.001);
        }
    }
}
