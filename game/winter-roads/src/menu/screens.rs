use super::*;

impl Menu {
    pub(super) fn backdrop(&self, c: &mut Canvas) {
        let x = self.left();
        let wide = self.page == Page::Settings;
        let width = if wide {
            TABLE + 40.
        } else if matches!(self.page, Page::Finish | Page::About) {
            420.
        } else {
            COLUMN + 12.
        };
        let dark = alpha(BASE, if wide { 0.96 } else { 0.94 });
        let edge = alpha(BASE, if wide { 0.96 } else { 0.67 });
        // Only the working edge needs a scrim. The rest of the 3D view stays at scene exposure.
        let feather = if wide { 108. } else { 290. };
        if self.cabin {
            let span = if wide { self.table_width() } else { 392. };
            let margin = if x > 100. { c.width - x - span } else { x };
            let (start, end) = if x > 100. {
                (x - margin, c.width)
            } else {
                (0., x + span + margin)
            };
            c.rect([start, 0., end - start, c.height], alpha(BASE, 0.96));
        } else {
            c.gradient([0., 0., x + width, c.height], dark, edge);
            c.gradient([x + width, 0., feather, c.height], edge, alpha(BASE, 0.));
        }
        if !wide {
            brand(c, x, 44.);
        }
    }

    pub(super) fn action(
        &self,
        c: &mut Canvas,
        i: usize,
        kind: Icon,
        label: &str,
        detail: Option<&str>,
    ) {
        let [x, y, w, h] = self.row(i);
        let selected = self.selected == i;
        let feedback = self.feedback(i);
        let (bg, fg) = if selected {
            (
                mix(SURFACE, RAISED, (-feedback * 0.12).clamp(0., 1.)),
                WHITE,
            )
        } else {
            (
                if self.page == Page::Garage {
                    alpha(RAISED, 0.72)
                } else {
                    alpha(BASE, 0.)
                },
                DIM,
            )
        };
        let cy = y + h * 0.5;
        if bg[3] > 0. {
            panel(c, [x, y, w, h], RADIUS, bg);
        }
        if selected {
            c.rect([x, y + 9., 3., h - 18.], FOCUS);
        }
        icon(c, kind, x + 28., cy, fg);
        let ty = cy - if detail.is_some() { 24. } else { 13. };
        c.text([x + 56., ty], LABEL, -0.25, true, fg, label);
        if let Some(text) = detail {
            c.text(
                [x + 56., cy + 3.],
                SMALL,
                0.,
                false,
                if selected { WHITE } else { DIM },
                text,
            );
        }
        if selected {
            arrow(c, x + w - 30. + 3. * feedback, cy, fg);
        }
    }

    pub(super) fn main_screen(&self, c: &mut Canvas, lang: Language) {
        let (x, y) = (self.left(), self.top());
        c.text([x - 4., y + 201.], 84., -2.8, true, WHITE, "Nordpass");
        self.action(c, 0, Icon::Garage, lang.tr("Garage"), None);
        self.action(c, 1, Icon::Settings, lang.tr("Settings"), None);
        self.action(c, 2, Icon::About, lang.tr("About"), None);
    }

    pub(super) fn pause_screen(&self, c: &mut Canvas, s: &Settings, dash: &Dashboard<'_>) {
        let (x, y) = (self.left(), self.top());
        let lang = s.language;
        let title_y = if dash.sprint.is_some() { 130. } else { 170. };
        c.text(
            [x - 3., y + title_y],
            74.,
            -2.,
            true,
            WHITE,
            lang.tr("Paused"),
        );
        if let Some(run) = dash.sprint {
            c.text(
                [x, y + 216.],
                BODY,
                0.,
                true,
                DIM,
                &format!(
                    "{}     {}",
                    lang.tr("Nordpass Sprint"),
                    crate::sprint::clock(run.total())
                ),
            );
            c.text(
                [x, y + 242.],
                SMALL,
                0.,
                false,
                DIM,
                &format!(
                    "{}   {}",
                    hud::key(s, 7),
                    lang.pick("Restart while driving", "Начать заново во время заезда")
                ),
            );
        }
        self.action(c, 0, Icon::Play, lang.tr("Resume"), None);
        self.action(c, 1, Icon::Settings, lang.tr("Settings"), None);
        self.action(c, 2, Icon::Home, lang.tr("Main menu"), None);
        if dash.car.damage > 0. {
            damage::summary(c, dash.car, x, y + 511., 1., lang);
        }
    }

    pub(super) fn garage(&self, c: &mut Canvas, s: &Settings, d: &Definition) {
        let (x, y) = (self.left(), self.top());
        let lang = s.language;
        let trim = &d.trims[self.trim];
        c.text([x - 2., y + 105.], TITLE, -1.5, true, WHITE, &d.name);
        c.text(
            [x, y + 168.],
            BODY,
            0.,
            false,
            DIM,
            &format!(
                "{}     {:.0} {}",
                lang.pick("Electric sport sedan", "Электроседан"),
                trim.power_kw,
                lang.pick("kW", "кВт")
            ),
        );
        let (route_en, route_ru) = s.career.route_section().name();
        c.text(
            [x, y + 195.],
            SMALL,
            0.,
            true,
            FOCUS,
            &format!(
                "{}    {} cr    {} {}",
                lang.pick(route_en, route_ru),
                s.career.credits,
                s.career.deliveries,
                lang.pick("deliveries", "рейса")
            ),
        );
        for (i, (label, value)) in [("Paint", PAINT[s.paint].0), ("Drivetrain", &trim.name)]
            .into_iter()
            .enumerate()
        {
            let [x, y, w, _] = self.row(i);
            let active = self.selected == i;
            let col = if active { FOCUS } else { DIM };
            let mid = y + 48.;
            c.text([x, y + 4.], 19., 0., true, col, lang.tr(label));
            c.text([x, mid - 16.], 28., -0.35, true, WHITE, lang.tr(value));
            let delta = self.feedback(i) * 2.;
            chevron(c, x + w - 58. - delta, mid, -1., col);
            chevron(c, x + w - 17. + delta, mid, 1., col);
            if active {
                c.rect([x + w - 76., mid + 17., 76., 2.], col);
            }
        }
        for (i, (_, rgb)) in PAINT.iter().enumerate() {
            let [u, v, _, _] = self.chip_rect(i);
            let selected = i == s.paint;
            let hot = self
                .pointer
                .is_some_and(|[x, y]| self.swatch(x, y) == Some(i));
            let rim = if selected {
                WHITE
            } else if hot {
                FOCUS
            } else {
                LINE
            };
            panel(c, [u, v + 2., 31., 31.], 5., rim);
            let [r, g, b] = rgb.map(|v| v.powf(1. / 2.2));
            if selected {
                panel(c, [u + 2., v + 4., 27., 27.], 4., BASE);
            }
            let inset = if selected { 4. } else { 1. };
            panel(
                c,
                [
                    u + inset,
                    v + 2. + inset,
                    31. - inset * 2.,
                    31. - inset * 2.,
                ],
                3.,
                [r, g, b, 1.],
            );
        }
        c.text([x, y + 438.], 19., 0., true, DIM, "Nordpass");
        self.action(c, 2, Icon::Road, lang.tr("Free drive"), None);
        let best = s.sprint_bests.get(&trim.name);
        self.action(
            c,
            3,
            Icon::Flag,
            lang.tr("Sprint"),
            Some(&timing::garage(best, s.imperial, lang)),
        );
    }

    pub(super) fn credits(&self, c: &mut Canvas, lang: Language) {
        let (x, y) = (self.left(), self.top());
        c.text([x - 2., y + 137.], TITLE, -1.5, true, WHITE, "Winter Roads");
        c.text(
            [x, y + 204.],
            BODY,
            0.,
            true,
            DIM,
            &format!("Winter Engine    v{}", env!("CARGO_PKG_VERSION")),
        );
        c.text(
            [x, y + 255.],
            BODY,
            0.,
            false,
            WHITE,
            lang.pick(
                "Free drive and sprint in the Alps.",
                "Свободная езда и спринт в Альпах.",
            ),
        );
        c.text(
            [x, y + 283.],
            BODY,
            0.,
            false,
            WHITE,
            lang.pick(
                "Vehicle tuning is approximate.",
                "Характеристики машины примерные.",
            ),
        );
        c.rect([x, y + 341., 374., 1.], LINE);
        c.text(
            [x, y + 369.],
            LABEL,
            -0.3,
            true,
            WHITE,
            lang.pick("Tesla M3 by wintrez", "Модель Tesla M3 от wintrez"),
        );
        for (i, line) in [
            "Sketchfab    /    CC BY 4.0",
            lang.pick(
                "Adapted rig and materials for the game.",
                "Модель адаптирована для игры.",
            ),
            lang.pick(
                "Source and license links in CREDITS.md",
                "Источник и лицензия в CREDITS.md",
            ),
        ]
        .iter()
        .enumerate()
        {
            c.text([x, y + 408. + i as f32 * 27.], BODY, 0., false, DIM, line);
        }
        self.action(c, 0, Icon::Home, lang.tr("Main menu"), None);
    }

    pub(super) fn footer(&self, c: &mut Canvas, s: &Settings) {
        let lang = s.language;
        let x = self.left();
        let y = c.height - 62.;
        let over = self
            .pointer
            .is_some_and(|p| contains(self.footer_rect(c), p));
        if over {
            panel(c, self.footer_rect(c), RADIUS, RAISED);
        }
        let back = match self.page {
            _ if self.waiting => "Cancel",
            Page::Main => "Exit",
            Page::Paused => "Resume",
            Page::Finish => "Garage",
            _ => "Back",
        };
        let next = hint(c, x, y, "Esc", lang.tr(back));
        match self.page {
            Page::Main => {
                hint(c, x + 156., y, "Enter", lang.tr("Select"));
            }
            Page::Garage | Page::Paused => {
                let u = c.width - 486.;
                panel(c, [u - 18., y - 10., 476., 48.], RADIUS, DARK);
                let label = if self.page == Page::Garage {
                    lang.pick("or drag to rotate", "или мышь")
                } else {
                    lang.pick("or drag to inspect", "или мышь")
                };
                let a = hint(c, u, y, "Q E", label);
                let b = hint(c, a, y, lang.tr("Wheel"), lang.tr("Zoom"));
                hint(c, b, y, lang.tr("RMB"), lang.tr("Reset"));
            }
            Page::Settings if !self.waiting => {
                let slider = self.has_slider(s, self.selected);
                let narrow = self.table_width() < 525.;
                let a = hint(c, next, y, "Tab", lang.tr("Cycle"));
                if slider {
                    let b = hint(c, a, y, lang.tr("Drag"), lang.tr("Adjust"));
                    if !narrow && s.sensitivity(self.selected).is_some() && self.tab == 3 {
                        hint(c, b, y, lang.tr("RMB"), lang.tr("Reset"));
                    }
                } else if self.tab == 2 {
                    hint(c, a, y, "Enter", lang.tr("Rebind"));
                } else {
                    hint(c, a, y, "A D", lang.tr("Change"));
                }
            }
            Page::Settings => {
                c.text(
                    [x + 126., y + 2.],
                    20.,
                    0.,
                    true,
                    DIM,
                    if self.table_width() < 490. {
                        lang.pick("Used keys swap actions.", "Клавиши поменяются.")
                    } else {
                        lang.pick(
                            "Used keys swap actions. F3, F12 reserved.",
                            "Клавиши поменяются. F3 и F12 заняты.",
                        )
                    },
                );
            }
            _ => {}
        }
    }
}
