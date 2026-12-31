//! The workshop uses the same car and render path as a drive. Give each
//! part its own framing, and keep camera input separate from the race start.
use super::*;
use engine_renderer::View;
use glam::{Quat, Vec3};

#[derive(Default)]
pub struct Inspection {
    part: Option<Part>,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    settle: f32,
    hover_time: f32,
    hovered: Option<Part>,
}

impl Inspection {
    pub fn drag(&mut self, dx: f32, dy: f32) {
        self.orbit(dx * 0.0055);
        self.pitch = (self.pitch - dy * 0.0024).clamp(-0.15, 0.52);
    }

    pub fn orbit(&mut self, radians: f32) {
        let arc = match self.part {
            Some(Part::Rims | Part::Tires) => 0.6,
            Some(Part::Trim) => 1.28,
            _ => std::f32::consts::PI,
        };
        self.yaw = (self.yaw + radians).clamp(-arc, arc);
    }

    pub fn zoom(&mut self, steps: f32) {
        self.zoom = (self.zoom - steps * 0.09).clamp(-0.36, 0.4);
    }

    pub fn reset(&mut self) {
        self.yaw = 0.;
        self.pitch = 0.;
        self.zoom = 0.;
        self.settle = 0.;
    }

    fn focus(&mut self, part: Option<Part>, immediate: bool, dt: f32) {
        if self.hovered != part {
            self.hovered = part;
            self.hover_time = 0.;
        }
        self.hover_time += dt;
        if self.part != part && (immediate || self.hover_time >= 0.105) {
            self.part = part;
            self.reset();
        }
        self.settle = (self.settle + dt / 0.28).min(1.);
    }

    fn view(&self, car: &Car, def: &Definition, aspect: f32, reduced: bool) -> View {
        let hub = def.hub(0);
        let (target, offset, angle) = match self.part {
            Some(Part::Rims) => (hub + Vec3::Y * 0.056, Vec3::new(-1.92, 0.22, -0.48), 36.),
            Some(Part::Tint) => (
                Vec3::new(-0.41, 1.05, 0.28),
                Vec3::new(-3.64, 0.46, -1.37),
                34.,
            ),
            Some(Part::Tires) => (hub + Vec3::Y * 0.04, Vec3::new(-1.38, 0.22, -1.23), 37.),
            Some(Part::Trim) => {
                // Inspect the passenger seat from near the top of the dash.
                let eye = Vec3::from(def.eye) + Vec3::new(0.08, 0., -0.46);
                let aim = Vec3::new(0.39, 0.84, 0.035);
                let axis = Quat::from_rotation_y(-self.yaw) * (aim - eye);
                let dir = axis.normalize();
                let pitch = Quat::from_axis_angle(dir.cross(Vec3::Y).normalize(), self.pitch);
                return View {
                    eye: car.pos + car.body() * eye,
                    aim: car.pos + car.body() * (eye + pitch * axis),
                    fov: 58. * (1. + self.zoom),
                };
            }
            Some(Part::Suspension) => (Vec3::Y * 0.75, Vec3::new(-8.04, 0.88, -1.84), 35.),
            None => (Vec3::Y * 0.78, Vec3::new(-6.34, 1.06, -4.55), 35.),
        };
        let dolly = if reduced {
            0.
        } else {
            0.09 * (1. - ease(self.settle))
        };
        let distance = offset.length() * (1.78 / aspect).max(1.) * (1. + dolly);
        let yaw = offset.x.atan2(-offset.z) + self.yaw;
        let pitch = ((offset.y / offset.length()).asin() + self.pitch).clamp(-0.12, 0.87);
        let (y, c) = yaw.sin_cos();
        let radius = distance * pitch.cos();
        let arm = Vec3::new(y * radius, distance * pitch.sin(), -c * radius);
        let eye = target + arm;
        let eye = eye.with_y(eye.y.max(0.21));
        // Shift the point of interest to the centre of the unobstructed
        // area to the right of the controls, independent of screen shape.
        let right = (target - eye).cross(Vec3::Y).normalize();
        let fov = angle * (1. + self.zoom);
        let shift = 0.34 * aspect.min(1.78) * (fov.to_radians() * 0.5).tan() * distance;
        let aim = target - right * shift;
        View {
            eye: car.pos + car.rot() * eye,
            aim: car.pos + car.rot() * aim,
            fov,
        }
    }
}

impl Menu {
    pub fn switch_garage(&mut self, workshop: bool) {
        if self.page != Page::Garage || self.workshop == workshop {
            return;
        }
        self.workshop = workshop;
        self.inspection = Inspection::default();
        self.selected = 0;
        self.pointer = None;
        self.hover = 0.;
        self.press = 0.;
    }

    pub fn workshop_view(&mut self, car: &Car, def: &Definition, aspect: f32, dt: f32) -> View {
        let part = Part::ALL.get(self.selected).copied();
        let immediate = self.pointer.is_none() || self.press > 0. || self.reduced;
        self.inspection.focus(part, immediate, dt);
        self.inspection.view(car, def, aspect, self.reduced)
    }

    fn garage_tab(&self, i: usize) -> Rect {
        [
            self.left() + i as f32 * COLUMN * 0.5,
            self.top() + 162.,
            COLUMN * 0.5,
            42.,
        ]
    }

    pub fn garage_tab_at(&self, p: [f32; 2]) -> Option<bool> {
        if self.page != Page::Garage {
            return None;
        }
        (0..2)
            .find(|&i| contains(self.garage_tab(i), p))
            .map(|i| i == 1)
    }

    pub(super) fn garage_tabs(&self, c: &mut Canvas, lang: Language) {
        for (i, key) in ["Drive", "Customize"].into_iter().enumerate() {
            let [x, y, w, h] = self.garage_tab(i);
            let active = self.workshop == (i == 1);
            let hover = self.pointer.is_some_and(|p| contains([x, y, w, h], p));
            let ink = if active || hover { WHITE } else { DIM };
            let text = lang.tr(key);
            let dx = 0.5 * (w - c.measure(BODY, true, text));
            c.text([x + dx, y + 8.], BODY, 0., true, ink, text);
            let stripe = if active {
                FOCUS
            } else if hover {
                DIM
            } else {
                LINE
            };
            let height = if active { 3. } else { 1. };
            c.rect([x, y + h - height, w, height], stripe);
        }
    }

    pub(super) fn parts(&self, c: &mut Canvas, s: &Settings) {
        let lang = s.language;
        for (i, part) in Part::ALL.into_iter().enumerate() {
            let [x, y, w, h] = self.row(i);
            let active = self.selected == i;
            let col = if active { WHITE } else { DIM };
            let accent = if active { FOCUS } else { DIM };
            if active {
                panel(c, [x, y, w, h], RADIUS, alpha(RAISED, 0.91));
                c.rect([x, y + 9., 3., h - 18.], FOCUS);
            } else if self.selected != i + 1 {
                c.rect([x + 12., y + h - 1., w - 24., 1.], alpha(LINE, 0.66));
            }
            let options = part.options();
            let index = part.index(s);
            let label = lang.tr(part.label());
            let value = lang.tr(options[index]);
            let size = LABEL.min((w - 103.) / c.measure(1., true, value));
            c.text([x + 15., y + 6.], SMALL, 0., false, accent, label);
            c.text([x + 15., y + 29.], size, 0., true, col, value);
            let delta = self.feedback(i) * 2.;
            for (j, sign) in [-1., 1.].into_iter().enumerate() {
                let u = x + w - 59. + j as f32 * 39. + sign * delta;
                chevron(c, u, y + 41., sign, accent);
            }
            // One segment per real choice. This also shows when cycling wraps.
            let step = 57. / options.len() as f32;
            for k in 0..options.len() {
                c.rect(
                    [x + w - 67. + k as f32 * step, y + 16., step - 3., 3.],
                    if k == index { accent } else { LINE },
                );
            }
        }
        self.action(c, Part::ALL.len(), Icon::Check, lang.tr("Done"), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workshop_clicks_never_trigger_paint_or_drive() {
        let mut menu = Menu::default();
        menu.go(Page::Garage);
        for t in [0., 0.5, 1.] {
            menu.transition = t;
            for i in 0..2 {
                let [x, y, w, h] = menu.garage_tab(i);
                let position = [x + w * 0.5, y + h * 0.5];
                assert_eq!(menu.garage_tab_at(position), Some(i == 1));
                assert_eq!(menu.hit(position[0], position[1]), None);
            }
            menu.switch_garage(true);
            assert_eq!(menu.swatch(menu.left() + 10., 300.), None);
            assert_eq!(menu.count(), Part::ALL.len() + 1);
            for i in 0..menu.count() {
                let [x, y, w, h] = menu.row(i);
                assert!(y + h < 648.);
                for (offset, previous) in [(59., true), (20., false)] {
                    assert_eq!(menu.hit(x + w - offset, y + h * 0.5), Some(i));
                    assert_eq!(menu.reverse(x + w - offset), previous);
                }
            }
            menu.back();
            assert!(menu.page == Page::Garage && !menu.workshop && menu.selected == 0);
        }
        menu.back();
        assert_eq!(menu.page, Page::Main);
    }

    #[test]
    fn preview_frames_wheel_clear_of_the_menu_even_at_4_by_3() {
        let def = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
        let car = Car::spawn(103.);
        for aspect in [4. / 3., 16. / 9., 21. / 9.] {
            for part in Part::ALL {
                let mut preview = Inspection::default();
                preview.focus(Some(part), true, 1.);
                let view = preview.view(&car, &def, aspect, false);
                if matches!(part, Part::Rims | Part::Tires) {
                    let hub = car.pos + car.rot() * def.hub(0);
                    let q = view.matrix(aspect).project_point3(hub);
                    assert!((0.2..0.54).contains(&q.x) && q.y.abs() < 0.25);
                }
                for sign in [-1., 1.] {
                    preview.drag(12000. * sign, 12000. * sign);
                    preview.zoom(50. * sign);
                    let extreme = preview.view(&car, &def, aspect, false);
                    assert!(extreme.matrix(aspect).is_finite());
                    assert!(extreme.eye.y > car.pos.y + 0.19);
                }
                preview.reset();
                let restored = preview.view(&car, &def, aspect, true);
                assert_eq!(
                    (view.eye, view.aim, view.fov),
                    (restored.eye, restored.aim, restored.fov)
                );
            }
        }
    }
}
