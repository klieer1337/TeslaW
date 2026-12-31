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

/// Change the game window style without calling `SetForegroundWindow` or
/// winit's fullscreen activation path. Windows may otherwise show the Alt+Tab
/// switcher when a hidden borderless window is created during boot.
#[cfg(windows)]
pub fn apply_borderless(window: &Window, enabled: bool) -> Result<()> {
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        },
        UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
            SWP_NOZORDER, SetWindowLongW, SetWindowPos, WS_OVERLAPPEDWINDOW,
        },
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
        anyhow::bail!("Expected Win32 game window");
    };
    let hwnd = handle.hwnd.get() as _;
    // SAFETY: hwnd belongs to the live winit window. Every call is confined to
    // the event-loop thread and does not request foreground activation.
    unsafe {
        let style = if enabled {
            GetWindowLongW(hwnd, GWL_STYLE)
                & !(windows_sys::Win32::UI::WindowsAndMessaging::WS_CAPTION as i32
                    | windows_sys::Win32::UI::WindowsAndMessaging::WS_THICKFRAME as i32
                    | windows_sys::Win32::UI::WindowsAndMessaging::WS_MINIMIZEBOX as i32
                    | windows_sys::Win32::UI::WindowsAndMessaging::WS_MAXIMIZEBOX as i32
                    | windows_sys::Win32::UI::WindowsAndMessaging::WS_SYSMENU as i32)
        } else {
            GetWindowLongW(hwnd, GWL_STYLE) | WS_OVERLAPPEDWINDOW as i32
        };
        SetWindowLongW(hwnd, GWL_STYLE, style);
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        };
        if enabled && !monitor.is_null() && GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            SetWindowPos(
                hwnd,
                null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        } else if !enabled {
            let size = window.inner_size();
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                size.width as i32,
                size.height as i32,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn apply_borderless(_: &Window, _: bool) -> Result<()> {
    Ok(())
}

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
        let size = game.inner_size();
        let art = Artwork::new(size.width.max(800), size.height.max(450), language)?;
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
