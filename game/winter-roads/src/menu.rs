mod damage;
mod garage;
mod hud;
mod options;
mod route;
mod screens;
mod timing;
use crate::i18n::Language;
use crate::motion::{self, ease};
use crate::ui::*;
use crate::{settings::*, sprint::Sprint};
use engine_core::{Car, Definition, Driver, Weather};
use engine_renderer::ui::Canvas;
use winit::keyboard::KeyCode;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_hitboxes_and_sliders_follow_compact_and_mirrored_panels() {
        let mut m = Menu::default();
        m.go(Page::Settings);
        m.cabin = true;
        let mut s = Settings::default();
        for width in [386., 474., 560.] {
            m.panel_width = width;
            for x in [24., 1280. - width - 24.] {
                for top in [0., 120.] {
                    m.offset = [x, top];
                    for tab in 0..TABS.len() {
                        let [u, v, w, h] = m.tab_rect(tab);
                        assert_eq!(m.tab_at([u + w * 0.5, v + h * 0.5]), Some(tab));
                        m.select_tab(tab);
                        for row in 0..m.count() {
                            let [u, v, w, h] = m.row(row);
                            assert_eq!(m.hit(u + w - 1., v + h * 0.5), Some(row));
                            assert!(v + h <= top + 648.);
                        }
                    }
                    m.select_tab(1);
                    let (u, w) = m.track();
                    assert!(u > x + 190. && w >= 88. && u + w < x + width);
                    for (t, value) in [(-0.2, 0), (0.5, 50), (1.2, 100)] {
                        m.drag_slider(&mut s, 0, u + w * t);
                        assert_eq!(s.volume[0], value);
                    }
                }
            }
        }
    }

    #[test]
    fn reduced_motion_preserves_focus_and_geometry() {
        let mut menu = Menu {
            reduced: true,
            ..Menu::default()
        };
        menu.go(Page::Garage);
        let r = menu.row(0);
        menu.pointer(Some([r[0] + 8., r[1] + 8.]));
        menu.press();
        menu.tick(0.05);
        assert_eq!(menu.feedback(0), 0.);
        menu.tick(0.3);
        assert_eq!(menu.row(0), r);
        assert_eq!(menu.transition, 1.);
        assert_eq!(menu.press, 0.);
        assert!(ease(0.25) < ease(0.5) && ease(0.5) < ease(0.75));
    }
    #[test]
    fn swatches_follow_garage_transition_and_persist() {
        let mut m = Menu::default();
        assert_eq!(m.swatch(78., 300.), None);
        m.go(Page::Garage);
        for t in [0., 0.5, 1.] {
            m.transition = t;
            for i in 0..PAINT.len() {
                let x = m.left() + i as f32 * CHIP_STEP + 12.;
                assert_eq!(m.swatch(x, 300.), Some(i));
                assert_eq!(m.hit(x, 300.), Some(0));
            }
            assert_eq!(m.swatch(m.left() - 8., 300.), None);
            assert_eq!(m.swatch(m.left(), CHIP_Y + 44.), None);
        }
        let s = Settings {
            paint: 8,
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&json).unwrap().paint, 8);
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().paint, 0);
    }
    #[test]
    fn bindings_swap_and_persist() {
        let mut s = Settings::default();
        let mut menu = Menu::default();
        menu.bind(&mut s, KeyCode::KeyD);
        let copy: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(copy.binds[0], KeyCode::KeyD);
        assert_eq!(copy.binds[3], KeyCode::KeyW);
    }
    #[test]
    fn older_settings_load_and_records_round_trip_per_trim() {
        let mut s: Settings = serde_json::from_str(r#"{"assist":true,"weather":7}"#).unwrap();
        assert!(
            s.assist
                && s.route
                && s.steering == engine_core::Steering::Race
                && s.sprint_bests.is_empty()
        );
        s.edit(3, 6, 1);
        assert_eq!(s.label(3, 6), "Guided");
        s.edit(3, 6, 1);
        assert_eq!(s.label(3, 6), "Direct");
        s.sprint_bests
            .insert("Dual motor".into(), [2000, 4000, 6100]);
        s.sprint_bests
            .insert("Rear drive".into(), [2300, 4500, 7300]);
        s.edit(3, 5, 1);
        let copy: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(copy.weather, 7);
        assert!(!copy.route);
        assert_eq!(s.sprint_bests, copy.sprint_bests);
    }
    #[test]
    fn paused_settings_return_to_pause() {
        let mut m = Menu::default();
        m.go(Page::Drive);
        m.back();
        m.go(Page::Settings);
        m.back();
        assert_eq!(m.page, Page::Paused);
        m.back();
        assert_eq!(m.page, Page::Drive);
        assert!(!m.paused);
    }
    #[test]
    fn all_controls_are_clickable_above_the_footer() {
        let mut m = Menu::default();
        m.go(Page::Settings);
        m.tab = 2;
        for i in 0..KEYS.len() {
            assert_eq!(m.hit(95., 169. + m.row_height() * i as f32), Some(i));
        }
        assert_eq!(m.hit(95., 635.), None);
    }
    #[test]
    fn every_setting_is_editable() {
        for (tab, rows) in ROWS.iter().enumerate() {
            if tab == 2 {
                continue;
            }
            for i in 0..rows.len() {
                let mut s = Settings::default();
                if s.locked(tab, i) {
                    let native = s.label(tab, i);
                    s.edit(tab, i, 1);
                    assert_eq!(native, s.label(tab, i));
                    s.window_mode = WindowMode::Windowed;
                    s.screen = crate::video::Screen::fixture();
                }
                let before = s.label(tab, i);
                s.edit(tab, i, 1);
                assert_ne!(before, s.label(tab, i));
                s.edit(tab, i, -1);
                assert_eq!(before, s.label(tab, i));
            }
        }
    }
    #[test]
    fn garage_and_finish_keyboard_match_pointer() {
        let mut menu = Menu::default();
        menu.go(Page::Garage);
        menu.nav(-1);
        assert_eq!(menu.selected, 3);
        assert_eq!(menu.hit(145., 589.), Some(3));
        assert_eq!(menu.hit(145., 516.), Some(2));
        menu.go(Page::Finish);
        assert_eq!(menu.hit(105., 540.), Some(0));
        assert_eq!(menu.hit(105., 599.), Some(1));
        menu.nav(-1);
        assert_eq!(menu.selected, 1);
    }
}

const CHIP_STEP: f32 = 34.;
const CHIP_Y: f32 = 284.;
const COLUMN: f32 = 340.;
const TABLE: f32 = 560.;
const TRACK_OFFSET: f32 = 292.;
const TRACK_WIDTH: f32 = 176.;
const TAB_Y: f32 = 95.;
const TAB_H: f32 = 42.;
const SETTINGS_Y: f32 = 150.;
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Page {
    #[default]
    Main,
    Garage,
    Settings,
    About,
    Drive,
    Paused,
    Finish,
}
pub struct Dashboard<'a> {
    pub car: &'a Car,
    pub camera: engine_renderer::View,
    pub kw: f32,
    pub traffic: &'a [Driver],
    pub weather: Weather,
    pub night: &'a crate::night::Night,
    pub fps: f32,
    pub sprint: Option<&'a Sprint>,
}
#[derive(Default)]
pub struct Menu {
    pub page: Page,
    pub selected: usize,
    pub trim: usize,
    pub workshop: bool,
    pub inspection: garage::Inspection,
    pub tab: usize,
    pub paused: bool,
    pub waiting: bool,
    pub transition: f32,
    pub show_stats: bool,
    pub reduced: bool,
    pub cabin: bool,
    pub tablet: Option<[glam::Vec3; 2]>,
    keep_clear: Option<Rect>,
    offset: [f32; 2],
    panel_width: f32,
    pointer: Option<[f32; 2]>,
    hover: f32,
    press: f32,
    pub save_error: f32,
    busy_time: f32,
    driving_notice: Option<hud::DrivingNotice>,
}

impl Menu {
    pub fn new() -> Self {
        Self {
            reduced: motion::reduced(),
            ..Self::default()
        }
    }
    pub fn tick(&mut self, dt: f32) {
        self.busy_time = (self.busy_time + dt).rem_euclid(3. * motion::PAGE);
        self.transition = (self.transition + dt / motion::PAGE).min(1.);
        self.press = (self.press - dt / 0.1).max(0.);
        self.hover = (self.hover + dt / motion::HOVER).min(1.);
        self.save_error = (self.save_error - dt).max(0.);
        if let Some(notice) = &mut self.driving_notice {
            notice.age += dt;
            if notice.age >= hud::NOTICE_TIME {
                self.driving_notice = None;
            }
        }
    }
    pub fn viewport(&mut self, c: &Canvas, cabin: bool, camera: engine_renderer::View, car: &Car) {
        self.cabin = cabin;
        self.keep_clear = if cabin {
            self.tablet
                .and_then(|bounds| hud::project(c, camera, car, bounds))
        } else {
            None
        };
        self.offset = [64., (c.height - 720.) * 0.5];
        self.panel_width = TABLE;
        if let Some([x, _, w, _]) = self.keep_clear
            && matches!(self.page, Page::Settings | Page::Finish)
        {
            let right = c.width - x - w;
            let available = x.max(right);
            let margin = ((available - 410.) * 0.5).clamp(12., 36.);
            self.panel_width = (available - 2. * margin).clamp(386., TABLE);
            let width = if self.page == Page::Settings {
                self.panel_width
            } else {
                392.
            };
            self.offset[0] = if x < right {
                c.width - width - margin
            } else {
                margin
            };
        }
    }
    pub fn tablet_bounds(&self) -> Option<Rect> {
        self.keep_clear
    }
    fn table_width(&self) -> f32 {
        if self.panel_width > 0. {
            self.panel_width
        } else {
            TABLE
        }
    }
    fn track(&self) -> (f32, f32) {
        let w = self.table_width();
        let start = (TRACK_OFFSET - (TABLE - w) * 0.55).max(204.);
        (
            self.left() + start,
            w - start - (TABLE - TRACK_OFFSET - TRACK_WIDTH),
        )
    }
    fn left(&self) -> f32 {
        let x = if self.offset[0] == 0. {
            64.
        } else {
            self.offset[0]
        };
        x - if self.reduced || self.cabin {
            0.
        } else {
            16. * (1. - ease(self.transition))
        }
    }
    fn top(&self) -> f32 {
        self.offset[1]
    }
    pub fn pointer(&mut self, p: Option<[f32; 2]>) {
        if self.pointer.and_then(|[x, y]| self.hit(x, y)) != p.and_then(|[x, y]| self.hit(x, y)) {
            self.hover = 0.;
        }
        self.pointer = p;
    }
    pub fn press(&mut self) {
        self.press = 1.;
    }
    fn feedback(&self, i: usize) -> f32 {
        if self.selected != i {
            return 0.;
        }
        let active = self.pointer.is_some_and(|[x, y]| self.hit(x, y) == Some(i));
        if self.reduced {
            0.
        } else {
            (if active { ease(self.hover) } else { 0. }) - 2. * self.press
        }
    }
    pub fn slider_progress(&self, x: f32) -> f32 {
        let (start, width) = self.track();
        (x - start) / width
    }
    pub fn tab_at(&self, p: [f32; 2]) -> Option<usize> {
        if self.page != Page::Settings {
            return None;
        }
        (0..TABS.len()).find(|&i| contains(self.tab_rect(i), p))
    }
    fn tab_rect(&self, i: usize) -> Rect {
        let w = self.table_width() / TABS.len() as f32;
        [self.left() + w * i as f32, self.top() + TAB_Y, w, TAB_H]
    }
    pub fn select_tab(&mut self, i: usize) {
        self.tab = i;
        self.selected = 0;
        self.press = 0.;
    }
    pub fn footer_rect(&self, c: &Canvas) -> Rect {
        [self.left() - 6., c.height - 72., 126., 46.]
    }
    pub fn reverse(&self, x: f32) -> bool {
        (self.page == Page::Settings && x < self.left() + self.table_width() - 115.)
            || (self.page == Page::Garage && x < self.left() + COLUMN - 38.)
    }
    pub fn swatch(&self, x: f32, y: f32) -> Option<usize> {
        if self.page != Page::Garage || self.workshop {
            return None;
        }
        (0..PAINT.len()).find(|&i| contains(self.chip_rect(i), [x, y]))
    }
    fn chip_rect(&self, i: usize) -> Rect {
        [
            self.left() + i as f32 * CHIP_STEP,
            self.top() + CHIP_Y,
            CHIP_STEP,
            36.,
        ]
    }
    fn row_height(&self) -> f32 {
        match self.tab {
            2 => 25.4,
            HUD_TAB => 50.,
            // Gameplay has one compact assist row more than the original
            // profile. Keep the whole tab inside the 648 px safe area.
            3 => 36.,
            1 | 4 => 64.,
            _ => 44.,
        }
    }
    pub(crate) fn row(&self, i: usize) -> Rect {
        let n = i as f32;
        let (y, w, h) = match self.page {
            Page::Main => (320. + n * 60., COLUMN, 54.),
            Page::Paused => (273. + n * 60., COLUMN, 54.),
            Page::Garage if self.workshop => {
                if i < Part::ALL.len() {
                    (216. + n * 66., COLUMN, 64.)
                } else {
                    (562., COLUMN, 56.)
                }
            }
            Page::Garage => match i {
                0 => (209., COLUMN, 114.),
                1 => (337., COLUMN, 72.),
                2 => (453., COLUMN, 68.),
                _ => (535., COLUMN, 70.),
            },
            Page::Settings => (
                SETTINGS_Y + self.row_height() * n,
                self.table_width(),
                self.row_height(),
            ),
            Page::Finish => (519. + n * 56., COLUMN, 50.),
            Page::About => (530., COLUMN, 52.),
            Page::Drive => unreachable!(),
        };
        [self.left(), self.top() + y, w, h]
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.count()).find(|&i| contains(self.row(i), [x, y]))
    }
    pub fn go(&mut self, p: Page) {
        self.driving_notice = None;
        self.selected = 0;
        self.waiting = false;
        self.page = p;
        self.workshop = false;
        self.inspection = Default::default();
        if p == Page::Drive {
            self.paused = false;
        }
        self.transition = 0.;
        self.press = 0.;
        self.pointer = None;
    }
    pub fn back(&mut self) {
        use Page::*;
        if self.waiting {
            self.waiting = false;
            return;
        }
        match self.page {
            Drive => {
                self.paused = true;
                self.go(Paused);
            }
            Paused => self.go(Drive),
            Garage if self.workshop => self.switch_garage(false),
            Settings if self.paused => self.go(Paused),
            _ => self.go(Main),
        }
    }
    pub fn count(&self) -> usize {
        match self.page {
            Page::Settings => ROWS[self.tab].len(),
            Page::About => 1,
            Page::Garage if self.workshop => Part::ALL.len() + 1,
            Page::Garage => 4,
            Page::Finish => 2,
            Page::Drive => 0,
            _ => 3,
        }
    }
    pub fn nav(&mut self, d: i32) {
        self.selected = (self.selected as i32 + d).rem_euclid(self.count() as i32) as usize;
    }
    pub fn bind(&mut self, s: &mut Settings, key: KeyCode) {
        if matches!(
            key,
            KeyCode::Escape | KeyCode::F1 | KeyCode::F3 | KeyCode::F12
        ) {
            return;
        }
        if let Some(idx) = s.binds.iter().position(|k| *k == key) {
            s.binds.swap(idx, self.selected);
        } else {
            s.binds[self.selected] = key;
        }
        self.waiting = false;
    }

    pub fn clear_notice(&mut self) {
        self.driving_notice = None;
    }

    pub fn draw(&self, c: &mut Canvas, s: &Settings, d: &Definition, dash: Dashboard<'_>) {
        use Page::*;
        if self.page == Drive && !s.hud.visible {
            return;
        }
        if self.page != Drive {
            self.backdrop(c);
        }
        match self.page {
            Main => self.main_screen(c, s.language),
            Garage => self.garage(c, s, d),
            Paused => self.pause_screen(c, s, &dash),
            Settings => self.options(c, s, dash.sprint.is_some()),
            About => self.credits(c, s.language),
            Drive => self.hud(c, s, d, &dash),
            Finish => {
                if let Some(run) = dash.sprint {
                    timing::results(c, self.left(), self.top(), run, s.language);
                }
                self.action(c, 0, Icon::Retry, s.language.tr("Retry"), None);
                self.action(c, 1, Icon::Garage, s.language.tr("Garage"), None);
            }
        }
        if self.page != Drive {
            self.footer(c, s);
        }
        if self.show_stats {
            self.stats(c, &dash, s.language);
        }
        if self.save_error > 0. && self.page != Finish {
            let center = (c.width - 426.) * 0.5;
            let Some([x, y]) = self.free_slot(
                [426., 46.],
                &[[center, 18.], [center, c.height - 172.], [center, 160.]],
            ) else {
                return;
            };
            let a = motion::notice(4. - self.save_error, self.save_error, motion::FADE);
            panel(c, [x, y, 426., 46.], RADIUS, alpha(DARK, a));
            icon(c, Icon::Warning, x + 24., y + 23., alpha(RED, a));
            c.text(
                [x + 48., y + 12.],
                19.,
                0.,
                true,
                alpha(WHITE, a),
                s.language.pick(
                    "Save failed. Check access to settings.json.",
                    "Не удалось записать settings.json.",
                ),
            );
        }
    }
}
