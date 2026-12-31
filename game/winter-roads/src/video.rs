//! Physical pixels throughout. The launch surface follows the game client,
//! including the frame and work-area offsets of a decorated game window.
use crate::settings::{RES, Settings, WindowMode, cycle};
use anyhow::{Context, Result, ensure};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Graphics::Gdi::{
        CDS_TEST, ChangeDisplaySettingsExW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
        EnumDisplaySettingsExW, GetMonitorInfoW, MONITORINFO,
    },
    UI::WindowsAndMessaging::{
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPos,
    },
};
use winit::{
    dpi::{PhysicalPosition, PhysicalSize},
    monitor::{MonitorHandle, VideoModeHandle},
    platform::windows::MonitorHandleExtWindows,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{Fullscreen, Window},
};

type Size = (u32, u32);
pub const MIN: Size = (800, 450);

#[derive(Clone, Default)]
pub struct Screen {
    monitor: Option<MonitorHandle>,
    desktop: Size,
    limit: Size,
    pub actual: Size,
    modes: Vec<Size>,
    desktop_hz: u32,
    custom: Option<Size>,
}

fn fit((w, h): Size, (max_w, max_h): Size) -> Size {
    let scale = (max_w as f64 / w as f64)
        .min(max_h as f64 / h as f64)
        .min(1.);
    let dim = |v, min: u32, max| ((v as f64 * scale).round() as u32).clamp(min.min(max), max);
    (dim(w, MIN.0, max_w), dim(h, MIN.1, max_h))
}

impl Screen {
    #[cfg(test)]
    pub(crate) fn fixture() -> Self {
        Self {
            desktop: (1920, 1080),
            limit: (1904, 1001),
            actual: (1600, 900),
            modes: vec![(1280, 720), (1366, 768), (1920, 1080)],
            ..Default::default()
        }
    }

    fn window_size(&self, requested: Option<Size>) -> Size {
        let (w, h) = self.desktop;
        fit(requested.unwrap_or((w * 5 / 6, h * 5 / 6)), self.limit)
    }

    fn windows(&self) -> Vec<Size> {
        let (w, h) = self.desktop;
        let mut options = vec![
            MIN,
            (1024, 576),
            (w * 3 / 4, h * 3 / 4),
            self.window_size(Some(self.desktop)),
        ];
        options.extend(RES);
        options.extend(&self.modes);
        options.extend(self.custom);
        options
            .retain(|&(w, h)| w >= MIN.0 && h >= MIN.1 && w <= self.limit.0 && h <= self.limit.1);
        options.sort_unstable();
        options.dedup();
        options
    }
}

impl Settings {
    pub fn change_resolution(&mut self, step: i32) {
        let windows;
        let (value, options) = match self.window_mode {
            WindowMode::Borderless => return,
            WindowMode::Windowed => {
                // Keep an imported custom size in the list after cycling past it.
                self.screen.custom = self.screen.custom.or(self.resolution);
                windows = self.screen.windows();
                (&mut self.resolution, &windows)
            }
            WindowMode::Fullscreen => (&mut self.fullscreen_resolution, &self.screen.modes),
        };
        // Slot zero follows the desktop even when the monitor changes.
        let old = value
            .and_then(|size| options.iter().position(|&s| s == size))
            .map_or(0, |i| i + 1);
        let next = cycle(old, options.len() + 1, step);
        *value = next.checked_sub(1).map(|i| options[i]);
    }

    pub fn resolution_label(&self) -> String {
        let (w, h) = self.screen.actual;
        let auto = self.language.pick("Auto", "Авто");
        if w == 0 || h == 0 {
            return auto.to_owned();
        }
        let automatic = match self.window_mode {
            WindowMode::Borderless => true,
            WindowMode::Windowed => self.resolution.is_none(),
            WindowMode::Fullscreen => self.fullscreen_resolution.is_none(),
        };
        if automatic {
            format!("{auto}  {w} x {h}")
        } else {
            format!("{w} x {h}")
        }
    }
}

fn modes(monitor: &MonitorHandle) -> impl Iterator<Item = VideoModeHandle> {
    monitor.video_modes().filter(|v| {
        let size = v.size();
        size.width >= MIN.0 && size.height >= MIN.1 && v.bit_depth() >= 32
    })
}

// The Windows backend expects exclusive mode changes to succeed. Ask the driver
// to validate this exact mode without changing the desktop (CDS_TEST).
fn supported(video: &VideoModeHandle) -> bool {
    let device: Vec<_> = video
        .monitor()
        .native_id()
        .encode_utf16()
        .chain([0])
        .collect();
    // Use the driver's entire mode record, including orientation and scan flags.
    // SAFETY: device is terminated and the output structure lives for each call.
    let mut mode: DEVMODEW = unsafe { std::mem::zeroed() };
    mode.dmSize = size_of::<DEVMODEW>() as u16;
    for index in 0.. {
        if unsafe { EnumDisplaySettingsExW(device.as_ptr(), index, &mut mode, 0) } == 0 {
            break;
        }
        if mode.dmPelsWidth == video.size().width
            && mode.dmPelsHeight == video.size().height
            && mode.dmBitsPerPel == u32::from(video.bit_depth())
            && mode.dmDisplayFrequency == video.refresh_rate_millihertz() / 1000
        {
            // SAFETY: this exact driver mode is tested only, never applied here.
            let result = unsafe {
                ChangeDisplaySettingsExW(
                    device.as_ptr(),
                    &mode,
                    null_mut(),
                    CDS_TEST,
                    std::ptr::null(),
                )
            };
            return result == DISP_CHANGE_SUCCESSFUL;
        }
    }
    false
}

pub(crate) fn exclusive(monitor: &MonitorHandle, target: Size, hz: u32) -> Option<VideoModeHandle> {
    let mut choices: Vec<_> = modes(monitor)
        .filter(|v| v.size() == PhysicalSize::from(target))
        .collect();
    choices.sort_by_key(|v| {
        (
            v.refresh_rate_millihertz().abs_diff(hz),
            std::cmp::Reverse(v.bit_depth()),
        )
    });
    choices.into_iter().find(supported)
}

/// Keep the hidden window out of winit's fullscreen activation path.
/// Measure the actual non-client area after changing styles at the window DPI.
pub fn layout(window: &Window, s: &mut Settings) -> Result<()> {
    if window.fullscreen().is_some() {
        window.set_fullscreen(None);
    }
    if window.is_maximized() {
        window.set_maximized(false);
    }
    let monitor = window.current_monitor().context("No active monitor")?;
    let desktop = monitor.size().into();
    let decorated = s.window_mode == WindowMode::Windowed;
    window.set_min_inner_size(None::<PhysicalSize<u32>>);
    window.set_resizable(decorated);
    window.set_decorations(decorated);
    let outer = window.outer_size();
    let inner = window.inner_size();
    let frame = (
        outer.width.saturating_sub(inner.width),
        outer.height.saturating_sub(inner.height),
    );
    let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
        anyhow::bail!("Expected Win32 game window");
    };
    // SAFETY: monitor and HWND belong to this window on the event loop thread.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    ensure!(
        unsafe { GetMonitorInfoW(monitor.hmonitor() as _, &mut info) } != 0,
        "Monitor bounds unavailable"
    );
    let work = info.rcWork;
    let limit = (
        (work.right - work.left - frame.0 as i32).max(1) as u32,
        (work.bottom - work.top - frame.1 as i32).max(1) as u32,
    );
    let mut sizes: Vec<Size> = modes(&monitor).map(|v| v.size().into()).collect();
    sizes.sort_unstable();
    sizes.dedup();
    let screen = Screen {
        desktop,
        limit,
        modes: sizes,
        monitor: Some(monitor.clone()),
        actual: desktop,
        desktop_hz: monitor.refresh_rate_millihertz().unwrap_or(60_000),
        custom: s.screen.custom.or(s.resolution),
    };
    let (pos, size) = if decorated {
        let (w, h) = screen.window_size(s.resolution);
        let pos = PhysicalPosition::new(
            work.left + ((limit.0 - w) / 2) as i32,
            work.top + ((limit.1 - h) / 2) as i32,
        );
        window.set_min_inner_size(Some(PhysicalSize::new(
            MIN.0.min(limit.0),
            MIN.1.min(limit.1),
        )));
        (pos, (w + frame.0, h + frame.1))
    } else {
        (monitor.position(), desktop)
    };
    // SAFETY: this changes only the bounds of the live game HWND.
    ensure!(
        unsafe {
            SetWindowPos(
                handle.hwnd.get() as _,
                null_mut(),
                pos.x,
                pos.y,
                size.0 as i32,
                size.1 as i32,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            )
        } != 0,
        "Window placement failed: {}",
        std::io::Error::last_os_error()
    );
    s.screen = screen;
    s.screen.actual = window.inner_size().into();
    Ok(())
}

/// Called only on an interactive game window, never on a splash or QA window.
pub fn apply(window: &Window, s: &mut Settings) -> Result<()> {
    if s.window_mode == WindowMode::Fullscreen {
        let monitor = window.current_monitor().context("No active monitor")?;
        let desktop = s.screen.desktop;
        let requested = s.fullscreen_resolution.unwrap_or(desktop);
        let hz = s.screen.desktop_hz;
        let video = exclusive(&monitor, requested, hz).or_else(|| {
            s.fullscreen_resolution = None;
            (requested != desktop)
                .then(|| exclusive(&monitor, desktop, hz))
                .flatten()
        });
        if let Some(video) = video {
            window.set_min_inner_size(None::<PhysicalSize<u32>>);
            window.set_fullscreen(Some(Fullscreen::Exclusive(video)));
            s.screen.actual = window.inner_size().into();
            return Ok(());
        }
        s.window_mode = WindowMode::Borderless;
    }
    layout(window, s)
}

pub fn sync(window: &Window, s: &mut Settings) -> Result<()> {
    let size = window.inner_size();
    if size.width == 0 || size.height == 0 || window.is_minimized() == Some(true) {
        return Ok(());
    }
    s.screen.actual = size.into();
    if s.window_mode != WindowMode::Fullscreen
        && let Some(monitor) = window.current_monitor()
    {
        let changed = s.screen.monitor.as_ref() != Some(&monitor)
            || monitor.size() != PhysicalSize::from(s.screen.desktop);
        let misplaced = s.window_mode == WindowMode::Borderless
            && (size != monitor.size() || window.inner_position()? != monitor.position());
        if changed || misplaced {
            layout(window, s)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_uses_client_budget_and_preserves_aspect() {
        assert_eq!(fit((3440, 1440), (1904, 1001)), (1904, 797));
        assert_eq!(fit((1920, 1200), (1904, 1000)), (1600, 1000));
        assert_eq!(fit((1024, 768), (1904, 1001)), (1024, 768));
        assert_eq!(fit((1280, 720), (740, 410)), (740, 410));
        assert_eq!(Screen::fixture().window_size(None), (1600, 900));
    }

    #[test]
    fn mode_lists_wrap_without_mixing_preferences() {
        let mut s = Settings {
            screen: Screen::fixture(),
            resolution: Some((1376, 788)),
            ..Default::default()
        };
        s.screen.custom = s.resolution;
        let sizes = s.screen.windows();
        assert!(sizes.contains(&(1376, 788)) && sizes.contains(&(1366, 768)));
        assert!(sizes.windows(2).all(|p| p[0] < p[1]));
        assert!(sizes.iter().all(|&(w, h)| w <= 1904 && h <= 1001));
        s.screen.custom = None;
        s.change_resolution(1);
        assert_eq!(s.resolution, Some((1376, 788)));
        s.window_mode = WindowMode::Fullscreen;
        s.change_resolution(-1);
        assert_eq!(s.fullscreen_resolution, Some((1920, 1080)));
        s.change_resolution(-1);
        assert_eq!(s.fullscreen_resolution, Some((1366, 768)));
        s.window_mode = WindowMode::Windowed;
        s.change_resolution(1);
        s.change_resolution(-1);
        assert_eq!(s.resolution, Some((1376, 788)));
        assert_eq!(s.fullscreen_resolution, Some((1366, 768)));
    }
}
