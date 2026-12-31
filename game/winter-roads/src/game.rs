mod ui_qa;
use crate::{
    benchmark::{Benchmark, COUNT, WARMUP},
    camera::{Photo, Rig},
    features,
    menu::{Dashboard, Menu, Page},
    settings::*,
    sprint::{self, Sprint},
    ui::Icon,
};
use engine_audio::Audio;
use engine_core::{Definition, PRESETS, Simulation, Weather};
use engine_renderer::{Frame, Renderer};
use std::{collections::HashSet, path::PathBuf, sync::Arc, time::Instant};
pub use ui_qa::qa_size;
use winit::{dpi::PhysicalSize, keyboard::KeyCode, window::Window};

pub struct Game {
    pub window: Arc<Window>,
    pub gfx: Renderer,
    pub menu: Menu,
    pub keys: HashSet<KeyCode>,
    turns: TurnKeys,
    controller: crate::controller::Controller,
    pub settings: Settings,
    pub quit: bool,
    dragging: bool,
    slider: Option<usize>,
    pub mouse: [f32; 2],
    pub next: Instant,
    config: PathBuf,
    def: Definition,
    sim: Simulation,
    rig: Rig,
    photo: Option<Photo>,
    wipers: engine_core::Wipers,
    audio: Option<Audio>,
    night: crate::night::Night,
    weather: Weather,
    overtake_notice_cooldown: f32,
    frame: usize,
    time: f32,
    last: Instant,
    sample: Instant,
    frames: u32,
    fps: f32,
    smoke: bool,
    ui_qa: bool,
    capture: bool,
    drive_time: f32,
    displayed_kw: f32,
    sprint: Option<Sprint>,
    benchmark: Option<Benchmark>,
    highway_tick: usize,
    frozen_check: Option<[f32; 5]>,
}
impl Game {
    pub fn new(
        window: Arc<Window>,
        gfx: Renderer,
        def: Definition,
        settings: Settings,
        config: PathBuf,
        smoke: bool,
    ) -> Self {
        let weather = settings.sky();
        let night = crate::night::Night::new(settings.adaptive_lights, weather);
        let sim = Simulation::new(def.clone(), weather);
        let audio = match Audio::new(&def) {
            Ok(a) => {
                eprintln!("Kira | audio device online");
                Some(a)
            }
            Err(e) => {
                eprintln!("Kira unavailable: {e}");
                None
            }
        };
        let now = Instant::now();
        let mut menu = Menu::new();
        menu.trim = settings.drivetrain % def.trims.len();
        Self {
            window,
            gfx,
            settings,
            config,
            smoke,
            ui_qa: smoke && std::env::args().any(|a| a == "--ui-qa"),
            menu,
            keys: HashSet::new(),
            turns: TurnKeys::default(),
            controller: Default::default(),
            quit: false,
            dragging: false,
            slider: None,
            mouse: [0.; 2],
            next: now,
            def,
            sim,
            rig: Rig::default(),
            photo: None,
            wipers: Default::default(),
            audio,
            night,
            weather,
            overtake_notice_cooldown: 0.,
            frame: 0,
            highway_tick: 0,
            frozen_check: None,
            time: 0.,
            last: now,
            sample: now,
            frames: 0,
            fps: 0.,
            capture: false,
            drive_time: 0.,
            displayed_kw: 0.,
            sprint: None,
            benchmark: std::env::args()
                .any(|a| a == "--bench")
                .then(Benchmark::default),
        }
    }
    fn save(&mut self) -> bool {
        if !self.smoke
            && let Err(e) = std::fs::write(
                &self.config,
                serde_json::to_string_pretty(&self.settings).unwrap(),
            )
        {
            eprintln!("Save settings: {e}");
            self.menu.save_error = 4.;
            return false;
        }
        true
    }
    fn start_drive(&mut self, timed: bool) {
        self.wipers = Default::default();
        self.overtake_notice_cooldown = 0.;
        self.photo = None;
        self.dragging = false;
        self.sprint = timed.then(|| {
            let trim = &self.def.trims[self.menu.trim].name;
            Sprint::new(self.settings.sprint_bests.get(trim).copied())
        });
        self.weather = if timed {
            sprint::conditions()
        } else {
            self.settings.sky()
        };
        self.night = crate::night::Night::new(self.settings.adaptive_lights, self.weather);
        self.sim = Simulation::new(self.def.clone(), self.weather);
        self.rig.reset();
        self.menu.paused = false;
        self.menu.go(Page::Drive);
        self.drive_time = 0.;
        self.displayed_kw = 0.;
        self.turns = TurnKeys::default();
        self.keys.clear();
    }
    fn leave_drive(&mut self, page: Page) {
        self.wipers = Default::default();
        self.photo = None;
        self.sprint = None;
        self.weather = self.settings.sky();
        self.night = crate::night::Night::new(self.settings.adaptive_lights, self.weather);
        self.sim = Simulation::new(self.def.clone(), self.weather);
        self.menu.paused = false;
        self.menu.go(page);
    }
    fn back(&mut self) {
        if self.menu.page == Page::Finish {
            self.leave_drive(Page::Garage);
        } else {
            self.menu.back();
        }
    }
    fn sound(&mut self) {
        if let Some(a) = &mut self.audio {
            a.click(self.settings.volume);
        }
    }
    pub fn pause(&mut self) {
        self.photo = None;
        self.turns = TurnKeys::default();
        self.keys.clear();
        self.end_drag();
        if self.menu.page == Page::Drive && !self.smoke {
            self.menu.back();
        }
    }
    pub fn end_drag(&mut self) {
        self.dragging = false;
        if self.slider.take().is_some() {
            self.save();
        }
    }
    fn slider_row(&self) -> Option<usize> {
        if self.menu.page != Page::Settings {
            return None;
        }
        let row = self.menu.hit(self.mouse[0], self.mouse[1])?;
        self.menu.has_slider(&self.settings, row).then_some(row)
    }
    fn camera_input(&self, dx: f32, dy: f32) -> (f32, f32) {
        let gain = self.settings.mouse_sensitivity as f32 * 0.01;
        (
            dx * gain,
            dy * gain * if self.settings.invert_y { -1. } else { 1. },
        )
    }
    pub fn console_open(&self) -> bool {
        self.menu.page == Page::Drive
            && self.photo.is_none()
            && self.rig.mode == 1
            && self.keys.contains(&KeyCode::Tab)
            && !self.settings.binds.contains(&KeyCode::Tab)
            && !self.keys.contains(&self.settings.binds[12])
    }
    pub fn touch_console(&mut self) {
        use engine_renderer::{ConsoleAction::*, ConsolePage};
        let Some(action) = self.gfx.console_action(self.sim.car(), self.mouse) else {
            return;
        };
        let panel = &mut self.gfx.console;
        match action {
            Trip => {
                panel.page = if panel.page == ConsolePage::Trip {
                    ConsolePage::Map
                } else {
                    ConsolePage::Trip
                };
            }
            Map => panel.page = ConsolePage::Map,
            Expand => panel.toggle_scene(),
            Lights => self
                .night
                .power(self.settings.adaptive_lights, self.weather),
            Defrost => self.night.heating ^= true,
            Dome => self.night.dome_on ^= true,
            Wipers => self.wipers.select(self.wipers.mode()),
            Wiper(mode) => self.wipers.select(mode),
            Assist => {
                self.settings.assist ^= true;
                self.save();
            }
        }
        self.sound();
    }
    pub fn free_look(&mut self, dx: f32, dy: f32) {
        if self.console_open() {
            return;
        }
        if self.menu.page == Page::Drive {
            let (dx, dy) = self.camera_input(dx, dy);
            if let Some(photo) = &mut self.photo {
                photo.motion(dx, dy);
            } else {
                self.rig.mouse_motion(dx, dy);
            }
        }
    }
    pub fn pin_view(&mut self, pressed: bool) {
        self.rig.dragging_view(pressed && self.photo.is_none());
    }
    pub fn zoom(&mut self, lines: f32) {
        if self.console_open() {
            return;
        }
        if let Some(photo) = &mut self.photo {
            photo.zoom(lines);
        } else if self.menu.workshop {
            self.menu.inspection.zoom(lines);
        } else if let Some(row) = self.slider_row() {
            self.settings
                .edit(self.menu.tab, row, lines.round().clamp(-8., 8.) as i32);
            self.preview_weather();
            self.save();
        } else if matches!(self.menu.page, Page::Drive | Page::Garage | Page::Paused) {
            self.rig.zoom(lines, self.menu.page == Page::Drive);
        }
    }
    pub fn center_view(&mut self) {
        if let Some(photo) = &mut self.photo {
            photo.reset();
        } else if self.menu.workshop {
            self.menu.inspection.reset();
        } else if self.menu.tab == 3
            && let Some(row) = self.slider_row()
        {
            self.end_drag();
            self.settings.reset_sensitivity(row);
            self.save();
        } else if matches!(self.menu.page, Page::Drive | Page::Garage | Page::Paused) {
            self.rig.recenter(self.menu.page == Page::Drive);
        }
    }
    pub fn move_mouse(&mut self, x: f32, y: f32) {
        let size = self.window.inner_size();
        let scale = (size.width as f32 / 1280.)
            .min(size.height as f32 / 720.)
            .max(0.01);
        let x = x / scale;
        let y = y / scale;
        if let Some(row) = self.slider {
            self.mouse = [x, y];
            self.menu.drag_slider(&mut self.settings, row, x);
            self.preview_weather();
            return;
        }
        if self.dragging && matches!(self.menu.page, Page::Garage | Page::Paused) {
            let (dx, dy) = self.camera_input(x - self.mouse[0], y - self.mouse[1]);
            if self.menu.workshop {
                self.menu.inspection.drag(dx, dy);
            } else {
                self.rig.drag_menu(dx, dy, self.menu.page == Page::Paused);
            }
        }
        self.mouse = [x, y];
        if self.menu.page != Page::Drive && !self.dragging && !self.menu.waiting {
            self.menu.pointer(Some(self.mouse));
        }
        // Keep the first click after pausing accurate, even if the hidden pointer moved.
        if self.menu.page != Page::Drive
            && !self.menu.waiting
            && !self.dragging
            && let Some(i) = self.menu.hit(x, y)
        {
            self.menu.selected = i;
        }
    }
    pub fn click(&mut self) {
        if self.menu.waiting {
            if crate::ui::contains(self.menu.footer_rect(&self.gfx.ui), self.mouse) {
                self.back();
                self.sound();
            }
            return;
        }
        let [x, y] = self.mouse;
        self.menu.press();
        if self.menu.page == Page::Settings
            && crate::ui::contains(self.menu.language_rect(), self.mouse)
        {
            self.toggle_language();
            return;
        }
        if let Some(workshop) = self.menu.garage_tab_at(self.mouse) {
            self.menu.switch_garage(workshop);
            self.sound();
            return;
        }
        if let Some(paint) = self.menu.swatch(x, y) {
            self.menu.selected = 0;
            self.settings.paint = paint;
            self.sound();
            self.save();
            return;
        }
        if let Some(tab) = self.menu.tab_at(self.mouse) {
            self.menu.select_tab(tab);
            self.sound();
            return;
        }
        if self.menu.page != Page::Drive
            && crate::ui::contains(self.menu.footer_rect(&self.gfx.ui), self.mouse)
        {
            if self.menu.page == Page::Main {
                self.quit = true;
            } else {
                self.back();
                self.sound();
            }
            return;
        }
        if let Some(i) = self.menu.hit(x, y) {
            self.menu.selected = i;
            if self.slider_row().is_some() {
                let progress = self.menu.slider_progress(x);
                if (-0.04..=1.04).contains(&progress) {
                    self.slider = Some(i);
                    self.menu.drag_slider(&mut self.settings, i, x);
                    self.preview_weather();
                } else {
                    self.activate(if progress < 0. { -1 } else { 1 });
                }
                return;
            }
            let reverse = self.menu.reverse(x);
            self.activate(if reverse { -1 } else { 1 });
        } else if matches!(self.menu.page, Page::Garage | Page::Paused) {
            self.dragging = true;
        }
    }
    fn toggle_language(&mut self) {
        self.settings.language.toggle();
        self.sound();
        self.save();
    }
    fn preview_weather(&mut self) {
        if self.menu.tab == 4 && self.sprint.is_none() {
            self.drive_time = 0.;
            self.weather = self.settings.sky();
        }
    }
    fn activate(&mut self, d: i32) {
        use Page::*;
        self.sound();
        let i = self.menu.selected;
        match self.menu.page {
            Main => {
                self.menu.paused = false;
                self.menu.go([Garage, Settings, About][i]);
            }
            Garage if self.menu.workshop => {
                if let Some(part) = Part::ALL.get(i) {
                    part.change(&mut self.settings, d);
                    self.save();
                } else {
                    self.menu.switch_garage(false);
                }
            }
            Garage => match i {
                0 => {
                    self.settings.paint =
                        (self.settings.paint as i32 + d).rem_euclid(PAINT.len() as i32) as usize;
                    self.save();
                }
                1 => {
                    self.menu.trim = (self.menu.trim as i32 + d)
                        .rem_euclid(self.def.trims.len() as i32)
                        as usize;
                    self.settings.drivetrain = self.menu.trim;
                    self.save();
                }
                _ => self.start_drive(i == 3),
            },
            Finish if i == 0 => self.start_drive(true),
            Finish => self.leave_drive(Garage),
            Settings => {
                if self.menu.tab == 2 {
                    self.menu.waiting = true;
                    return;
                }
                let s = &mut self.settings;
                s.edit(self.menu.tab, i, d);
                if (self.menu.tab, i) == (3, 12) {
                    self.night.set_mode(
                        if s.adaptive_lights {
                            crate::night::Beam::Auto
                        } else {
                            crate::night::Beam::Low
                        },
                        self.weather,
                    );
                }
                if self.menu.tab == 0 {
                    if i == 0 && s.full {
                        s.full = false;
                        crate::launch::apply_borderless(&self.window, false).ok();
                    }
                    if i == 1 {
                        crate::launch::apply_borderless(&self.window, s.full).ok();
                    }
                    if (i == 0 || i == 1) && !s.full {
                        let (w, h) = RES[s.resolution];
                        let _ = self.window.request_inner_size(PhysicalSize::new(w, h));
                    }
                }
                self.preview_weather();
                self.save();
            }
            About => self.menu.back(),
            Paused => match i {
                0 => self.menu.go(Drive),
                1 => self.menu.go(Settings),
                _ => self.leave_drive(Main),
            },
            Drive => (),
        }
    }
    pub fn repeat(&mut self, k: KeyCode) {
        if let Some(photo) = &mut self.photo {
            photo.repeat(k);
        }
    }
    pub fn key(&mut self, k: KeyCode, down: bool) {
        use KeyCode::*;
        use Page::*;
        if !down {
            self.keys.remove(&k);
            return;
        }
        // Keep releases for held pedals, but never feed photo controls back into the car.
        if let Some(photo) = &mut self.photo {
            match k {
                Escape | F2 => self.photo = None,
                F12 => self.capture = true,
                _ => photo.adjust(k),
            }
            return;
        }
        if self.menu.page == Drive && k == F2 && !self.settings.binds.contains(&F2) {
            self.turns = TurnKeys::default();
            self.rig.dragging_view(false);
            self.photo = Some(Photo::new(self.weather, self.night.lit));
            return;
        }
        if !self.keys.insert(k) {
            return;
        }
        if self.slider.is_some() {
            self.end_drag();
        }
        if self.menu.page != Drive {
            self.menu.pointer(None);
        }
        if k == Escape {
            self.turns = TurnKeys::default();
            if self.menu.page == Main {
                self.quit = true;
            } else {
                self.back();
                self.sound();
            }
            return;
        }
        if k == F1 && self.menu.page == Drive {
            self.settings.hud.visible ^= true;
            self.menu.clear_notice();
            self.save();
            return;
        }
        if k == KeyM
            && self.menu.page == Drive
            && self.rig.mode == 1
            && !self.settings.binds.contains(&k)
        {
            self.gfx.console.toggle_scene();
            return;
        }
        if k == F3 {
            self.menu.show_stats ^= true;
            return;
        }
        if k == F12 {
            self.capture = true;
            return;
        }
        if self.menu.waiting {
            self.menu.bind(&mut self.settings, k);
            self.save();
            return;
        }
        if self.menu.page == Drive {
            match self.settings.binds.iter().position(|v| *v == k) {
                Some(2 | 3) => self.turns.press(k),
                Some(5) => self
                    .night
                    .power(self.settings.adaptive_lights, self.weather),
                Some(13) => self
                    .night
                    .cycle(self.settings.adaptive_lights, self.weather),
                Some(i @ 14..=16) => {
                    use crate::night::Signal::*;
                    self.night
                        .indicate([Left, Right, Hazard][i - 14], self.sim.car());
                    if let Some(a) = &mut self.audio {
                        a.relay(
                            self.settings.volume,
                            self.night.optics.blink.contains(&true),
                            self.rig.mode == 1,
                        );
                    }
                }
                Some(17) => {
                    self.night.heating ^= true;
                    self.sound();
                }
                Some(18) => {
                    self.night.dome_on ^= true;
                    self.sound();
                }
                Some(11) => {
                    self.wipers.cycle();
                    self.menu
                        .notify(Icon::Wiper, "Wipers", self.wipers.mode().label());
                }
                Some(6) => self.rig.next_mode(),
                Some(7) if self.sprint.is_some() => self.start_drive(true),
                Some(7) => {
                    self.turns = TurnKeys::default();
                    self.sim.reset();
                    self.rig.reset();
                    self.displayed_kw = 0.;
                }
                Some(8) if self.sprint.is_none() => {
                    self.drive_time = 0.;
                    self.settings.edit(4, 0, 1);
                    self.menu
                        .notify(Icon::Snow, "Weather", PRESETS[self.settings.weather]);
                    self.weather = self.settings.sky();
                    self.save();
                }
                _ => (),
            }
            return;
        }
        match k {
            F1 if self.menu.page == Settings => self.toggle_language(),
            ArrowUp | KeyW => self.menu.nav(-1),
            ArrowDown | KeyS => self.menu.nav(1),
            Tab if self.menu.page == Garage => {
                self.menu.switch_garage(!self.menu.workshop);
                self.sound();
            }
            Tab if self.menu.page == Settings => {
                self.menu.select_tab((self.menu.tab + 1) % TABS.len());
            }
            ArrowRight | KeyD if matches!(self.menu.page, Settings | Garage) => self.activate(1),
            ArrowLeft | KeyA if matches!(self.menu.page, Settings | Garage) => self.activate(-1),
            Enter | Space => self.activate(1),
            _ => (),
        }
    }
    fn tap(&mut self, k: KeyCode) {
        self.key(k, true);
        self.key(k, false);
    }
    fn script(&mut self) -> Option<&'static str> {
        use KeyCode::*;
        match self.frame {
            24 => return Some("main"),
            25 => {
                self.tap(ArrowDown);
                self.tap(Enter);
                self.tap(ArrowDown);
                self.tap(ArrowDown);
                self.tap(Enter);
            }
            47 => return Some("settings"),
            48 => {
                self.tap(Escape);
                self.tap(Enter);
                self.tap(ArrowRight);
                self.key(KeyE, true);
            }
            68 => {
                self.mouse = [76. + 8. * 32. + 12., 299.];
                self.click();
                assert_eq!(self.settings.paint, 8);
                return Some("garage-color");
            }
            69 => {
                for _ in 0..3 {
                    self.tap(ArrowRight);
                }
                assert_eq!(self.settings.paint, 1);
            }
            75 => {
                self.key(KeyE, false);
                return Some("garage");
            }
            76 => {
                self.tap(ArrowDown);
                self.tap(ArrowDown);
                self.tap(Enter);
                self.key(KeyW, true);
            }
            158 => return Some("drive"),
            161 => self.tap(KeyC),
            162 => return Some("cockpit"),
            163 => self.key(KeyE, true),
            179 => return Some("cockpit-right"),
            181 => {
                self.key(KeyE, false);
                self.tap(KeyC);
                self.tap(KeyF);
            }
            198 => return Some("hood"),
            201 => self.tap(KeyC),
            218 => return Some("bumper"),
            220 => {
                self.tap(KeyC);
                self.key(KeyW, false);
                self.tap(KeyF);
                self.tap(KeyF);
                self.tap(KeyF);
            }
            246 => return Some("storm"),
            247 => {
                self.tap(Escape);
                self.tap(ArrowDown);
                self.tap(Enter);
            }
            248 => {
                self.tap(ArrowUp);
                self.tap(ArrowRight);
                assert_eq!(self.settings.shadows, 0);
            }
            251 => {
                self.tap(ArrowRight);
                assert_eq!(self.settings.shadows, 1);
            }
            254 => {
                self.tap(ArrowRight);
                assert_eq!(self.settings.shadows, 2);
            }
            258 => {
                self.tap(Escape);
                self.tap(Escape);
            }
            266 => {
                eprintln!(
                    "Drive checkpoint | {:?} | {:.1} m | {:.1} km/h",
                    self.menu.page,
                    self.sim.car().distance,
                    self.sim.car().speed() * 3.6
                );
                assert!(self.menu.page == Page::Drive && self.sim.car().distance > 8.);
                self.settings.weather = 2;
                self.settings.hour = 16;
                self.weather = self.settings.sky();
                self.settings.paint = 0;
                self.key(KeyW, true);
            }
            283 => return Some("traffic"),
            284 => {
                self.free_look(1100., -265.);
                self.zoom(1.);
                self.pin_view(true);
            }
            295 => return Some("orbit-side"),
            296 => self.free_look(1058., 350.),
            310 => return Some("orbit-front"),
            311 => {
                self.pin_view(false);
                self.center_view();
            }
            298 => {
                self.tap(KeyL);
                self.key(KeyD, true);
            }
            314 => {
                self.key(KeyD, false);
                self.tap(KeyL);
            }
            324 => return Some("turn"),
            325 => {
                self.key(KeyD, true);
                for _ in 0..270 {
                    self.update_drive(1. / 60.);
                    if self.sim.car().hit.serial != 0 {
                        break;
                    }
                }
                self.key(KeyD, false);
                self.key(KeyW, false);
                self.key(KeyS, true);
                let c = self.sim.car();
                assert!(c.damage > 0. && c.hit.rail && c.dents.sides[2] > 0.);
                eprintln!(
                    "Impact | {:.1} m/s | {:.1}% | {:?}",
                    c.hit.strength,
                    c.damage * 100.,
                    c.dents
                );
            }
            329 => return Some("impact"),
            332 => {
                self.tap(Escape);
                self.key(KeyE, true);
            }
            343 => return Some("inspect"),
            344 => {
                self.key(KeyE, false);
                self.tap(Escape);
            }
            346 => {
                self.key(KeyS, false);
                self.tap(KeyR);
                let c = self.sim.car();
                assert_eq!(c.damage, 0.);
                assert_eq!(c.hit.serial, 0);
                assert_eq!(c.dents.sides, [0.; 4]);
                self.tap(Escape);
                self.tap(ArrowDown);
                self.tap(ArrowDown);
                self.tap(Enter);
                self.tap(ArrowDown);
                self.tap(ArrowDown);
                self.tap(Enter);
            }
            364 => return Some("about"),
            365 => {
                assert_eq!(self.menu.page, Page::About);
                self.tap(Escape);
                let [x, y, _, h] = self.menu.row(1);
                self.mouse = [x + 40., y + h * 0.5];
                self.click();
                assert_eq!(self.menu.page, Page::Settings);
                self.tap(Tab);
                self.tap(Tab);
                self.tap(Enter);
                self.tap(KeyI);
                assert_eq!(self.settings.binds[0], KeyI);
                self.tap(Tab);
                self.tap(ArrowUp);
                self.tap(ArrowUp);
                self.tap(ArrowUp);
                self.tap(ArrowLeft);
                assert_eq!(self.settings.steering_sensitivity, 95);
                self.tap(ArrowRight);
            }
            378 => {
                let [_, y, _, h] = self.menu.row(7);
                self.mouse = [445., y + h * 0.5];
                self.click();
                assert!(self.slider.is_some());
                let size = self.window.inner_size();
                let scale = (size.width as f32 / 1280.).min(size.height as f32 / 720.);
                self.move_mouse(570. * scale, (y + h * 0.5) * scale);
                self.end_drag();
                assert_eq!(self.settings.mouse_sensitivity, 300);
                self.zoom(-1.);
                assert_eq!(self.settings.mouse_sensitivity, 295);
                self.center_view();
                assert_eq!(self.settings.mouse_sensitivity, 100);
                let [_, y, _, h] = self.menu.row(10);
                self.mouse = [470., y + h * 0.5];
                self.click();
                self.end_drag();
                assert!(self.settings.steering_sensitivity > 100);
                self.center_view();
                assert_eq!(self.settings.steering_sensitivity, 100);
                assert_eq!(self.settings.steering, engine_core::Steering::Race);
            }
            380 => return Some("handling"),
            381 => {
                self.tap(Tab);
                self.tap(ArrowRight);
                self.tap(Escape);
                let [x, y, _, h] = self.menu.row(0);
                self.mouse = [x + 40., y + h * 0.5];
                self.click();
                self.mouse = [142., 516.];
                self.click();
                assert_eq!(self.menu.page, Page::Drive);
                self.key(KeyI, true);
            }
            420 => {
                assert!(self.sim.car().distance > 0.3);
                self.key(KeyI, false);
                self.tap(Escape);
                self.tap(ArrowUp);
                self.tap(Enter);
                self.tap(Enter);
                self.tap(ArrowUp);
                assert_eq!(self.menu.page, Page::Garage);
                assert_eq!(self.menu.selected, 3);
                self.settings.assist = true;
            }
            440 => return Some("sprint-garage"),
            441 => self.tap(Enter),
            461 => {
                assert!(self.sprint.as_ref().unwrap().waiting());
                assert_eq!(self.sim.drivers()[0].s, 76.);
                self.tap(KeyF);
                assert_eq!(self.weather.hour, sprint::conditions().hour);
                return Some("sprint-start");
            }
            462 => self.key(KeyI, true),
            492 => self.tap(Escape),
            504 => {
                assert_eq!(self.sprint.as_ref().unwrap().total(), 50);
                self.tap(Escape);
                self.tap(KeyR);
                assert!(self.sprint.as_ref().unwrap().waiting());
            }
            505.. if self.sprint.is_none() => return self.highway_script(),
            505.. => return self.sprint_script(),
            _ => (),
        }
        None
    }
    // Exercise the full route without requiring a GPU readback for every simulated frame.
    fn sprint_script(&mut self) -> Option<&'static str> {
        assert!(self.frame < 830, "Sprint did not finish in time");
        if self.menu.page == Page::Finish {
            if self.menu.transition >= 1. {
                let run = self.sprint.as_ref().unwrap();
                let splits = run.splits;
                assert!(run.new_best());
                eprintln!("Nordpass Sprint {splits:?} | retry");
                self.tap(KeyCode::Enter);
                let retry = self.sprint.as_ref().unwrap();
                assert!(retry.waiting() && retry.previous == Some(splits));
                self.settings.weather = 1;
                self.settings.hour = 13;
                self.settings.assist = false;
                self.settings.abs = true;
                assert_eq!(self.settings.steering, engine_core::Steering::Race);
                self.menu.trim = 0;
                self.start_drive(false);
                self.key(KeyCode::KeyI, true);
            } else if (0.85..0.91).contains(&self.menu.transition) {
                return Some("sprint-finish");
            }
            return None;
        }
        let before = -self.sim.car().pos.z;
        for _ in 0..23 {
            self.key(KeyCode::KeyI, self.sim.car().speed() < 14.5);
            self.update_drive(1. / 60.);
            if self.menu.page == Page::Finish {
                break;
            }
        }
        let after = -self.sim.car().pos.z;
        [
            (410., "sprint-split"),
            (615., "sprint-ice"),
            (705., "sprint-frozen"),
            (1110., "sprint-final"),
        ]
        .into_iter()
        .find(|(s, _)| before < *s && *s <= after + 0.3)
        .map(|(_, name)| name)
    }
    // Accelerate in actual traffic, pass the first driver, return inside and
    // look sideways while crossing the ice. KeyI is the remapped accelerator.
    fn highway_script(&mut self) -> Option<&'static str> {
        if self.highway_tick >= 1242 {
            return self.arcade_script();
        }
        let mut capture = None;
        for step in 0..6 {
            self.highway_tick += 1;
            let tick = self.highway_tick;
            // Recorded keyboard intervals for the bend. No lane assistance.
            self.key(KeyCode::KeyD, (300..320).contains(&tick));
            self.key(
                KeyCode::KeyA,
                matches!(tick, 373..=404 | 500..=513 | 584..=600 |
                660..=679 | 737..=796 | 843..=859 | 925..=945 |
                1010..=1031 | 1090..=1108),
            );
            match tick {
                708 => {
                    assert!(engine_core::road::offset(self.sim.car().pos) > 4.5);
                    capture = Some("overtake");
                }
                1032 => capture = Some("highway"),
                1081 => {
                    self.free_look(768., -74.);
                    self.zoom(2.);
                }
                1176 => capture = Some("highway-orbit"),
                1182 => self.center_view(),
                1242 => {
                    let car = self.sim.car();
                    eprintln!(
                        "Race complete | {:.1} km/h | {:.1} m | damage {:.3}",
                        car.speed() * 3.6,
                        car.distance,
                        car.damage
                    );
                    assert!(car.speed() * 3.6 > 215. && car.damage == 0. && -car.pos.z > 730.);
                    assert!(
                        (engine_core::road::offset(car.pos) - engine_core::road::INNER).abs() < 0.8
                    );
                    capture = Some("highway-return");
                }
                _ => (),
            }
            if step < 5 {
                self.update_drive(1. / 60.);
            }
        }
        capture
    }
    // Continue the same drive, still on full throttle, through two passes.
    fn arcade_script(&mut self) -> Option<&'static str> {
        use engine_core::{Steering, road};
        const END: usize = 1242 + 306;
        if self.highway_tick >= END {
            let state = [
                self.time,
                self.sim.car().distance,
                self.sim.drivers()[0].s,
                self.weather.hour,
                self.drive_time,
            ];
            if let Some(frozen) = self.frozen_check {
                assert_eq!(state, frozen, "world advanced while taking a photo");
            }
            self.highway_tick += 1;
            return match self.highway_tick - END {
                1 => {
                    self.frozen_check = Some(state);
                    self.tap(KeyCode::F2);
                    self.photo.as_mut().unwrap().weather = Weather::new(0, 16.75, 1.);
                    self.free_look(215., 18.);
                    self.zoom(1.);
                    Some("photo")
                }
                2 => {
                    self.tap(KeyCode::ArrowRight);
                    self.tap(KeyCode::KeyQ);
                    self.tap(KeyCode::KeyG);
                    self.tap(KeyCode::KeyD);
                    self.repeat(KeyCode::KeyD);
                    self.tap(KeyCode::F12);
                    assert_eq!(self.photo.as_ref().unwrap().weather.hour, 17.);
                    assert!(self.capture);
                    Some("photo-clean")
                }
                3 => Some("photo-grid"),
                4 => {
                    self.tap(KeyCode::F2);
                    assert!(self.photo.is_none());
                    self.tap(KeyCode::F2);
                    self.tap(KeyCode::Escape);
                    assert!(self.photo.is_none() && self.menu.page == Page::Drive);
                    eprintln!(
                        "Photo mode | time, distance and traffic frozen | F2 and Esc resumed"
                    );
                    self.frozen_check = None;
                    self.settings.dynamic = false;
                    self.start_drive(false);
                    self.rig.mode = 1;
                    self.weather = Weather::new(7, 11., 1.);
                    self.tap(KeyCode::KeyB);
                    assert_eq!(self.wipers.mode(), engine_core::WiperMode::Intermittent);
                    self.tap(KeyCode::KeyB);
                    assert_eq!(self.wipers.mode(), engine_core::WiperMode::Frequent);
                    self.tap(KeyCode::KeyB);
                    assert_eq!(self.wipers.mode(), engine_core::WiperMode::Slow);
                    None
                }
                30 => Some("wipers-cabin"),
                31 => {
                    self.tap(KeyCode::KeyB);
                    assert_eq!(self.wipers.mode(), engine_core::WiperMode::Fast);
                    self.tap(KeyCode::KeyB);
                    assert_eq!(self.wipers.mode(), engine_core::WiperMode::Off);
                    assert!(self.wipers.moving());
                    None
                }
                104 => {
                    assert!(!self.wipers.moving());
                    Some("wipers-parked")
                }
                105 => {
                    self.tap(KeyCode::KeyB);
                    assert_eq!(self.wipers.mode(), engine_core::WiperMode::Auto);
                    eprintln!("Wipers | AUTO I II III IIII OFF | parked and restarted");
                    self.weather = Weather::new(0, 15., 0.);
                    self.key(self.settings.binds[12], true);
                    Some("pedals-rest")
                }
                106 => {
                    self.key(self.settings.binds[0], true);
                    None
                }
                125 => {
                    assert_eq!(self.sim.car().cabin.pedals(), glam::Vec2::X);
                    assert!(self.sim.car().speed() > 0.5);
                    Some("pedals-drive")
                }
                126 => {
                    self.key(self.settings.binds[12], false);
                    Some("fob-drive")
                }
                143 => {
                    self.key(self.settings.binds[0], false);
                    self.key(self.settings.binds[1], true);
                    self.key(self.settings.binds[12], true);
                    None
                }
                151 => {
                    assert_eq!(self.sim.car().cabin.pedals(), glam::Vec2::Y);
                    Some("pedals-stop")
                }
                152 => {
                    self.key(self.settings.binds[1], false);
                    self.key(self.settings.binds[12], false);
                    Some("fob-brake")
                }
                167 => {
                    assert_eq!(self.sim.car().cabin.pedals(), glam::Vec2::ZERO);
                    self.quit = true;
                    eprintln!("Cabin | pedal camera, throttle, service brake, release");
                    None
                }
                _ => None,
            };
        }
        let mut capture = None;
        for step in 0..6 {
            self.highway_tick += 1;
            let tick = self.highway_tick - 1242;
            if tick == 1 {
                self.settings.edit(3, 6, -1);
                assert_eq!(self.settings.steering, Steering::Arcade);
            }
            self.key(KeyCode::KeyD, (1..52).contains(&tick));
            self.key(KeyCode::KeyA, (163..214).contains(&tick));
            if matches!(tick, 54 | 132 | 216 | 306) {
                let car = self.sim.car();
                let x = road::offset(car.pos);
                eprintln!(
                    "Arcade {tick} | {:.1} km/h | {:.1} m | x={x:.2} | damage {:.3}",
                    car.speed() * 3.6,
                    car.distance,
                    car.damage
                );
                assert!(car.damage == 0. && car.speed() * 3.6 > 200.);
                capture = Some(match tick {
                    54 => "arcade-change",
                    132 => {
                        assert!((x - road::OUTER).abs() < 0.8);
                        "arcade-pass"
                    }
                    216 => "arcade-return",
                    _ => {
                        assert!((x - road::INNER).abs() < 0.8);
                        "arcade-straight"
                    }
                });
            }
            if step < 5 {
                self.update_drive(1. / 60.);
            }
        }
        capture
    }

    fn update_drive(&mut self, dt: f32) {
        let s = &self.settings;
        if self.sprint.is_none() && s.dynamic {
            self.drive_time += dt;
            let target = (s.weather + (self.drive_time / 85.) as usize) % PRESETS.len();
            self.weather.advance(
                dt,
                Weather::new(target, self.weather.hour, s.snow as f32 / 10.),
            );
        }
        let last = self.night.optics.blink;
        let level = match self.wipers.mode() {
            engine_core::WiperMode::Off => -0.3,
            engine_core::WiperMode::Auto => 0.,
            engine_core::WiperMode::Intermittent => 0.25,
            engine_core::WiperMode::Frequent => 0.5,
            engine_core::WiperMode::Slow => 0.75,
            engine_core::WiperMode::Fast => 1.,
        };
        self.night.optics.stalk += (level - self.night.optics.stalk) * (1. - (-dt * 12.).exp());
        self.night
            .update(dt, self.weather, self.sim.car(), &self.sim.drivers());
        if self.night.optics.blink != last
            && let Some(audio) = &mut self.audio
        {
            audio.relay(
                s.volume,
                self.night.optics.blink.contains(&true),
                self.rig.mode == 1,
            );
        }
        let input = if self.benchmark.is_some() {
            Benchmark::controls(self.sim.car())
        } else {
            let mut command = s.controls(&self.keys, self.menu.trim, &self.turns);
            self.controller.mix(&mut command);
            let car = self.sim.car();
            if !command.handbrake {
                command.steer *= s.steering_gain(car.speed());
            }
            command
        };
        if input.pedal <= 0. && self.sprint.as_ref().is_some_and(Sprint::waiting) {
            self.turns.consumed();
            return;
        }
        let from = -self.sim.car().pos.z;
        if self.sim.tick(dt, input, self.weather) {
            self.turns.consumed();
        }
        let car = self.sim.car();
        self.overtake_notice_cooldown = (self.overtake_notice_cooldown - dt).max(0.);
        if self.overtake_notice_cooldown <= 0.
            && features::nearby_overtake(car, &self.sim.drivers())
        {
            self.menu.notify(Icon::Warning, "Passing", "Overtaking");
            self.overtake_notice_cooldown = 4.5;
        }
        self.displayed_kw += (car.battery_kw - self.displayed_kw) * (1. - (-dt * 9.).exp());
        if let Some(run) = &mut self.sprint
            && run.advance(dt, from, -car.pos.z, car.damage)
        {
            self.menu.go(Page::Finish);
            let new_best = run.new_best();
            let reward = features::career_reward(run.total() as f32 / 100., car.damage, new_best);
            self.settings
                .career
                .complete_sprint(reward, car.damage < 0.08);
            if new_best {
                let trim = self.def.trims[self.menu.trim].name.clone();
                self.settings.sprint_bests.insert(trim, run.splits);
            }
            let saved = self.save();
            if new_best {
                self.sprint.as_mut().unwrap().save_failed = !saved;
            }
            self.sound();
        }
    }
    pub fn draw(&mut self) -> anyhow::Result<()> {
        use Page::*;
        // Winit may deliver a final AboutToWait after exit has been requested.
        if self.quit {
            return Ok(());
        }
        let now = Instant::now();
        let delta = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        let dt = if self.smoke { 1. / 60. } else { delta.min(0.1) };
        if !self.smoke {
            self.controller
                .poll(self.settings.controller, dt, self.window.has_focus());
            if !self.menu.waiting
                && self.photo.is_none()
                && let Some(key) = self
                    .controller
                    .action(self.menu.page == Page::Drive, &self.settings.binds)
                && !self.keys.contains(&key)
            {
                self.tap(key);
            }
        }
        self.frames += 1;
        if self.sample.elapsed().as_secs_f32() >= 1. {
            self.fps = self.frames as f32 / self.sample.elapsed().as_secs_f32();
            self.frames = 0;
            self.sample = now;
            if self.smoke || self.menu.show_stats {
                eprintln!(
                    "Frame {} | {:?} | {:.1} fps",
                    self.frame, self.menu.page, self.fps
                );
            }
        }
        let name = if self.benchmark.is_some() {
            if self.frame == 0 {
                self.menu.go(Drive);
                if std::env::args().any(|a| a == "--night") {
                    self.settings.hour = 23;
                    self.settings.weather = 6;
                    self.weather = self.settings.sky();
                    self.rig.mode = 1;
                    eprintln!("Night benchmark | cockpit | snowstorm");
                }
                self.settings.vsync = false;
            }
            if self.frame == WARMUP {
                self.gfx.reset_profile();
            }
            None
        } else if self.ui_qa {
            self.ui_script()
        } else if self.smoke {
            self.script()
        } else {
            None
        };
        if self.photo.is_none() && !self.menu.paused {
            self.time += dt;
        }
        let size = self.window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        self.menu.tick(dt);
        self.sim.equip(self.settings.customization());
        let garage = self.menu.page == Garage;
        let s = &self.settings;
        let cap = CAPS[s.cap];
        self.next = if cap == 0 {
            now
        } else {
            now + std::time::Duration::from_secs_f32(1. / cap as f32)
        };
        if garage {
            let turn = (self.keys.contains(&KeyCode::KeyE) as i32
                - self.keys.contains(&KeyCode::KeyQ) as i32) as f32
                * dt
                * 1.6;
            if self.menu.workshop {
                self.menu.inspection.orbit(turn);
            } else {
                self.rig.orbit += turn;
            }
        }
        if self.menu.page == Paused {
            let turn = self.keys.contains(&KeyCode::KeyE) as i32
                - self.keys.contains(&KeyCode::KeyQ) as i32;
            self.rig.inspect_angle += turn as f32 * dt * 1.72;
        }
        if self.menu.page == Drive && self.photo.is_none() {
            self.rig.inspect_angle = 0.;
            self.dragging = false;
            self.update_drive(dt);
            self.wipers
                .advance(dt, self.weather, self.sim.car().speed());
        }
        let s = &self.settings;
        let drive = self.menu.page == Drive;
        let on_road = drive || self.menu.paused || self.menu.page == Finish;
        let car = self.sim.car();
        let drivers = self.sim.drivers();
        let traffic = if on_road { drivers.as_slice() } else { &[] };
        let camera = if let Some(photo) = &mut self.photo {
            photo.view(car, traffic, dt)
        } else if self.menu.workshop {
            self.menu
                .workshop_view(car, &self.def, size.width as f32 / size.height as f32, dt)
        } else if self.menu.page == Paused {
            self.rig
                .inspect(car, size.width as f32 / size.height as f32)
        } else if on_road {
            let glance =
                self.keys.contains(&s.binds[10]) as i32 - self.keys.contains(&s.binds[9]) as i32;
            self.rig.auto_center(s.camera_return);
            let view = self.rig.drive(car, &self.def, traffic, dt, glance as f32);
            if drive && self.rig.mode == 1 && self.keys.contains(&s.binds[12]) {
                engine_renderer::View::footwell(car)
            } else if self.console_open() {
                engine_renderer::View::console(car, size.width as f32 / size.height as f32)
            } else {
                view
            }
        } else {
            let aspect = size.width as f32 / size.height as f32;
            let mut view = self.rig.menu(car, self.time, garage, aspect);
            // Frame the car beside the wider settings column in the title scene only.
            if self.menu.page == Settings {
                let forward = (view.aim - view.eye).normalize();
                let right = forward.cross(glam::Vec3::Y).normalize();
                let shift = -right * 1.24 - forward * 2.35 * (1.78 / aspect).max(1.);
                view.eye += shift;
                view.aim += shift;
            }
            view
        };
        if let Some(audio) = &mut self.audio {
            audio.wipers(
                self.wipers,
                s.volume,
                drive && self.photo.is_none(),
                self.rig.mode == 1,
            );
            audio.listener(camera.eye, camera.aim);
            audio.update(
                car,
                self.weather,
                traffic,
                s.volume,
                drive && self.photo.is_none(),
                drive && self.photo.is_none() && self.rig.mode == 1,
            );
        }
        self.gfx.imperial = s.imperial;
        self.gfx.console.russian = s.language == crate::i18n::Language::Ru;
        self.gfx.console.assist = s.assist;
        self.gfx.inspect_body = self.menu.page == Paused;
        self.gfx.resize(size.width, size.height, s.vsync);
        self.gfx.ui.begin(size.width, size.height);
        let cabin = on_road && self.rig.mode == 1 && self.menu.page != Paused;
        self.menu.viewport(&self.gfx.ui, cabin, camera, car);
        if let Some(photo) = &self.photo {
            if !self.capture {
                photo.draw(&mut self.gfx.ui, s.language);
            }
        } else if !self.console_open() {
            self.menu.draw(
                &mut self.gfx.ui,
                s,
                &self.def,
                Dashboard {
                    car,
                    camera,
                    kw: self.displayed_kw,
                    traffic,
                    weather: self.weather,
                    fps: self.fps,
                    night: &self.night,
                    sprint: self.sprint.as_ref(),
                },
            );
        }
        if drive && !self.console_open() && self.photo.is_none() && s.hud.visible && s.hud.notices {
            self.menu.driving_status(
                &mut self.gfx.ui,
                s.language,
                self.rig.mode == 1 && car.speed() >= -0.2,
            );
        }
        let photo_shot = self.photo.is_some() && self.capture;
        let frame = Frame {
            wipers: self.wipers,
            camera,
            car,
            drivers: traffic,
            vehicle: &self.def,
            time: self.time,
            // Neutral daylight for material comparison, only in the workshop.
            weather: if self.menu.workshop {
                Weather::new(1, 13., 0.)
            } else {
                self.photo.as_ref().map_or(self.weather, |p| p.weather)
            },
            color: PAINT[s.paint].1,
            customization: s.customization(),
            lights: self
                .photo
                .as_ref()
                .map_or(!on_road || self.night.lit, |p| p.lights),
            optics: if on_road {
                self.night.optics
            } else {
                Default::default()
            },
            shadows: s.shadows,
            reflections: s.reflections,
            textures: s.textures,
            // The renderer caps its internal resolution at the 4K pixel budget.
            aa: if photo_shot { 3 } else { s.aa },
            bloom: s.bloom,
            effects: s.effects,
        };
        let path = if self.capture || name.is_some() {
            self.capture = false;
            let mut folder = self.config.with_file_name("captures");
            if self.ui_qa {
                folder.push(format!("ui-{}x{}", size.width, size.height));
            }
            std::fs::create_dir_all(&folder)?;
            let filename = name.map(String::from).unwrap_or_else(|| {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                format!("road-{stamp}-{}", self.frame)
            });
            Some(folder.join(format!("{filename}.png")))
        } else {
            None
        };
        if let Some(bench) = self.benchmark.as_mut()
            && self.frame >= WARMUP
        {
            bench.record(delta, now.elapsed().as_secs_f32());
            if self.frame + 1 == WARMUP + COUNT {
                bench.finish(&self.gfx, car);
                self.quit = true;
            }
        }
        self.gfx.draw(&frame, path.as_deref())?;
        if self.ui_qa
            && cabin
            && self.photo.is_none()
            && let Some(path) = &path
        {
            // Same camera and game state, no external overlay.
            if let Some([x, y, w, h]) = self.menu.tablet_bounds() {
                let scale = size.width as f32 / self.gfx.ui.width;
                let [l, t, r, b] = [x, y, x + w, y + h].map(|n| (n * scale).round() as i32);
                eprintln!(
                    "TABLET {} {l} {t} {r} {b}",
                    path.file_name().unwrap().to_string_lossy()
                );
            }
            let reference = path.with_file_name(format!(
                "world-{}",
                path.file_name().unwrap().to_string_lossy()
            ));
            self.gfx.ui.begin(size.width, size.height);
            self.gfx.draw(&frame, Some(&reference))?;
        }
        if photo_shot
            && let Some(photo) = self.photo.as_mut()
            && path.as_ref().is_some_and(|p| p.is_file())
        {
            photo.saved();
        }
        self.frame += 1;
        Ok(())
    }
}
