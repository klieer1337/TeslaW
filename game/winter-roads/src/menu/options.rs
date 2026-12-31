use super::*;

impl Menu {
    pub fn has_slider(&self, s: &Settings, row: usize) -> bool {
        self.page == Page::Settings
            && match self.tab {
                1 => true,
                3 => s.sensitivity(row).is_some(),
                4 => row == 1,
                _ => false,
            }
    }

    pub fn drag_slider(&self, s: &mut Settings, row: usize, x: f32) {
        let t = self.slider_progress(x).clamp(0., 1.);
        match self.tab {
            1 => s.volume[row] = (t * 20.).round() as u8 * 5,
            3 => s.drag_sensitivity(row, t),
            4 => s.snow = (t * 10.).round() as u8,
            _ => {}
        }
    }

    pub fn language_rect(&self) -> Rect {
        [
            self.left() + self.table_width() - 159.,
            self.top() + 31.,
            159.,
            42.,
        ]
    }

    pub(super) fn options(&self, c: &mut Canvas, s: &Settings, sprint: bool) {
        let (x, y) = (self.left(), self.top());
        let lang = s.language;
        c.text([x, y + 27.], 48., -1.1, true, WHITE, lang.tr("Settings"));
        let rect = self.language_rect();
        let hot = !self.waiting && self.pointer.is_some_and(|p| contains(rect, p));
        panel(c, rect, RADIUS, if hot { LINE } else { RAISED });
        let [lx, ly, _, _] = rect;
        c.text(
            [lx + 13., ly + 10.],
            19.,
            0.,
            true,
            if hot { WHITE } else { FOCUS },
            "F1",
        );
        c.text(
            [lx + 45., ly + 9.],
            21.,
            0.,
            true,
            WHITE,
            lang.pick("English", "Русский"),
        );
        chevron(c, lx + 143., ly + 21., 1., DIM);
        let width = self.table_width();
        let compact = width < 480.;
        let mut cursor = x;
        c.rect([x, y + TAB_Y + TAB_H - 1., width, 1.], LINE);
        for (i, name) in TABS.iter().enumerate() {
            let [u, v, w, h] = self.tab_rect(i);
            let active = i == self.tab;
            let over = self.pointer.is_some_and(|p| contains([u, v, w, h], p));
            if active || over {
                c.rect([u, v + h - 3., w, 3.], if active { FOCUS } else { LINE });
            }
            let name = lang.tr(name);
            let size = if compact { 19. } else { BODY };
            let size = size.min((w - 8.) / c.measure(1., true, name));
            let advance = c.measure(size, true, name);
            cursor = c.text(
                [u + (w - advance) * 0.5, v + 5. + (BODY - size) * 0.5],
                size,
                0.,
                true,
                if active || over { WHITE } else { DIM },
                name,
            );
        }
        debug_assert!(cursor <= x + width);
        for (i, name) in ROWS[self.tab].iter().enumerate() {
            let [x, y, w, h] = self.row(i);
            let cy = y + h * 0.5;
            let sel = i == self.selected;
            let color = if sel { WHITE } else { DIM };
            let mark = if sel { FOCUS } else { DIM };
            if sel {
                let t = self.feedback(i);
                panel(
                    c,
                    [x, y + 1., w, h - 2.],
                    RADIUS,
                    mix(RAISED, LINE, 0.3 * t.abs()),
                );
                if self.waiting {
                    panel(c, [x, y + 1., w, h - 2.], RADIUS, BLUE);
                }
            } else if self.selected != i + 1 {
                c.rect([x + 12., y + h - 1., w - 24., 1.], alpha(LINE, 0.55));
            }
            c.text(
                [x + 14., cy - 12.],
                if self.tab == 2 {
                    19.
                } else if compact {
                    20.
                } else {
                    22.
                },
                0.,
                false,
                color,
                lang.tr(name),
            );
            let raw = s.label(self.tab, i);
            let label = if self.tab == 2 {
                raw.as_str()
            } else {
                lang.tr(&raw)
            };
            if self.tab == 2 {
                let binding = self.waiting && sel;
                let key = if binding {
                    lang.tr("Press a key")
                } else {
                    label
                };
                let column = if compact { 148. } else { 185. };
                let reserve = if binding { 48. } else { 12. };
                let font = 20_f32.min((column - reserve) / c.measure(1., true, key));
                if binding {
                    self.busy(c, x + w - 34., cy - 5., WHITE);
                }
                c.text(
                    [x + w - column, cy - font * 0.55],
                    font,
                    0.,
                    true,
                    if binding { WHITE } else { mark },
                    key,
                );
            } else if self.has_slider(s, i) {
                let (t, normal) = match self.tab {
                    1 => (s.volume[i] as f32 / 100., None),
                    4 => (s.snow as f32 / 10., None),
                    _ => {
                        let (v, min, max) = s.sensitivity(i).unwrap();
                        let progress = |v: u16| (v - min) as f32 / (max - min) as f32;
                        (progress(v), Some(progress(100)))
                    }
                };
                let (start, track_width) = self.track();
                meter(c, [start, cy - 2., track_width, 4.], t, mark);
                if let Some(t) = normal {
                    c.rect([start + track_width * t - 1., cy + 6., 2., 4.], DIM);
                }
                panel(
                    c,
                    [start + track_width * t - 4., cy - 9., 8., 18.],
                    3.,
                    WHITE,
                );
                c.text([x + w - 76., cy - 11.], BODY, 0., true, WHITE, label);
            } else if matches!(
                (self.tab, i),
                (0, 2 | 8) | (3, 0..=2 | 4 | 5 | 8 | 9 | 12) | (4, 3) | (HUD_TAB, _)
            ) {
                let on = raw == "On";
                let u = x + w - 60.;
                c.text([u - 48., cy - 11.], BODY, 0., false, color, label);
                panel(c, [u, cy - 11., 42., 22.], 6., if on { BLUE } else { LINE });
                panel(
                    c,
                    [u + if on { 23. } else { 3. }, cy - 8., 16., 16.],
                    4.,
                    WHITE,
                );
            } else {
                let dx = 2. * self.feedback(i);
                let left = x + w - if compact { 175. } else { 210. };
                let locked = s.locked(self.tab, i);
                if !locked {
                    chevron(c, left - dx, cy, -1., mark);
                    chevron(c, x + w - 24. + dx, cy, 1., mark);
                }
                let start = left + if compact { 16. } else { 24. };
                let limit = x + w - 39. - start;
                let font =
                    (if compact { 19. } else { BODY }).min(limit / c.measure(1., true, label));
                c.text(
                    [start, cy - font * 0.55],
                    font,
                    0.,
                    true,
                    if locked {
                        DIM
                    } else if sel {
                        FOCUS
                    } else {
                        WHITE
                    },
                    label,
                );
            }
        }
        if self.tab == HUD_TAB {
            let first = lang.pick(
                "F1 shows or hides all driving overlays.",
                "В пути F1 скрывает и возвращает панели.",
            );
            let second = lang.pick(
                "The in-car display stays on.",
                "Экран в салоне остаётся включённым.",
            );
            for (i, label) in [first, second].into_iter().enumerate() {
                let font = BODY.min((width - 20.) / c.measure(1., false, label));
                c.text(
                    [x + 12., y + 573. + i as f32 * 25.],
                    font,
                    0.,
                    false,
                    if i == 0 { FOCUS } else { DIM },
                    label,
                );
            }
        }
        if self.tab == 4 && sprint {
            icon(c, Icon::About, x + 23., y + 465., FOCUS);
            c.text(
                [x + 48., y + 439.],
                BODY,
                0.,
                true,
                WHITE,
                lang.pick("Sprint uses light snow.", "В спринте всегда слабый снег."),
            );
            c.text(
                [x + 48., y + 467.],
                BODY,
                0.,
                false,
                DIM,
                lang.pick(
                    "Weather changes apply to free drive.",
                    "Погода меняется в свободной езде.",
                ),
            );
        }
    }
}
