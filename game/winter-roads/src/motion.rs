//! Timings in seconds shared by the external HUD and the native launch window.
pub const PAGE: f32 = 0.25;
pub const HOVER: f32 = 0.125;
pub const FADE: f32 = 0.20;

pub fn reduced() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };
    let mut enabled = 1i32;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to this local variable.
    let queried = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
    };
    (queried != 0 && enabled == 0) || std::env::args().any(|a| a == "--reduced-motion")
}

pub fn ease(t: f32) -> f32 {
    // Invert the x coordinate of cubic-bezier(.23, 1, .32, 1).
    if !(0. ..1.).contains(&t) || t == 0. {
        return t.clamp(0., 1.);
    }
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..10 {
        let u = (lo + hi) * 0.5;
        let x = u * (0.69 + u * (-0.42 + u * 0.73));
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    1. - (1. - (lo + hi) * 0.5_f32).powi(3)
}

// The highlight travels through the three slashes at a constant rate. A
// cosine crossfade keeps their total luminosity steady through the wrap.
pub fn sweep(time: f32, index: usize) -> f32 {
    let distance = (time / PAGE - index as f32 + 1.).rem_euclid(3.) - 1.;
    if distance >= 1. {
        return 0.;
    }
    0.5 + 0.5 * (distance * std::f32::consts::PI).cos()
}

/// Give feedback on the very first frame. A new input during an existing
/// message should not blank the previous panel for a frame.
pub fn notice(age: f32, remaining: f32, exit: f32) -> f32 {
    let enter = 0.65 + 0.35 * ease(age / HOVER);
    enter.min((remaining / exit).clamp(0., 1.))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wave_visits_all_three_and_wraps_continuously() {
        for j in 0..=3 {
            assert_eq!(sweep(j as f32 * PAGE, j % 3), 1.);
        }
        for step in 0..150 {
            let time = step as f32 / 100.;
            let brightness: f32 = (0..3).map(|i| sweep(time, i)).sum();
            assert!((brightness - 1.).abs() < 1e-5);
        }
    }

    #[test]
    fn visible_immediately_and_gone_at_expiry() {
        assert!(notice(0., 1., FADE) > 0.5);
        assert_eq!(notice(HOVER, 1., FADE), 1.);
        assert_eq!(notice(1., 0., FADE), 0.);
    }
}
