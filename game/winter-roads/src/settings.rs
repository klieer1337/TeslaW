use crate::features::Career;
use engine_core::{Controls, PRESETS, Steering, Weather};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use winit::keyboard::KeyCode;
pub const RES: [(u32, u32); 4] = [(1280, 720), (1600, 900), (1920, 1080), (2560, 1440)];
pub const CAPS: [u32; 5] = [0, 30, 60, 90, 120];
pub const KEYS: [&str; 19] = [
    "Accelerate",
    "Brake / reverse",
    "Steer left",
    "Steer right",
    "Handbrake",
    "Headlights",
    "Camera",
    "Recover",
    "Weather",
    "Look left",
    "Look right",
    "Windshield wipers",
    "Pedals (hold in cockpit)",
    "Beam mode",
    "Left indicator",
    "Right indicator",
    "Hazard lights",
    "Defroster",
    "Cabin light",
];
pub const HUD_TAB: usize = 5;
pub const TABS: [&str; 6] = [
    "Graphics", "Audio", "Controls", "Gameplay", "Weather", "HUD",
];
pub const ROWS: [&[&str]; TABS.len()] = [
    &[
        "Window mode",
        "Resolution",
        "VSync",
        "Shadows",
        "Forest detail",
        "Reflections",
        "Anti-aliasing",
        "Effects",
        "Bloom",
        "FPS limit",
        "Quality preset",
    ],
    &["Master", "Vehicle", "Environment", "Interface"],
    &KEYS,
    &[
        "ABS",
        "Stability control",
        "Traction control",
        "Units",
        "Lane centering",
        "Route display",
        "Keyboard steering",
        "Mouse sensitivity",
        "Camera auto-return",
        "Invert mouse Y",
        "Steering sensitivity",
        "Controller",
        "Adaptive headlights",
    ],
    &["Weather", "Precipitation", "Time of day", "Dynamic weather"],
    &[
        "Driving HUD (F1)",
        "Speed and power",
        "Map and road hazards",
        "Lights and signals",
        "Lane assist indicator",
        "Driving notices",
        "Impact report",
        "Sprint timing",
    ],
];
pub const PAINT: [(&str, [f32; 3]); 10] = [
    ("Crimson red", [0.54, 0.008, 0.016]),
    ("Pearl white", [0.82, 0.87, 0.91]),
    ("Midnight blue", [0.014, 0.072, 0.21]),
    ("Graphite", [0.082, 0.095, 0.125]),
    ("Obsidian", [0.008, 0.009, 0.012]),
    ("Steel blue", [0.038, 0.076, 0.125]),
    ("Glacier silver", [0.36, 0.62, 0.77]),
    ("Pine green", [0.005, 0.155, 0.108]),
    ("Solar orange", [0.94, 0.145, 0.012]),
    ("Alpine plum", [0.193, 0.019, 0.146]),
];

/// Per-layer preferences remain untouched when F1 hides the entire overlay.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Hud {
    pub visible: bool,
    pub speed: bool,
    pub switches: bool,
    pub lane: bool,
    pub notices: bool,
    pub damage: bool,
    pub timing: bool,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            visible: true,
            speed: true,
            switches: true,
            lane: true,
            notices: true,
            damage: true,
            timing: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Rims,
    Tint,
    Suspension,
    Tires,
    Trim,
}

impl Part {
    pub const ALL: [Self; 5] = [
        Self::Rims,
        Self::Tint,
        Self::Suspension,
        Self::Tires,
        Self::Trim,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rims => "Rims",
            Self::Tint => "Window tint",
            Self::Suspension => "Suspension",
            Self::Tires => "Tires",
            Self::Trim => "Upholstery",
        }
    }

    pub fn options(self) -> &'static [&'static str] {
        match self {
            Self::Rims => &["Factory", "Graphite", "Bronze alloy", "Polished silver"],
            Self::Tint => &["Factory", "Light tint", "Medium tint", "Dark tint"],
            Self::Suspension => &["Standard", "Sport  -25 mm", "Winter  +30 mm"],
            Self::Tires => &["Factory", "Winter friction", "Studded winter"],
            Self::Trim => &["Factory", "Ivory leather", "Cognac leather", "Alcantara"],
        }
    }

    pub fn index(self, s: &Settings) -> usize {
        let value = match self {
            Self::Rims => s.rims,
            Self::Tint => s.tint,
            Self::Suspension => s.suspension,
            Self::Tires => s.tires,
            Self::Trim => s.trim,
        };
        (value as usize) % self.options().len()
    }

    pub fn change(self, s: &mut Settings, step: i32) {
        let next = cycle(self.index(s), self.options().len(), step) as u8;
        match self {
            Self::Rims => s.rims = next,
            Self::Tint => s.tint = next,
            Self::Suspension => s.suspension = next,
            Self::Tires => s.tires = next,
            Self::Trim => s.trim = next,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub language: crate::i18n::Language,
    #[serde(deserialize_with = "read_resolution")]
    pub resolution: Option<(u32, u32)>,
    #[serde(deserialize_with = "read_resolution")]
    pub fullscreen_resolution: Option<(u32, u32)>,
    #[serde(alias = "full", deserialize_with = "read_window_mode")]
    pub window_mode: WindowMode,
    #[serde(skip)]
    pub screen: crate::video::Screen,
    pub vsync: bool,
    pub shadows: u8,
    pub textures: bool,
    pub reflections: bool,
    #[serde(deserialize_with = "read_aa")]
    pub aa: u8,
    pub effects: u8,
    pub bloom: bool,
    pub cap: usize,
    pub volume: [u8; 4],
    #[serde(deserialize_with = "read_bindings")]
    pub binds: [KeyCode; KEYS.len()],
    pub abs: bool,
    pub tc: bool,
    pub esp: bool,
    pub imperial: bool,
    pub assist: bool,
    pub route: bool,
    #[serde(
        default = "legacy_steering",
        alias = "easy_steer",
        deserialize_with = "read_steering"
    )]
    pub steering: Steering,
    pub mouse_sensitivity: u16,
    pub camera_return: bool,
    pub invert_y: bool,
    #[serde(alias = "steering_response", deserialize_with = "read_response")]
    pub steering_sensitivity: u16,
    pub controller: u8,
    pub sprint_bests: BTreeMap<String, crate::sprint::Splits>,
    pub paint: usize,
    pub drivetrain: usize,
    pub rims: u8,
    pub tint: u8,
    pub suspension: u8,
    pub tires: u8,
    pub trim: u8,
    pub hud: Hud,
    pub weather: usize,
    pub snow: u8,
    pub hour: u8,
    pub dynamic: bool,
    pub adaptive_lights: bool,
    pub career: Career,
}
impl Default for Settings {
    fn default() -> Self {
        use KeyCode::*;
        Self {
            language: crate::i18n::Language::default(),
            resolution: None,
            fullscreen_resolution: None,
            window_mode: WindowMode::default(),
            screen: crate::video::Screen::default(),
            vsync: true,
            shadows: 2,
            textures: true,
            reflections: true,
            aa: 2,
            effects: 2,
            bloom: true,
            cap: 0,
            volume: [65, 85, 70, 50],
            binds: [
                KeyW, KeyS, KeyA, KeyD, Space, KeyL, KeyC, KeyR, KeyF, KeyQ, KeyE, KeyB, KeyV,
                KeyH, KeyZ, KeyX, KeyG, KeyT, KeyJ,
            ],
            abs: true,
            tc: true,
            esp: true,
            imperial: false,
            assist: false,
            route: true,
            steering: Steering::Arcade,
            mouse_sensitivity: 100,
            camera_return: true,
            invert_y: false,
            steering_sensitivity: 100,
            controller: 0,
            sprint_bests: BTreeMap::new(),
            paint: 0,
            drivetrain: 0,
            rims: 0,
            tint: 0,
            suspension: 0,
            tires: 0,
            trim: 0,
            hud: Hud::default(),
            weather: 2,
            snow: 10,
            hour: 15,
            dynamic: false,
            adaptive_lights: true,
            career: Career::default(),
        }
    }
}
// Preserve the previous default for old profiles without a mode.
fn legacy_steering() -> Steering {
    Steering::Race
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowMode {
    Windowed,
    #[default]
    Borderless,
    Fullscreen,
}

fn read_window_mode<'de, D: serde::Deserializer<'de>>(input: D) -> Result<WindowMode, D::Error> {
    use serde_json::Value;
    // The old "full" toggle covered the desktop without changing video modes.
    Ok(match Value::deserialize(input)? {
        Value::Bool(false) => WindowMode::Windowed,
        Value::String(mode) if mode.eq_ignore_ascii_case("windowed") => WindowMode::Windowed,
        Value::String(mode) if mode.eq_ignore_ascii_case("fullscreen") => WindowMode::Fullscreen,
        _ => WindowMode::Borderless,
    })
}

fn read_resolution<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<(u32, u32)>, D::Error> {
    use serde_json::Value;
    let size = match Value::deserialize(input)? {
        Value::Number(index) => index
            .as_u64()
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| RES.get(i).copied()),
        Value::String(text) => text
            .split_once(['x', 'X', '×'])
            .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?))),
        Value::Array(values) => serde_json::from_value(Value::Array(values)).ok(),
        _ => None,
    };
    Ok(size.filter(|&(w, h)| (800..=16384).contains(&w) && (450..=16384).contains(&h)))
}

// The previous build stored the steering mode as a boolean and three
// response presets as indices. Retain the player's choice on import.
fn read_steering<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Steering, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Previous(bool),
        Mode(Steering),
    }
    Ok(match Saved::deserialize(input)? {
        Saved::Previous(true) => Steering::Guided,
        Saved::Previous(false) => Steering::Direct,
        Saved::Mode(mode) => mode,
    })
}
fn read_response<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u16, D::Error> {
    Ok(match u16::deserialize(input)? {
        0 => 75,
        1 => 100,
        2 => 115,
        value => value.clamp(40, 180),
    })
}

// Preserve old settings and sprint records when migrating from the edge filter.
fn read_aa<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u8, D::Error> {
    use serde_json::Value;
    Ok(match Value::deserialize(input)? {
        Value::Bool(false) => 0,
        Value::Number(n) => n.as_u64().unwrap_or(2).min(3) as u8,
        _ => 2,
    })
}

/// Fill new actions from unused keys. Older profiles may already use Q or E for steering.
fn read_bindings<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<[KeyCode; KEYS.len()], D::Error> {
    let saved = Vec::<KeyCode>::deserialize(input)?;
    let mut keys = Settings::default().binds;
    for (i, key) in saved.into_iter().take(keys.len()).enumerate() {
        if matches!(
            key,
            KeyCode::Escape | KeyCode::F1 | KeyCode::F3 | KeyCode::F12
        ) || keys[..i].contains(&key)
        {
            continue;
        }
        if let Some(other) = keys.iter().position(|k| *k == key) {
            keys.swap(i, other);
        } else {
            keys[i] = key;
        }
    }
    Ok(keys)
}

pub(crate) fn cycle(n: usize, max: usize, delta: i32) -> usize {
    (n as i32 + delta).rem_euclid(max as i32) as usize
}
/// Accept a quick tap between redraws and allow a reversal before the
/// previous key has come up. The key set still controls held inputs.
#[derive(Default)]
pub struct TurnKeys {
    latest: Option<KeyCode>,
    pending: bool,
}
impl TurnKeys {
    pub fn press(&mut self, key: KeyCode) {
        self.latest = Some(key);
        self.pending = true;
    }
    pub fn consumed(&mut self) {
        self.pending = false;
    }
    fn sample(&self, s: &Settings, keys: &HashSet<KeyCode>) -> f32 {
        let left = s.binds[2];
        let right = s.binds[3];
        let l = keys.contains(&left);
        let r = keys.contains(&right);
        if matches!(s.steering, Steering::Race | Steering::Arcade) && ((l && r) || self.pending) {
            if self.latest == Some(left) {
                return -1.;
            }
            if self.latest == Some(right) {
                return 1.;
            }
        }
        r as u8 as f32 - l as u8 as f32
    }
}
impl Settings {
    pub fn load(path: &Path) -> Self {
        let bytes = std::fs::read(path).ok();
        let mut s: Self = bytes
            .as_deref()
            .and_then(|raw| serde_json::from_slice(raw).ok())
            .unwrap_or_default();
        s.cap %= CAPS.len();
        s.weather %= PRESETS.len();
        if s.paint >= PAINT.len() {
            s.paint = 0;
        }
        for part in Part::ALL {
            part.change(&mut s, 0);
        }
        s.hour %= 24;
        s.snow = s.snow.min(10);
        s.effects %= 3;
        s.controller %= crate::controller::MODES.len() as u8;
        s.mouse_sensitivity = s.mouse_sensitivity.clamp(10, 300);
        s.shadows %= 3;
        s.career.route_progress = s.career.route_progress.min(3);
        s.career.upgrades = s.career.upgrades.min(3);
        s.volume.iter_mut().for_each(|v| *v = (*v).min(100));
        s
    }
    pub fn customization(&self) -> engine_renderer::Customization {
        engine_renderer::Customization {
            rims: self.rims,
            tint: self.tint,
            suspension: self.suspension,
            tires: self.tires,
            trim: self.trim,
        }
    }

    pub fn controls(&self, keys: &HashSet<KeyCode>, trim: usize, turns: &TurnKeys) -> Controls {
        let down = |i: usize| keys.contains(&self.binds[i]) as u8 as f32;
        Controls {
            pedal: down(0) - down(1),
            steer: turns.sample(self, keys),
            analog: false,
            steering: self.steering,
            center_lane: self.assist,
            handbrake: down(4) > 0.,
            abs: self.abs,
            tc: self.tc,
            esp: self.esp,
            trim,
        }
    }
    /// Scale highway corrections without changing parking lock or the handbrake.
    pub fn steering_gain(&self, speed: f32) -> f32 {
        let t = ((speed - 10.) / 16.).clamp(0., 1.);
        let gain = self.steering_sensitivity as f32 / 100.;
        if self.steering == Steering::Race {
            return gain;
        }
        1. + (gain - 1.) * t * t * (3. - 2. * t)
    }
    pub fn sky(&self) -> Weather {
        Weather::new(self.weather, self.hour as f32, self.snow as f32 / 10.)
    }
    pub fn locked(&self, tab: usize, row: usize) -> bool {
        (tab, row) == (0, 1) && self.window_mode == WindowMode::Borderless
    }
    pub fn edit(&mut self, tab: usize, i: usize, d: i32) {
        match (tab, i) {
            (0, 1) => self.change_resolution(d),
            (0, 0) => {
                let modes = [
                    WindowMode::Windowed,
                    WindowMode::Borderless,
                    WindowMode::Fullscreen,
                ];
                let index = modes
                    .iter()
                    .position(|&mode| mode == self.window_mode)
                    .unwrap();
                self.window_mode = modes[cycle(index, modes.len(), d)];
            }
            (0, 2) => self.vsync ^= true,
            (0, 3) => self.shadows = cycle(self.shadows as usize, 3, d) as u8,
            (0, 4) => self.textures ^= true,
            (0, 5) => self.reflections ^= true,
            (0, 6) => self.aa = cycle(self.aa as usize, 4, d) as u8,
            (0, 7) => self.effects = cycle(self.effects as usize, 3, d) as u8,
            (0, 8) => self.bloom ^= true,
            (0, 9) => self.cap = cycle(self.cap, CAPS.len(), d),
            (0, 10) => {
                let next = cycle(self.preset().unwrap_or(1), 3, d);
                self.shadows = next as u8;
                self.effects = next as u8;
                self.textures = next != 0;
                self.aa = next as u8;
                self.reflections = next == 2;
                self.bloom = next == 2;
            }
            (1, _) => self.volume[i] = cycle(self.volume[i] as usize / 5, 21, d) as u8 * 5,
            (3, 0) => self.abs ^= true,
            (3, 1) => self.esp ^= true,
            (3, 2) => self.tc ^= true,
            (3, 3) => self.imperial ^= true,
            (3, 4) => self.assist ^= true,
            (3, 5) => self.route ^= true,
            (3, 6) => {
                let modes = [
                    Steering::Race,
                    Steering::Guided,
                    Steering::Direct,
                    Steering::Arcade,
                ];
                let idx = modes.iter().position(|m| *m == self.steering).unwrap();
                self.steering = modes[cycle(idx, modes.len(), d)];
            }
            (3, 7 | 10) => {
                if let Some((value, min, max)) = self.sensitivity(i) {
                    self.set_sensitivity(
                        i,
                        (value as i32 + d * 5).clamp(min as i32, max as i32) as u16,
                    );
                }
            }
            (3, 8) => self.camera_return ^= true,
            (3, 9) => self.invert_y ^= true,
            (3, 11) => {
                self.controller =
                    cycle(self.controller as usize, crate::controller::MODES.len(), d) as u8
            }
            (3, 12) => self.adaptive_lights ^= true,
            (4, 0) => {
                self.weather = cycle(self.weather, PRESETS.len(), d);
                if self.weather == 6 {
                    self.hour = 23;
                }
            }
            (4, 1) => self.snow = cycle(self.snow as usize, 11, d) as u8,
            (4, 2) => self.hour = cycle(self.hour as usize, 24, d) as u8,
            (4, 3) => self.dynamic ^= true,
            (HUD_TAB, 0) => self.hud.visible ^= true,
            (HUD_TAB, 1) => self.hud.speed ^= true,
            (HUD_TAB, 2) => self.route ^= true,
            (HUD_TAB, 3) => self.hud.switches ^= true,
            (HUD_TAB, 4) => self.hud.lane ^= true,
            (HUD_TAB, 5) => self.hud.notices ^= true,
            (HUD_TAB, 6) => self.hud.damage ^= true,
            (HUD_TAB, 7) => self.hud.timing ^= true,
            _ => (),
        }
    }
    pub fn sensitivity(&self, row: usize) -> Option<(u16, u16, u16)> {
        match row {
            7 => Some((self.mouse_sensitivity, 10, 300)),
            10 => Some((self.steering_sensitivity, 40, 180)),
            _ => None,
        }
    }
    fn set_sensitivity(&mut self, row: usize, value: u16) {
        match row {
            7 => self.mouse_sensitivity = value,
            10 => self.steering_sensitivity = value,
            _ => (),
        }
    }
    pub fn reset_sensitivity(&mut self, row: usize) {
        self.set_sensitivity(row, 100);
    }
    pub fn drag_sensitivity(&mut self, row: usize, progress: f32) {
        if let Some((_, min, max)) = self.sensitivity(row) {
            let step = (progress.clamp(0., 1.) * ((max - min) / 5) as f32).round() as u16;
            self.set_sensitivity(row, min + step * 5);
        }
    }
    fn preset(&self) -> Option<usize> {
        let q = self.shadows;
        (q == self.effects
            && self.textures == (q != 0)
            && self.aa == q
            && self.reflections == (q == 2)
            && self.bloom == (q == 2))
            .then_some(q as usize)
    }
    pub fn label(&self, tab: usize, i: usize) -> String {
        let flag = |b| if b { "On" } else { "Off" };
        let label = match (tab, i) {
            (0, 1) => return self.resolution_label(),
            (0, 0) => match self.window_mode {
                WindowMode::Windowed => "Windowed",
                WindowMode::Borderless => "Borderless",
                WindowMode::Fullscreen => "Fullscreen",
            },
            (0, 2) => flag(self.vsync),
            (0, 3) => ["Off", "1024", "2048"][self.shadows as usize],
            (0, 4) => {
                if self.textures {
                    "High"
                } else {
                    "Medium"
                }
            }
            (0, 5) => {
                if self.reflections {
                    "Forest"
                } else {
                    "Sky"
                }
            }
            (0, 6) => ["Off", "FXAA", "SSAA 1.5x", "SSAA 2x"][self.aa as usize],
            (0, 7) => ["Low", "Medium", "High"][self.effects as usize],
            (0, 8) => flag(self.bloom),
            (0, 9) => {
                if self.cap == 0 {
                    "Unlimited"
                } else {
                    return CAPS[self.cap].to_string();
                }
            }
            (0, 10) => self
                .preset()
                .map_or("Custom", |q| ["Performance", "Balanced", "High"][q]),
            (1, _) => return format!("{} %", self.volume[i]),
            (2, _) => {
                return format!("{:?}", self.binds[i])
                    .trim_start_matches("Key")
                    .to_string();
            }
            (3, 0) => flag(self.abs),
            (3, 1) => flag(self.esp),
            (3, 2) => flag(self.tc),
            (3, 3) => {
                if self.imperial {
                    "mph"
                } else {
                    "km/h"
                }
            }
            (3, 4) => flag(self.assist),
            (3, 5) => flag(self.route),
            (3, 6) => match self.steering {
                Steering::Race => "Race",
                Steering::Arcade => "Arcade",
                Steering::Guided => "Guided",
                Steering::Direct => "Direct",
            },
            (3, 7) => return format!("{} %", self.mouse_sensitivity),
            (3, 8) => flag(self.camera_return),
            (3, 9) => flag(self.invert_y),
            (3, 10) => return format!("{} %", self.steering_sensitivity),
            (3, 11) => crate::controller::MODES[self.controller as usize],
            (3, 12) => flag(self.adaptive_lights),
            (4, 0) => PRESETS[self.weather],
            (4, 1) => return format!("{} %", self.snow * 10),
            (4, 2) => return format!("{:02}:00", self.hour),
            (4, 3) => flag(self.dynamic),
            (HUD_TAB, 0) => flag(self.hud.visible),
            (HUD_TAB, 1) => flag(self.hud.speed),
            (HUD_TAB, 2) => flag(self.route),
            (HUD_TAB, 3) => flag(self.hud.switches),
            (HUD_TAB, 4) => flag(self.hud.lane),
            (HUD_TAB, 5) => flag(self.hud.notices),
            (HUD_TAB, 6) => flag(self.hud.damage),
            (HUD_TAB, 7) => flag(self.hud.timing),
            _ => unreachable!(),
        };
        label.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hud_master_preserves_individual_layers_and_legacy_profiles() {
        let mut s: Settings = serde_json::from_str(
            r#"{"route":false,"binds":["F1","KeyS","KeyA","KeyD","Space","KeyJ"]}"#,
        )
        .unwrap();
        assert!(s.hud.visible && s.hud.switches && !s.route);
        assert!(!s.binds.contains(&KeyCode::F1));
        assert_eq!(s.binds[5], KeyCode::KeyJ);
        assert_eq!(s.binds[18], KeyCode::KeyL);
        s.edit(HUD_TAB, 6, 1);
        s.edit(HUD_TAB, 3, 1);
        let layers = s.hud;
        s.edit(HUD_TAB, 0, 1);
        assert!(!s.hud.visible);
        let mut saved: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(saved.hud, s.hud);
        saved.edit(HUD_TAB, 0, 1);
        assert_eq!(saved.hud, layers);
        assert!(!saved.hud.damage && !saved.hud.switches && !saved.route);
    }

    #[test]
    fn garage_options_wrap_and_survive_reload_with_drivetrain() {
        let mut s = Settings {
            drivetrain: 1,
            ..Default::default()
        };
        for part in Part::ALL {
            assert_eq!(part.index(&s), 0);
            part.change(&mut s, -1);
            assert_eq!(part.index(&s), part.options().len() - 1);
            part.change(&mut s, 1);
            assert_eq!(part.index(&s), 0);
            part.change(&mut s, 1);
            for text in std::iter::once(part.label()).chain(part.options().iter().copied()) {
                assert_ne!(crate::i18n::Language::Ru.tr(text), text);
            }
        }
        let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(saved.drivetrain, 1);
        assert_eq!(saved.customization(), s.customization());
        for part in Part::ALL {
            assert_eq!(part.index(&saved), 1);
        }
    }

    #[test]
    fn quick_tap_and_overlapping_keys_follow_the_latest_press() {
        let mut s = Settings::default();
        s.binds.swap(2, 9);
        let left = s.binds[2];
        let right = s.binds[3];
        let mut keys = HashSet::new();
        let mut steer = TurnKeys::default();
        steer.press(left);
        assert_eq!(steer.sample(&s, &keys), -1.);
        steer.consumed();
        assert_eq!(steer.sample(&s, &keys), 0.);
        keys.insert(right);
        steer.press(right);
        assert_eq!(steer.sample(&s, &keys), 1.);
        keys.insert(left);
        steer.press(left);
        assert_eq!(steer.sample(&s, &keys), -1.);
        assert_eq!(steer.sample(&s, &keys), -1.);
        steer.consumed();
        keys.remove(&left);
        assert_eq!(steer.sample(&s, &keys), 1.);
    }
    #[test]
    fn countersteer_tap_survives_frames_without_a_physics_step() {
        let s = Settings {
            steering: Steering::Arcade,
            ..Settings::default()
        };
        let keys = HashSet::from([s.binds[3]]);
        let mut turns = TurnKeys::default();
        turns.press(s.binds[2]);
        for _ in 0..3 {
            assert_eq!(s.controls(&keys, 0, &turns).steer, -1.);
        }
        turns.consumed();
        assert_eq!(s.controls(&keys, 0, &turns).steer, 1.);
    }
    #[test]
    fn older_profiles_keep_parking_lock_and_default_mouse() {
        let mut s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.mouse_sensitivity, 100);
        assert!(s.camera_return && !s.invert_y);
        assert_eq!(s.steering_gain(60.), 1.);
        assert_eq!(s.steering, Steering::Race);
        for (i, gain) in [(0, 0.75), (1, 1.), (2, 1.15)] {
            s = serde_json::from_str(&format!(r#"{{"easy_steer":true,"steering_response":{i}}}"#))
                .unwrap();
            assert_eq!(s.steering, Steering::Guided);
            assert_eq!(s.steering_gain(60.), gain);
            assert_eq!(s.steering_gain(5.), 1.);
            assert_eq!(s.steering_gain(-12.), 1.);
        }
    }
    #[test]
    fn sensitivity_ranges_and_mode_survive_reload() {
        let mut s = Settings::default();
        for (row, min, max) in [(7, 10, 300), (10, 40, 180)] {
            s.drag_sensitivity(row, -0.5);
            s.edit(3, row, -1);
            assert_eq!(s.sensitivity(row).unwrap().0, min);
            s.edit(3, row, 1);
            assert_eq!(s.sensitivity(row).unwrap().0, min + 5);
            s.drag_sensitivity(row, 1.4);
            s.edit(3, row, 1);
            assert_eq!(s.sensitivity(row).unwrap().0, max);
        }
        for mode in [
            Steering::Arcade,
            Steering::Race,
            Steering::Guided,
            Steering::Direct,
        ] {
            let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            assert_eq!(saved.steering, mode);
            assert_eq!(saved.mouse_sensitivity, 300);
            assert_eq!(saved.steering_sensitivity, 180);
            s.edit(3, 6, 1);
        }
    }
    #[test]
    fn migrate_and_cycle_antialiasing() {
        let mut s: Settings = serde_json::from_str(r#"{"aa":true,"cap":3}"#).unwrap();
        assert_eq!((s.aa, s.cap, s.preset()), (2, 3, Some(2)));
        for aa in [3, 0, 1, 2] {
            s.edit(0, 6, 1);
            let restored: Settings =
                serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            assert_eq!(restored.aa, aa);
        }
        let off: Settings = serde_json::from_str(r#"{"aa":false}"#).unwrap();
        assert_eq!(off.aa, 0);
    }

    #[test]
    fn window_modes_cycle_and_keep_legacy_fullscreen_profiles() {
        let mut s: Settings = serde_json::from_str(r#"{"full":true}"#).unwrap();
        assert_eq!(s.window_mode, WindowMode::Borderless);
        s.edit(0, 0, 1);
        assert_eq!(s.window_mode, WindowMode::Fullscreen);
        s.edit(0, 0, 1);
        assert_eq!(s.window_mode, WindowMode::Windowed);
        s.edit(0, 0, -1);
        s.resolution = Some((1280, 800));
        s.fullscreen_resolution = Some((3440, 1440));
        let saved: Settings = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(saved.window_mode, WindowMode::Fullscreen);
        assert_eq!(saved.resolution, s.resolution);
        assert_eq!(saved.fullscreen_resolution, s.fullscreen_resolution);
        let old: Settings = serde_json::from_str(r#"{"full":false,"resolution":2}"#).unwrap();
        assert_eq!(old.window_mode, WindowMode::Windowed);
        assert_eq!(old.resolution, Some((1920, 1080)));
    }

    #[test]
    fn exact_resolution_or_auto_without_resetting_profile() {
        for (value, expected) in [
            ("2", Some((1920, 1080))),
            (r#""3440 × 1440""#, Some((3440, 1440))),
            (r#""1920 X 1200""#, Some((1920, 1200))),
            ("[1366,768]", Some((1366, 768))),
            ("[4294968576,720]", None),
            ("[0,0]", None),
            ("99", None),
            ("null", None),
            (r#""auto""#, None),
            (r#""1600 x""#, None),
        ] {
            let json = format!(r#"{{"resolution":{value},"paint":7}}"#);
            let s: Settings = serde_json::from_str(&json).unwrap();
            assert_eq!(s.resolution, expected, "{value}");
            assert_eq!(s.paint, 7);
            assert_eq!(s.window_mode, WindowMode::Borderless);
        }
    }

    #[test]
    fn pedal_camera_preserves_custom_controls() {
        let json = r#"{"binds":["KeyW","KeyS","KeyA","KeyD","Space","KeyV","KeyC","KeyR","KeyF","KeyQ","KeyE","KeyB"]}"#;
        let s: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(s.binds[5], KeyCode::KeyV);
        assert_eq!(s.binds[12], KeyCode::KeyL);
        assert_eq!(&s.binds[13..], &Settings::default().binds[13..]);
    }
    #[test]
    fn night_switches_preserve_old_custom_keys() {
        use KeyCode::*;
        let s:Settings=serde_json::from_str(r#"{"binds":["KeyH","KeyS","KeyA","KeyD","Space","KeyT","KeyC","KeyR","KeyF","KeyQ","KeyE","KeyB","KeyV"]}"#).unwrap();
        assert_eq!(
            [s.binds[0], s.binds[5], s.binds[13], s.binds[17]],
            [KeyH, KeyT, KeyW, KeyL]
        );
        assert_eq!(
            s.binds.into_iter().collect::<HashSet<_>>().len(),
            KEYS.len()
        );
    }
    #[test]
    fn wipers_do_not_steal_an_existing_binding() {
        let json = r#"{"binds":["KeyB","KeyS","KeyA","KeyD","Space","KeyL","KeyC","KeyR","KeyF","KeyQ","KeyE"]}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.binds[0], KeyCode::KeyB);
        assert_eq!(settings.binds[11], KeyCode::KeyW);
    }
    #[test]
    fn preserve_custom_keys_and_records_on_upgrade() {
        let json = r#"{"binds":["KeyQ","KeyS","KeyA","KeyD","Space","KeyL","KeyC","KeyR","KeyF"],"sprint_bests":{"Dual motor":[1200,2400,3700]}}"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.binds[0], KeyCode::KeyQ);
        assert_eq!(settings.binds[10], KeyCode::KeyE);
        assert_eq!(
            settings.binds.into_iter().collect::<HashSet<_>>().len(),
            KEYS.len()
        );
        assert_eq!(settings.sprint_bests["Dual motor"][2], 3700);
    }
}
