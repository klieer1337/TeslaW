//! An isolated orbit camera. Only the displayed copy of the scene changes.
use super::{Driver, Orbit, Vec3, View, wrap};
use engine_core::{Car, Weather};
use engine_renderer::ui::Canvas;
use winit::keyboard::KeyCode;

pub struct Photo {
    angle: f32,
    pitch: f32,
    distance: f32,
    fov: f32,
    focus: f32,
    clear: Orbit,
    pub weather: Weather,
    pub lights: bool,
    guides: bool,
    grid: bool,
    pan: f32,
    saved: f32,
}

impl Photo {
    pub fn new(weather: Weather, lights: bool) -> Self {
        Self {
            angle: 0.49,
            pitch: 0.125,
            distance: 7.55,
            fov: 39.,
            focus: 0.97,
            clear: Orbit::default(),
            weather,
            lights,
            guides: true,
            grid: false,
            pan: 0.,
            saved: 0.,
        }
    }
    pub fn reset(&mut self) {
        let (guides, grid) = (self.guides, self.grid);
        *self = Self::new(self.weather, self.lights);
        self.guides = guides;
        self.grid = grid;
    }
    pub fn motion(&mut self, dx: f32, dy: f32) {
        if dx.is_finite() && dy.is_finite() {
            let gain = self.fov / 45.;
            self.angle = wrap(self.angle + dx * super::orbit::YAW * gain);
            self.pitch = (self.pitch - dy * super::orbit::PITCH * gain).clamp(-0.2, 1.32);
        }
    }
    pub fn zoom(&mut self, lines: f32) {
        self.distance = (self.distance * 2f32.powf(-0.1 * lines)).clamp(3.35, 12.5);
    }
    pub fn saved(&mut self) {
        self.saved = 1.65;
    }
    pub fn repeat(&mut self, key: KeyCode) {
        use KeyCode::*;
        if matches!(
            key,
            ArrowLeft | ArrowRight | ArrowUp | ArrowDown | KeyQ | KeyE | KeyA | KeyD
        ) {
            self.adjust(key);
        }
    }
    pub fn adjust(&mut self, key: KeyCode) {
        use KeyCode::*;
        match key {
            KeyH => self.guides = !self.guides,
            KeyG => self.grid = !self.grid,
            KeyA | KeyD => {
                self.pan = (self.pan + if key == KeyA { -0.16 } else { 0.16 }).clamp(-2.56, 2.56)
            }
            KeyL => self.lights = !self.lights,
            ArrowLeft | ArrowRight => {
                let delta = if key == ArrowRight { 0.25 } else { -0.25 };
                self.weather.hour = (self.weather.hour + delta).rem_euclid(24.);
            }
            ArrowUp | ArrowDown => {
                self.focus =
                    (self.focus + if key == ArrowUp { 0.15 } else { -0.15 }).clamp(0.25, 2.65);
            }
            KeyQ | KeyE => {
                self.fov = (self.fov + if key == KeyQ { -3. } else { 3. }).clamp(18., 78.);
            }
            _ => (),
        }
    }
    pub fn view(&mut self, c: &Car, traffic: &[Driver], dt: f32) -> View {
        let (s, k) = (c.yaw + self.angle).sin_cos();
        let (up, out) = self.pitch.sin_cos();
        self.saved = (self.saved - dt).max(0.);
        let aim = c.pos + Vec3::Y * self.focus + Vec3::new(k, 0., s) * self.pan;
        let eye = aim + Vec3::new(-s * out, up, k * out) * self.distance;
        View {
            eye: self.clear.clear_view(aim, eye, traffic, dt),
            aim,
            fov: self.fov,
        }
    }
    pub fn draw(&self, c: &mut Canvas, lang: crate::i18n::Language) {
        if !self.guides {
            return;
        }
        use crate::ui::*;
        let (w, h) = (c.width, c.height);
        if self.grid {
            for u in [1. / 3., 2. / 3.] {
                for (offset, shade) in [(1., [0., 0., 0., 0.27]), (0., [1., 1., 1., 0.52])] {
                    c.rect([w * u + offset, 0., 1., h], shade);
                    c.rect([0., h * u + offset, w, 1.], shade);
                }
            }
        }

        panel(c, [EDGE, EDGE, 396., 48.], RADIUS, DARK);
        icon(c, Icon::Photo, EDGE + 25., EDGE + 24., WHITE);
        c.text(
            [EDGE + 50., EDGE + 12.],
            BODY,
            0.,
            true,
            WHITE,
            lang.tr("Photo"),
        );
        c.text(
            [EDGE + 135., EDGE + 12.],
            BODY,
            0.,
            false,
            WHITE,
            &format!(
                "{}       {:.0}°       {:.1} {}",
                hour(self.weather.hour),
                self.fov,
                self.distance,
                lang.pick("m", "м")
            ),
        );
        if self.lights {
            icon(c, Icon::Light, EDGE + 363., EDGE + 24., MINT);
        }
        panel(c, [w - EDGE - 246., EDGE, 246., 48.], RADIUS, DARK);
        let x = hint(c, w - EDGE - 232., EDGE + 11., "G", lang.tr("Grid"));
        if self.grid {
            icon(c, Icon::Check, x - 5., EDGE + 24., MINT);
        }
        hint(c, x + 9., EDGE + 11., "A D", lang.tr("Pan"));
        if self.saved > 0. {
            let a = crate::motion::notice(1.65 - self.saved, self.saved, crate::motion::FADE);
            let x = (w - 236.) * 0.5;
            panel(c, [x, EDGE, 236., 48.], RADIUS, alpha(DARK, a));
            icon(c, Icon::Check, x + 25., EDGE + 24., alpha(MINT, a));
            c.text(
                [x + 49., EDGE + 12.],
                BODY,
                0.,
                true,
                alpha(WHITE, a),
                lang.tr("Saved to captures"),
            );
        }
        let bar_width = if lang == crate::i18n::Language::Ru {
            1224.
        } else {
            1174.
        };
        let x = (w - bar_width) * 0.5;
        let y = h - EDGE - 52.;
        panel(c, [x, y, bar_width, 52.], RADIUS, DARK);
        let mut u = x + 18.;
        for (k, name) in [
            ("Mouse", "Orbit"),
            ("Wheel", "Zoom"),
            ("Q E", "Lens"),
            ("< >", "Time"),
            ("Up Dn", "Aim"),
            ("L", "Lights"),
            ("H", "Hide"),
            ("RMB", "Reset"),
            ("F12", "Save"),
            ("F2", "Resume"),
        ] {
            u = hint(c, u, y + 13., lang.tr(k), lang.tr(name))
                - if lang == crate::i18n::Language::Ru {
                    7.
                } else {
                    0.
                };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn holding_keys_moves_the_lens_without_toggling_ui_or_lights() {
        let c = Car::spawn(23.);
        let mut p = Photo::new(Weather::new(0, 12., 1.), true);
        let start = p.view(&c, &[], 0.).aim;
        p.adjust(KeyCode::KeyG);
        for _ in 0..50 {
            for k in [
                KeyCode::KeyG,
                KeyCode::KeyH,
                KeyCode::KeyL,
                KeyCode::KeyA,
                KeyCode::KeyQ,
            ] {
                p.repeat(k);
            }
        }
        let end = p.view(&c, &[], 0.);
        assert!(p.lights && p.grid && p.guides);
        assert_eq!(end.fov, 18.);
        assert!((end.aim.distance(start) - 2.56).abs() < 0.001);
        p.reset();
        assert_eq!(p.view(&c, &[], 0.).aim, start);
    }
    #[test]
    fn orbit_and_lens_keep_car_in_focus_and_clock_wraps() {
        let c = Car::spawn(23.);
        let w = Weather::new(0, 23.75, 1.);
        let mut p = Photo::new(w, true);
        let v = p.view(&c, &[], 0.1);
        p.adjust(KeyCode::ArrowRight);
        assert_eq!(p.weather.hour, 0.);
        assert_eq!(w.hour, 23.75);
        p.adjust(KeyCode::KeyQ);
        p.motion(1280., -210.);
        p.zoom(4.);
        let shot = p.view(&c, &[], 0.1);
        assert!(v.fov > shot.fov && shot.aim == v.aim);
        assert!(v.eye.distance(v.aim) > shot.eye.distance(shot.aim));
        p.reset();
        assert_eq!(p.view(&c, &[], 0.1).eye, v.eye);
    }
}
