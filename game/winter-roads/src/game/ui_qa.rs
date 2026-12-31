//! Hidden, deterministic UI tour. Uses the normal input and render paths with no profile I/O.
use super::*;
use anyhow::{Context, Result, ensure};

pub fn qa_size() -> Result<(u32, u32)> {
    let Some(arg) = std::env::args().find_map(|s| s.strip_prefix("--ui-size=").map(str::to_owned))
    else {
        return Ok(RES[0]);
    };
    let (w, h) = arg
        .split_once('x')
        .context("Expected --ui-size=WIDTHxHEIGHT")?;
    let (w, h) = (w.parse()?, h.parse()?);
    ensure!(
        (800..=3840).contains(&w) && (450..=2160).contains(&h),
        "Invalid UI capture size"
    );
    Ok((w, h))
}

impl Game {
    pub(super) fn ui_script(&mut self) -> Option<&'static str> {
        use KeyCode::*;
        match self.frame {
            1 => return Some("entrance"),
            18 => return Some("main"),
            19 => {
                self.tap(ArrowDown);
                self.tap(Enter);
            }
            32 => {
                self.tap(F1);
                assert_eq!(self.settings.language, crate::i18n::Language::En);
                return Some("english");
            }
            33 => {
                let [x, y, w, h] = self.menu.language_rect();
                self.mouse = [x + w * 0.5, y + h * 0.5];
                self.click();
                assert_eq!(self.settings.language, crate::i18n::Language::Ru);
            }
            34 => {
                self.tap(ArrowRight);
                assert_eq!(self.settings.window_mode, WindowMode::Fullscreen);
                return Some("graphics-fullscreen");
            }
            35 => {
                self.tap(ArrowRight);
                assert_eq!(self.settings.window_mode, WindowMode::Windowed);
                return Some("graphics-windowed");
            }
            36 => {
                self.tap(ArrowRight);
                assert_eq!(self.settings.window_mode, WindowMode::Borderless);
            }
            38 => return Some("graphics"),
            39 | 58 | 82 | 102 => self.tap(Tab),
            43 => {
                let [x, y, w, h] = self.menu.row(1);
                self.mouse = [x + w - 105., y + h * 0.5];
                self.click();
                self.end_drag();
                assert!(self.settings.volume[1] >= 85);
            }
            57 => return Some("audio"),
            75 => return Some("controls"),
            76 => self.tap(Enter),
            78 => return Some("binding"),
            79 => {
                self.tap(Escape);
                assert!(!self.menu.waiting);
            }
            83 => self.tap(ArrowUp),
            98 => return Some("controller"),
            99 => self.tap(ArrowUp),
            101 => return Some("gameplay"),
            120 => return Some("weather"),
            121 => {
                self.tap(Escape);
                self.tap(ArrowUp);
                self.tap(Enter);
            }
            140 => return Some("about"),
            141 => {
                self.tap(Escape);
                self.tap(Enter);
            }
            160 => return Some("garage"),
            161 => {
                self.tap(ArrowDown);
                self.tap(ArrowRight);
            }
            180 => return Some("rear-drive"),
            181 => {
                self.tap(ArrowDown);
                self.tap(Enter);
                self.tap(KeyB);
            }
            202 => return Some("wipers"),
            203 => self.tap(F3),
            211 => return Some("stats"),
            212 => {
                self.tap(F3);
                self.tap(KeyC);
            }
            232 => return Some("cabin"),
            233 => {
                self.free_look(390., 300.);
                self.zoom(5.);
            }
            270 => return Some("cabin-zoom"),
            271 => {
                self.tap(Escape);
                self.tap(ArrowDown);
                self.tap(Enter);
            }
            290 => return Some("paused-settings"),
            291 => {
                self.tap(Escape);
                self.tap(Escape);
                self.tap(F2);
                self.tap(KeyG);
            }
            310 => return Some("photo"),
            311 => self.tap(KeyH),
            312 => return Some("photo-hidden"),
            313 => {
                self.tap(Escape);
                self.tap(KeyC);
                self.tap(KeyC);
                self.tap(KeyC);
                self.settings.weather = 6;
                self.settings.hour = 23;
                self.settings.imperial = true;
                self.settings.assist = true;
                self.start_drive(false);
            }
            330 => return Some("night"),
            331 => self.tap(Escape),
            350 => return Some("pause"),
            351 => self.start_drive(true),
            370 => return Some("start"),
            371 => self.tap(Escape),
            389 => return Some("paused-sprint"),
            390 => {
                self.tap(ArrowDown);
                self.tap(Enter);
            }
            409 => return Some("sprint-weather"),
            410 => {
                // Exercise PB deltas, time penalties and the write-failure copy without damaging a profile.
                let mut run = Sprint::new(Some([2300, 4500, 6900]));
                for i in 0..3 {
                    run.advance(22., 400. * i as f32, 400. * (i + 1) as f32, 0.12);
                }
                self.sprint = Some(run);
                self.menu.paused = false;
                self.menu.go(Page::Finish);
            }
            429 => return Some("result"),
            430 => {
                self.sprint.as_mut().unwrap().save_failed = true;
                return Some("save-error");
            }
            431 => {
                self.tap(Escape);
                self.tap(Escape);
            }
            450 => return Some("night-menu"),
            451 => {
                self.settings.weather = 0;
                self.settings.hour = 12;
                self.start_drive(false);
                self.rig.mode = 1;
                self.free_look(350., 300.);
                self.zoom(6.);
            }
            485 => return Some("cockpit-close"),
            486 => {
                self.tap(Escape);
                self.tap(ArrowDown);
                self.tap(Enter);
                self.menu.select_tab(3);
                self.tap(ArrowUp);
            }
            505 => return Some("cockpit-setup"),
            506 => {
                self.menu.select_tab(1);
                let [x, y, w, h] = self.menu.row(0);
                self.mouse = [x + w - 108., y + h * 0.5];
                self.click();
                self.end_drag();
                assert!(self.settings.volume[0] > 50);
                self.settings.volume = [0; 4];
                self.menu.select_tab(2);
                self.tap(Enter);
            }
            510 => return Some("cockpit-bind"),
            511 => {
                let [x, y, _, _] = self.menu.footer_rect(&self.gfx.ui);
                self.mouse = [x + 30., y + 15.];
                self.click();
                assert!(!self.menu.waiting);
                self.tap(Escape);
                self.tap(Escape);
                self.tap(KeyC);
                self.settings.binds[0] = ArrowUp;
                self.settings.binds[1] = ArrowDown;
                self.settings.binds[2] = ArrowLeft;
                self.settings.binds[3] = ArrowRight;
                self.settings.binds[6] = NumpadAdd;
                self.settings.binds[7] = Backspace;
            }
            529 => return Some("custom-keys"),
            530 => {
                self.leave_drive(Page::Main);
                self.menu.save_error = 4.;
            }
            550 => return Some("settings-error"),
            551 => {
                self.menu.save_error = 0.;
                self.start_drive(true);
                self.rig.mode = 1;
                self.free_look(875., 750.);
                self.zoom(6.);
                self.tap(F3);
            }
            577 => return Some("sprint-corner"),
            578 => {
                self.start_drive(false);
                self.rig.mode = 1;
                self.free_look(-80., 745.);
                self.zoom(6.);
                self.key(self.settings.binds[1], true);
                self.tap(self.settings.binds[11]);
            }
            609 => return Some("reverse-corner"),
            610 => {
                self.start_drive(false);
                self.rig.mode = 1;
                self.free_look(355., 740.);
                self.zoom(6.);
                self.key(self.settings.binds[1], true);
                self.tap(self.settings.binds[11]);
            }
            641 => return Some("reverse-wipers"),
            642 => {
                self.start_drive(false);
                self.settings.weather = 5;
                self.tap(self.settings.binds[8]);
            }
            653 => return Some("weather-change"),
            654 => self.tap(self.settings.binds[5]),
            663 => return Some("lights-change"),
            664 => {
                self.tap(F2);
                self.photo.as_mut().unwrap().saved();
            }
            676 => return Some("photo-saved"),
            677 => {
                self.tap(Escape);
                self.start_drive(true);
                let mut run = Sprint::new(Some([2300, 4500, 6900]));
                run.advance(22., 0., 400., 0.);
                self.sprint = Some(run);
            }
            691 => return Some("split-time"),
            692 => {
                self.start_drive(false);
                self.rig.mode = 0;
                self.tap(self.settings.binds[5]);
            }
            705 => return Some("lights-outside"),
            706 => {
                self.settings.hour = 23;
                self.settings.weather = 0;
                self.settings.adaptive_lights = true;
                self.start_drive(false);
                self.rig.mode = 1;
                self.tap(self.settings.binds[13]);
                self.tap(self.settings.binds[14]);
                self.tap(self.settings.binds[17]);
            }
            724 => {
                assert!(self.night.optics.high > 0.8 && self.night.heating);
                assert_eq!(self.night.optics.blink, [true, false]);
                return Some("night-switches");
            }
            725 => {
                self.tap(self.settings.binds[15]);
                assert_eq!(self.night.optics.blink, [false, true]);
                self.tap(self.settings.binds[16]);
                assert_eq!(self.night.optics.blink, [true, true]);
            }
            738 => return Some("hazards"),
            739 => {
                self.tap(self.settings.binds[16]);
                self.tap(self.settings.binds[17]);
                self.tap(self.settings.binds[13]);
                assert_eq!(self.night.optics.blink, [false, false]);
                assert!(!self.night.heating);
            }
            756 => {
                assert!(self.night.optics.high < 0.01);
                return Some("night-dipped");
            }
            757 => {
                self.rig.mode = 0;
                self.menu.show_stats = true;
                self.tap(self.settings.binds[16]);
                self.tap(self.settings.binds[8]);
                self.tap(F1);
                assert!(!self.settings.hud.visible);
            }
            768 => return Some("hud-hidden"),
            769 => {
                self.tap(F1);
                assert!(self.settings.hud.visible);
                self.menu.show_stats = false;
            }
            778 => return Some("hud-restored"),
            779 => {
                self.tap(Escape);
                self.tap(ArrowDown);
                self.tap(Enter);
                self.menu.select_tab(HUD_TAB);
                self.tap(ArrowDown);
                self.tap(Enter);
                assert!(!self.settings.hud.speed);
            }
            798 => return Some("hud-options"),
            799 => {
                self.tap(Escape);
                self.tap(Escape);
                assert_eq!(self.menu.page, Page::Drive);
                self.tap(F1);
                self.tap(F1);
                assert!(!self.settings.hud.speed);
            }
            811 => return Some("hud-no-speed"),
            812 => {
                self.leave_drive(Page::Garage);
                self.settings.hour = 23;
                self.settings.weather = 4;
                self.weather = self.settings.sky();
                self.tap(Tab);
                assert!(self.menu.workshop);
            }
            833 => return Some("garage-tuning"),
            834 => {
                self.tap(ArrowRight);
                self.tap(ArrowRight);
                assert_eq!(self.settings.rims, 2);
            }
            845 => return Some("tune-rims"),
            846 => {
                self.tap(ArrowDown);
                self.tap(ArrowLeft);
                assert_eq!(self.settings.tint, 3);
            }
            866 => return Some("tune-tint"),
            867 => {
                let [x, y, _, h] = self.menu.row(2);
                self.mouse = [x + 50., y + 0.5 * h];
                self.click();
                assert_eq!(self.settings.suspension, 2);
            }
            887 => return Some("tune-suspension"),
            888 => {
                self.tap(ArrowDown);
                self.tap(ArrowLeft);
                assert_eq!(self.settings.tires, 2);
            }
            908 => return Some("tune-tires"),
            909 => {
                self.tap(ArrowDown);
                self.tap(ArrowRight);
                self.tap(ArrowRight);
                assert_eq!(self.settings.trim, 2);
            }
            929 => return Some("tune-trim"),
            930 => {
                self.tap(ArrowDown);
                self.tap(Enter);
                assert_eq!(self.menu.page, Page::Garage);
                assert!(!self.menu.workshop);
                assert_eq!(self.settings.hour, 23);
                assert_eq!(self.weather.hour, 23.);
                self.tap(ArrowDown);
                self.tap(ArrowDown);
                self.tap(Enter);
                assert_eq!(self.menu.page, Page::Drive);
            }
            948 => {
                assert_eq!(self.sim.car().setup, self.settings.customization());
                return Some("tuned-drive");
            }
            949.. => self.quit = true,
            _ => {}
        }
        None
    }
}
