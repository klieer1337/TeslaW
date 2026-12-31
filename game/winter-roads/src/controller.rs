//! Hot-pluggable driving controls. The keyboard remains available in all modes.
use engine_core::{Controls, Steering};
use std::mem::{size_of, zeroed};
use windows_sys::Win32::{Media::Multimedia::*, UI::Input::XboxController::*};
use winit::keyboard::KeyCode;

pub const MODES: [&str; 5] = ["Gamepad", "Wheel Y", "Wheel Y/Z", "Wheel Y/R", "Keyboard"];
#[derive(Default, Clone, Copy)]
struct Sample {
    steer: f32,
    pedal: f32,
    buttons: u16,
}
fn dead(x: f32, zone: f32) -> f32 {
    x.signum() * ((x.abs() - zone) / (1. - zone)).clamp(0., 1.)
}
fn pad(state: XINPUT_GAMEPAD) -> Sample {
    let raw = dead(state.sThumbLX as f32 / 32767., 0.15);
    let trigger = |v: u8| dead(v as f32 / 255., 0.055);
    Sample {
        steer: raw * (0.62 + 0.38 * raw.abs()),
        pedal: trigger(state.bRightTrigger) - trigger(state.bLeftTrigger),
        buttons: state.wButtons,
    }
}

fn axis(x: u32, min: u32, max: u32) -> f32 {
    if max <= min {
        return 0.;
    }
    (x.saturating_sub(min) as f32 / (max - min) as f32).clamp(0., 1.)
}

#[derive(Default)]
pub struct Controller {
    mode: u8,
    slot: Option<u32>,
    // A disconnected device is not polled every frame.
    retry: f32,
    sample: Sample,
    neutral: bool,
    caps: Option<JOYCAPSW>,
    previous: u16,
}
impl Controller {
    fn fetch(&mut self, slot: u32) -> Option<Sample> {
        if self.mode == 0 {
            // SAFETY: Win32 writes plain integer structures, with valid
            // pointers and a slot in the requested device range.
            let mut s: XINPUT_STATE = unsafe { zeroed() };
            if unsafe { XInputGetState(slot, &mut s) } == 0 {
                return Some(pad(s.Gamepad));
            }
            return None;
        }
        // SAFETY: WinMM requires the exact size and only integral fields.
        let mut s: JOYINFOEX = unsafe { zeroed() };
        s.dwSize = size_of::<JOYINFOEX>() as u32;
        s.dwFlags = (JOY_RETURNX
            | JOY_RETURNY
            | JOY_RETURNBUTTONS
            | match self.mode {
                2 => JOY_RETURNZ,
                3 => JOY_RETURNR,
                _ => 0,
            }) as u32;
        if unsafe { joyGetPosEx(slot, &mut s) } != 0 {
            return None;
        }
        if self.caps.is_none() {
            let mut caps: JOYCAPSW = unsafe { zeroed() };
            if unsafe { joyGetDevCapsW(slot as usize, &mut caps, size_of::<JOYCAPSW>() as u32) }
                != 0
            {
                return None;
            }
            if self.mode == 2 && caps.wCaps & JOYCAPS_HASZ == 0
                || self.mode == 3 && caps.wCaps & JOYCAPS_HASR == 0
            {
                return None;
            }
            self.caps = Some(caps);
        }
        let c = self.caps?;
        let x = axis(s.dwXpos, c.wXmin, c.wXmax) * 2. - 1.;
        let y = axis(s.dwYpos, c.wYmin, c.wYmax);
        let pedal = match self.mode {
            2 => axis(s.dwZpos, c.wZmin, c.wZmax) - y,
            3 => axis(s.dwRpos, c.wRmin, c.wRmax) - y,
            _ => 1. - 2. * y,
        };
        Some(Sample {
            steer: dead(x, 0.017),
            pedal: dead(pedal, 0.042),
            buttons: if s.dwButtons & 1 > 0 {
                XINPUT_GAMEPAD_A
            } else {
                0
            },
        })
    }
    fn accept(&mut self, raw: Sample) {
        if raw.pedal.abs() < 0.025 && raw.steer.abs() < 0.25 {
            self.neutral = true;
        }
        self.previous = self.sample.buttons;
        self.sample = if self.neutral { raw } else { Sample::default() };
    }
    pub fn poll(&mut self, mode: u8, dt: f32, focused: bool) {
        if mode != self.mode || !focused {
            *self = Self {
                mode,
                ..Default::default()
            };
        }
        if !focused || mode >= 4 {
            return;
        }
        if let Some(slot) = self.slot {
            if let Some(raw) = self.fetch(slot) {
                self.accept(raw);
                return;
            }
            *self = Self {
                mode,
                retry: 0.25,
                ..Default::default()
            };
            return;
        }
        self.retry -= dt;
        if self.retry > 0. {
            return;
        }
        self.retry = 1.;
        // SAFETY: no arguments or caller-owned storage.
        let max = if mode == 0 {
            4
        } else {
            unsafe { joyGetNumDevs() }.min(16)
        };
        for slot in 0..max {
            if let Some(raw) = self.fetch(slot) {
                self.slot = Some(slot);
                self.accept(raw);
                self.previous = self.sample.buttons;
                break;
            }
        }
    }

    pub fn action(&self, drive: bool, binds: &[KeyCode]) -> Option<KeyCode> {
        use KeyCode::*;
        if self.mode != 0 {
            return None;
        }
        let pressed = self.sample.buttons & !self.previous;
        let map = if drive {
            [
                (XINPUT_GAMEPAD_START, Escape),
                (XINPUT_GAMEPAD_Y, binds[6]),
                (XINPUT_GAMEPAD_X, binds[5]),
                (XINPUT_GAMEPAD_B, binds[11]),
                (XINPUT_GAMEPAD_BACK, binds[7]),
                (XINPUT_GAMEPAD_RIGHT_SHOULDER, F1),
                (0, Enter),
            ]
        } else {
            [
                (XINPUT_GAMEPAD_DPAD_UP, ArrowUp),
                (XINPUT_GAMEPAD_DPAD_DOWN, ArrowDown),
                (XINPUT_GAMEPAD_DPAD_LEFT, ArrowLeft),
                (XINPUT_GAMEPAD_DPAD_RIGHT, ArrowRight),
                (XINPUT_GAMEPAD_A, Enter),
                (XINPUT_GAMEPAD_B, Escape),
                (XINPUT_GAMEPAD_RIGHT_SHOULDER, Tab),
            ]
        };
        map.into_iter()
            .find(|(b, _)| pressed & b != 0)
            .map(|(_, key)| key)
    }
    pub fn mix(&self, cmd: &mut Controls) {
        if cmd.pedal == 0. {
            cmd.pedal = self.sample.pedal;
        }
        if cmd.steer == 0. && self.sample.steer != 0. {
            cmd.steer = self.sample.steer;
            cmd.analog = true;
            cmd.steering = Steering::Race;
        }
        cmd.handbrake |= self.sample.buttons & XINPUT_GAMEPAD_A != 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn center_lock_trigger_and_reconnect() {
        let mut c = Controller::default();
        let mut cmd = Controls::default();
        c.accept(Sample {
            steer: 1.,
            pedal: 1.,
            buttons: 0,
        });
        c.mix(&mut cmd);
        assert_eq!((cmd.steer, cmd.pedal), (0., 0.));
        c.accept(Sample::default());
        let mut hw: XINPUT_GAMEPAD = unsafe { zeroed() };
        hw.sThumbLX = i16::MIN;
        hw.bRightTrigger = 132;
        c.accept(pad(hw));
        c.mix(&mut cmd);
        assert!(cmd.analog && cmd.steer == -1. && (0.45..0.53).contains(&cmd.pedal));
        c.poll(0, 0.016, false);
        assert_eq!(c.sample.pedal, 0.);
        assert_eq!(axis(33000, 1000, 65000), 0.5);
        assert_eq!(axis(300, 0, 0), 0.);
    }
}
