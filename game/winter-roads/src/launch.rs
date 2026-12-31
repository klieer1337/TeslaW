//! A borderless presentation surface while the real game window is hidden.
//! The compositor retains the frame even while DX12 is compiling shaders.
mod art;
mod native;
use crate::i18n::Language;
use crate::motion;
use anyhow::Result;
use art::Artwork;
pub use art::Phase;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use winit::{event_loop::ActiveEventLoop, window::Window};

const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 60);

pub struct Launch {
    surface: native::Surface,
    window: Window,
    start: Instant,
    changed: Instant,
    next: Instant,
    reduced: bool,
    previous: Phase,
    current: Phase,
    frames: u32,
    art: Artwork,
    capture: Option<PathBuf>,
}

impl Launch {
    pub fn new(
        el: &ActiveEventLoop,
        game: &Window,
        language: Language,
        capture: Option<PathBuf>,
    ) -> Result<Self> {
        // Match the exact client rect prepared for the first DX12 frame.
        let size = game.inner_size();
        let art = Artwork::new(size.width, size.height, language)?;
        let attr = Window::default_attributes()
            .with_title("Winter Roads")
            .with_visible(false)
            .with_active(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_inner_size(size)
            .with_position(game.inner_position()?);
        let window = el.create_window(attr)?;
        let surface = native::Surface::new(art.pixels.width(), art.pixels.height())?;
        let now = Instant::now();
        let mut screen = Self {
            surface,
            start: now,
            changed: now,
            next: now + FRAME,
            reduced: motion::reduced(),
            previous: Phase::Assets,
            current: Phase::Assets,
            frames: 0,
            window,
            art,
            capture,
        };
        screen.present(Phase::Assets)?;
        Ok(screen)
    }

    pub fn present(&mut self, phase: Phase) -> Result<()> {
        let now = Instant::now();
        let first = phase == Phase::Assets;
        self.previous = self.current;
        self.current = phase;
        self.changed = now;
        if first || self.reduced || self.capture.is_some() {
            self.art.phase(phase);
        }
        if let Some(dir) = &self.capture {
            let (w, h) = self.art.pixels.dimensions();
            let folder = dir.join(format!("drift-{w}x{h}"));
            std::fs::create_dir_all(&folder)?;
            self.art
                .pixels
                .save(folder.join(format!("{}.png", phase.file())))?;
        }
        if !first && !self.reduced {
            self.paint(now);
        }
        self.surface.present(
            &self.window,
            &self.art.pixels,
            (!first).then(|| self.art.status_origin()),
            self.capture.is_none(),
        )?;
        self.next = now + FRAME;
        Ok(())
    }

    fn paint(&mut self, now: Instant) {
        self.art.animate(
            self.previous,
            self.current,
            now.duration_since(self.changed).as_secs_f32(),
            Some(now.duration_since(self.start).as_secs_f32()),
        );
    }

    pub fn tick(&mut self, now: Instant) -> Result<()> {
        if self.reduced || now < self.next {
            return Ok(());
        }
        self.next += FRAME;
        if self.next <= now {
            self.next = now + FRAME;
        }
        if self.window.is_minimized() == Some(true) {
            return Ok(());
        }
        self.paint(now);
        self.surface.present(
            &self.window,
            &self.art.pixels,
            Some(self.art.status_origin()),
            false,
        )?;
        self.frames += 1;
        Ok(())
    }

    pub fn deadline(&self) -> Option<Instant> {
        (!self.reduced).then_some(self.next)
    }
}
impl Drop for Launch {
    fn drop(&mut self) {
        if self.capture.is_some() {
            eprintln!(
                "Launch | {} animated frames | {:.3} s | reduced={}",
                self.frames,
                self.start.elapsed().as_secs_f32(),
                self.reduced
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::{Settings, WindowMode},
        video,
    };
    use winit::{
        application::ApplicationHandler, event::WindowEvent, event_loop::EventLoop,
        platform::windows::EventLoopBuilderExtWindows, window::WindowId,
    };

    #[test]
    #[ignore = "requires a Windows desktop, all test surfaces stay hidden"]
    fn hidden_display_handoff() {
        struct Probe;
        impl ApplicationHandler for Probe {
            fn resumed(&mut self, el: &ActiveEventLoop) {
                let w = el
                    .create_window(
                        Window::default_attributes()
                            .with_visible(false)
                            .with_active(false)
                            .with_decorations(false)
                            .with_resizable(false),
                    )
                    .unwrap();
                let mut s = Settings::default();
                for (mode, size) in [
                    (WindowMode::Borderless, None),
                    (WindowMode::Windowed, Some((1024, 576))),
                    (WindowMode::Windowed, Some((7680, 4320))),
                    (WindowMode::Fullscreen, None),
                    (WindowMode::Windowed, None),
                    (WindowMode::Borderless, None),
                ] {
                    s.window_mode = mode;
                    s.resolution = size;
                    // Boot layout only. Never change display modes in tests.
                    video::layout(&w, &mut s).unwrap();
                    let monitor = w.current_monitor().unwrap();
                    if mode == WindowMode::Fullscreen {
                        let hz = monitor.refresh_rate_millihertz().unwrap_or(60_000);
                        let desktop = monitor.size().into();
                        let selected = video::exclusive(&monitor, desktop, hz);
                        eprintln!(
                            "Driver test for desktop fullscreen: {:?}",
                            selected.as_ref().map(ToString::to_string)
                        );
                        if let Some(video) = selected {
                            assert_eq!(video.size(), monitor.size());
                        }
                        assert!(video::exclusive(&monitor, (1, 1), hz).is_none());
                        assert_eq!(monitor.size(), w.inner_size());
                    }
                    let capture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../captures/display-check");
                    let splash = Launch::new(el, &w, s.language, Some(capture)).unwrap();
                    eprintln!(
                        "{mode:?} requested {size:?}, client {:?} at {:?}, DPI scale {}",
                        w.inner_size(),
                        w.inner_position().unwrap(),
                        w.scale_factor()
                    );
                    assert_eq!(splash.window.inner_size(), w.inner_size());
                    assert_eq!(
                        splash.window.inner_position().unwrap(),
                        w.inner_position().unwrap()
                    );
                    assert_eq!(splash.art.pixels.dimensions(), s.screen.actual);
                    assert_eq!(w.is_visible(), Some(false));
                    assert_eq!(splash.window.is_visible(), Some(false));
                    assert_eq!(w.fullscreen(), None);
                    if mode != WindowMode::Windowed {
                        assert_eq!(w.inner_size(), monitor.size());
                        assert_eq!(w.inner_position().unwrap(), monitor.position());
                    } else {
                        assert!(w.is_decorated());
                        assert!(w.outer_size().width <= monitor.size().width);
                        assert!(w.outer_size().height <= monitor.size().height);
                        if size == Some((1024, 576))
                            && monitor.size().width >= 1280
                            && monitor.size().height >= 720
                        {
                            assert_eq!(s.screen.actual, (1024, 576));
                        }
                    }
                }
                el.exit();
            }
            fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
        }
        let el = EventLoop::builder().with_any_thread(true).build().unwrap();
        el.run_app(&mut Probe).unwrap();
    }
}
