use super::*;
use glam::{Vec2, Vec3};

pub(super) const NOTICE_TIME: f32 = 2.2;

pub(super) struct DrivingNotice {
    pub(super) age: f32,
    icon: Icon,
    name: &'static str,
    value: &'static str,
    // Preserve the panel's opacity when changing modes in quick succession.
    opening: bool,
}

/// Project the read-only mesh bounds. Work relative to the car to retain precision at 8 km.
pub(super) fn project(
    c: &Canvas,
    mut view: engine_renderer::View,
    car: &Car,
    [min, max]: [Vec3; 2],
) -> Option<Rect> {
    view.eye -= car.pos;
    view.aim -= car.pos;
    let vp = view.matrix(c.width / c.height);
    let mut lo = Vec2::splat(f32::INFINITY);
    let mut hi = -lo;
    for x in [min.x, max.x] {
        for y in [min.y, max.y] {
            for z in [min.z, max.z] {
                let q = vp * (car.body() * Vec3::new(x, y, z)).extend(1.);
                if q.w <= 0.045 {
                    continue;
                }
                let p = Vec2::new((1. + q.x / q.w) * c.width, (1. - q.y / q.w) * c.height) * 0.5;
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
    }
    (hi.x >= 0. && hi.y >= 0. && lo.x < c.width && lo.y < c.height).then_some([
        lo.x - 10.,
        lo.y - 10.,
        hi.x - lo.x + 20.,
        hi.y - lo.y + 20.,
    ])
}

impl Menu {
    pub(super) fn clear(&self, [x, y, w, h]: Rect) -> bool {
        self.keep_clear
            .is_none_or(|[u, v, a, b]| x + w <= u || y + h <= v || x >= u + a || y >= v + b)
    }

    // The cockpit can be panned far enough for the screen to reach a top corner.
    // Select the first free position without changing the camera or the instrument layer.
    pub(super) fn free_slot(
        &self,
        [width, height]: [f32; 2],
        slots: &[[f32; 2]],
    ) -> Option<[f32; 2]> {
        slots
            .iter()
            .copied()
            .find(|&[x, y]| self.clear([x, y, width, height]))
    }

    pub(super) fn timer_position(&self, width: f32) -> [f32; 2] {
        self.free_slot([316., 222.], &[[EDGE, EDGE], [width - EDGE - 316., EDGE]])
            .unwrap_or([EDGE, 270.])
    }

    fn switches(&self, c: &mut Canvas, lang: Language, n: &crate::night::Night) {
        use crate::night::{Beam, Signal};
        let high = n.optics.high > 0.5;
        let signal = n.signal != Signal::Off;
        let show = n.feedback > 0.;
        if !(high || signal || n.heating || show) {
            return;
        }
        let width =
            24. + if show {
                150.
            } else if high {
                36.
            } else {
                0.
            } + if signal { 68. } else { 0. }
                + if n.heating { 36. } else { 0. };
        let left = (c.width - width) * 0.5;
        let bottom = c.height - EDGE - 38.;
        let Some([x, y]) = self.free_slot([width, 38.], &[[left, bottom], [left, bottom - 48.]])
        else {
            return;
        };
        panel(c, [x, y, width, 38.], RADIUS, DARK);
        let mut u = x + 28.;
        let cy = y + 19.;
        if signal {
            for (i, d) in [-1., 1.].into_iter().enumerate() {
                let active =
                    n.signal == Signal::Hazard || n.signal == [Signal::Left, Signal::Right][i];
                let color = if n.optics.blink[i] {
                    MINT
                } else if active {
                    alpha(MINT, 0.35)
                } else {
                    LINE
                };
                path(c, u, cy, &[[-9. * d, 0.], [9. * d, 0.]], 2.6, color);
                path(c, u, cy, &[[d, -7.], [9. * d, 0.], [d, 7.]], 2.6, color);
                u += 34.;
            }
        }
        if n.heating {
            path(
                c,
                u,
                cy,
                &[
                    [-12., -6.],
                    [-6., -8.],
                    [6., -8.],
                    [12., -6.],
                    [8., 8.],
                    [-8., 8.],
                    [-12., -6.],
                ],
                1.6,
                AMBER,
            );
            for k in [-4., 0., 4.] {
                path(
                    c,
                    u + k,
                    cy,
                    &[[-0.6, 5.], [0.6, 2.], [-0.6, -1.], [0.6, -4.]],
                    1.6,
                    AMBER,
                );
            }
            u += 36.;
        }
        if high || show {
            icon(
                c,
                Icon::Light,
                u,
                cy,
                if !n.lit {
                    DIM
                } else if high {
                    FOCUS
                } else {
                    MINT
                },
            );
        }
        if show {
            let label = match n.mode {
                Beam::Off => lang.pick("Off", "Выкл."),
                Beam::High => lang.pick("High beam", "Дальний"),
                Beam::Low => lang.pick("Low beam", "Ближний"),
                Beam::Auto => lang.pick("Auto", "Авто"),
            };
            c.text([u + 22., cy - 12.], 19., 0., true, WHITE, label);
        }
    }

    pub(super) fn hud(&self, c: &mut Canvas, s: &Settings, d: &Definition, dash: &Dashboard<'_>) {
        if s.hud.switches {
            self.switches(c, s.language, dash.night);
        }
        let car = dash.car;
        let y = c.height - EDGE - 122.;
        let on_screen = self
            .keep_clear
            .is_some_and(|[x, y, w, h]| x >= 0. && x + w < c.width && y >= 0. && y + h < c.height);
        let x = EDGE;
        let y = if self.clear([x, y - 119., 264., 241.]) {
            y
        } else {
            c.height * 0.5 - 61.
        };
        let show_speed = s.hud.speed && !on_screen && self.clear([x, y, 264., 122.]);
        if show_speed {
            panel(c, [x, y, 264., 122.], 8., DARK);
            let speed = car.speed().abs() * if s.imperial { 2.23694 } else { 3.6 };
            let text = format!("{speed:.0}");
            let end = c.text([x + 14., y - 2.], 78., -1.6, true, WHITE, &text);
            c.text(
                [end + 8., y + 40.],
                BODY,
                0.,
                true,
                DIM,
                s.language.tr(if s.imperial { "mph" } else { "km/h" }),
            );
            let reverse = car.speed() < -0.3;
            panel(
                c,
                [x + 210., y + 17., 36., 36.],
                5.,
                if reverse { AMBER } else { WHITE },
            );
            c.text(
                [x + 220., y + 21.],
                LABEL,
                0.,
                true,
                BASE,
                if reverse { "R" } else { "D" },
            );
            let kw = dash.kw;
            let fill = if kw < 0. { MINT } else { FOCUS };
            let power = if kw < 0. {
                kw / 80.
            } else {
                kw / d.trims[self.trim].power_kw
            };
            let at = x + 94.;
            let bar = if power < 0. { 76. } else { 152. } * power.clamp(-1., 1.);
            c.rect([x + 18., y + 76., 228., 4.], LINE);
            c.rect([at + bar.min(0.), y + 76., bar.abs(), 4.], fill);
            c.rect([at - 1., y + 73., 2., 10.], WHITE);
            c.text(
                [x + 18., y + 90.],
                19.,
                0.,
                true,
                if kw < 0. { MINT } else { WHITE },
                &format!("{} {}", kw.round() as i32, s.language.pick("kW", "кВт")),
            );
            c.text(
                [x + 104., y + 90.],
                19.,
                0.,
                false,
                DIM,
                &hour(dash.weather.hour),
            );
            c.text(
                [x + 161., y + 90.],
                19.,
                0.,
                false,
                DIM,
                &temperature(dash.weather.temp, s.imperial),
            );
            if s.hud.switches && dash.night.lit {
                icon(
                    c,
                    Icon::Light,
                    x + 233.,
                    y + 101.,
                    if dash.night.optics.high > 0.5 {
                        FOCUS
                    } else {
                        MINT
                    },
                );
            }
        }
        // Collapse the space left by a hidden speedometer.
        let y = if show_speed { y } else { c.height - EDGE + 7. };
        let show_lane = s.hud.lane && s.assist && self.clear([x, y - 41., 145., 34.]);
        if show_lane {
            panel(c, [x, y - 41., 145., 34.], RADIUS, DARK);
            icon(c, Icon::Road, x + 21., y - 24., MINT);
            c.text(
                [x + 42., y - 35.],
                19.,
                0.,
                true,
                WHITE,
                s.language.tr("Lane assist"),
            );
        }
        if s.hud.damage && car.hit.serial != 0 && car.hit.age < 3.2 {
            let fade = motion::notice(car.hit.age, 3.2 - car.hit.age, 0.4);
            let mut top = y - if show_lane { 119. } else { 78. };
            if !self.clear([x, top, 244., 68.]) {
                top = 250.;
            }
            let left = if self.clear([x, top, 244., 68.]) {
                x
            } else {
                c.width - EDGE - 244.
            };
            damage::summary(c, car, left, top, fade, s.language);
        }
        if s.route {
            route::draw(self, c, car, dash.traffic, dash.weather, dash.sprint, s);
        }
        if s.hud.timing
            && let Some(run) = dash.sprint
        {
            timing::draw(self, c, s, run, -car.pos.z, dash.camera);
        }
    }

    pub fn notify(&mut self, icon: Icon, name: &'static str, value: &'static str) {
        let opening = self
            .driving_notice
            .as_ref()
            .is_none_or(|n| n.age > NOTICE_TIME - motion::FADE);
        self.driving_notice = Some(DrivingNotice {
            age: 0.,
            icon,
            name,
            value,
            opening,
        });
    }

    pub fn driving_status(&self, c: &mut Canvas, lang: Language, forward_cabin: bool) {
        let Some(n) = &self.driving_notice else {
            return;
        };
        if forward_cabin && matches!(n.icon, Icon::Wiper | Icon::Light) {
            return;
        }
        let fade = motion::notice(
            if n.opening { n.age } else { motion::HOVER },
            NOTICE_TIME - n.age,
            motion::FADE,
        );
        let name = lang.tr(n.name);
        let value = lang.tr(n.value);
        let value_x = (60. + c.measure(BODY, false, name)).max(132.);
        let min_width = if matches!(n.icon, Icon::Snow) {
            268_f32
        } else {
            204.
        };
        let width = min_width.max(value_x + c.measure(BODY, true, value) + 16.);
        let center = (c.width - width) * 0.5;
        let Some([x, y]) = self.free_slot(
            [width, 42.],
            &[
                [center, 91.],
                [center, 142.],
                [c.width - EDGE - width, 201.],
                [EDGE, 265.],
            ],
        ) else {
            return;
        };
        panel(c, [x, y, width, 42.], RADIUS, alpha(DARK, fade));
        icon(c, n.icon, x + 24., y + 21., alpha(FOCUS, fade));
        c.text([x + 48., y + 10.], BODY, 0., false, alpha(DIM, fade), name);
        c.text(
            [x + value_x, y + 10.],
            BODY,
            0.,
            true,
            alpha(WHITE, fade),
            value,
        );
    }

    pub(super) fn busy(&self, c: &mut Canvas, x: f32, y: f32, ink: engine_renderer::ui::Color) {
        for i in 0..3 {
            let u = if self.reduced {
                0.
            } else {
                motion::sweep(self.busy_time, i)
            };
            let left = x + i as f32 * 7. + u;
            let top = y - 2. * u;
            c.strip(
                [[left, top], [left + 3., top]],
                [[left - 5., top + 10.], [left - 2., top + 10.]],
                alpha(ink, 0.45 + 0.55 * u),
            );
        }
    }

    pub(super) fn stats(&self, c: &mut Canvas, dash: &Dashboard<'_>, lang: Language) {
        let timer = self.page == Page::Drive && dash.sprint.is_some();
        let right = c.width - EDGE - 222.;
        let (x, alt) = if self.left() > 100. || (timer && self.timer_position(c.width)[0] > EDGE) {
            (EDGE, right)
        } else {
            (right, EDGE)
        };
        let other_y = if timer { 260. } else { EDGE };
        let Some([x, y]) = self.free_slot(
            [222., 66.],
            &[[x, EDGE], [x, 168.], [alt, other_y], [x, 270.]],
        ) else {
            return;
        };
        panel(c, [x, y, 222., 66.], RADIUS, DARK);
        let fps = dash.fps;
        if fps <= 0. {
            c.text(
                [x + 16., y + 20.],
                BODY,
                0.,
                true,
                WHITE,
                lang.pick("Measuring FPS", "Замер FPS"),
            );
            self.busy(c, x + 184., y + 28., FOCUS);
            return;
        }
        c.text(
            [x + 16., y + 7.],
            BODY,
            0.,
            true,
            WHITE,
            &format!("{fps:.0} fps    DX12"),
        );
        c.text(
            [x + 16., y + 34.],
            19.,
            0.,
            false,
            DIM,
            &format!(
                "{:.2} {}    {:.0}% {}",
                1000. / fps.max(1.),
                lang.pick("ms", "мс"),
                dash.car.slip() * 100.,
                lang.pick("slip", "скольж.")
            ),
        );
    }
}

// Use concise, recognizable names for the finite space in driving prompts.
pub(super) fn key(s: &Settings, i: usize) -> String {
    let key = s.label(2, i);
    let short = key
        .trim_start_matches("Arrow")
        .trim_start_matches("Digit")
        .replace("Left", "L")
        .replace("Right", "R")
        .replace("Control", "Ctrl")
        .replace("Numpad", "Num");
    if let Some(dir) = key.strip_prefix("Arrow") {
        return dir.to_string();
    }
    if short.len() > 9 {
        return format!("{}.", &short[..8]);
    }
    short
}
