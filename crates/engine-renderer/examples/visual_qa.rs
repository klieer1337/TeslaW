//! Capture fixed views with the production DX12 renderer, without touching game settings.
//! cargo run --release -p engine-renderer --example visual_qa -- baseline 120
use anyhow::{Context, Result, ensure};
use engine_core::{Car, Definition, Simulation, Weather};
use engine_renderer::{Frame, Renderer, View};
use engine_scene::Assets;
use glam::Vec3;
use std::{fs, io::Write, path::Path, sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

#[derive(Default)]
struct Capture(Option<Result<()>>);

impl ApplicationHandler for Capture {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        self.0 = Some(run(el));
        el.exit();
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

fn main() -> Result<()> {
    let mut capture = Capture::default();
    EventLoop::new()?.run_app(&mut capture)?;
    capture.0.context("capture did not run")?
}

fn run(el: &ActiveEventLoop) -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    let cover = args.next_if(|arg| arg == "--cover").is_some();
    let optics = args.next_if(|arg| arg == "--optics").is_some();
    let squall_only = args.next_if(|arg| arg == "--squall").is_some();
    let display_only = args.next_if(|arg| arg == "--display").is_some();
    let steering_only = args.next_if(|arg| arg == "--steering").is_some();
    let timber_only = args.next_if(|arg| arg == "--timber").is_some();
    let sleet_only = args.next_if(|arg| arg == "--sleet").is_some();
    let summit_only = args.next_if(|arg| arg == "--summit").is_some();
    let label = args.next().context("expected run name, e.g. baseline")?;
    ensure!(
        !label.is_empty()
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
        "invalid run name"
    );
    let samples = args
        .next()
        .map(|n| n.parse::<usize>())
        .transpose()?
        .unwrap_or(0);
    #[cfg(feature = "visual-tools")]
    let reference = match args.next().as_deref() {
        Some("--unclipped") => true,
        None => false,
        Some(option) => anyhow::bail!("unknown option: {option}"),
    };
    ensure!(
        args.next().is_none(),
        "unexpected option (use --features visual-tools for --unclipped)"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = root.join("captures/visual").join(label);
    fs::create_dir_all(output.parent().unwrap())?;
    fs::create_dir(&output).context("use a fresh run name to preserve earlier captures")?;
    let def = Definition::read(&root.join("assets/vehicles/model3.json"))?;
    let assets = Assets::load(&root.join("assets"), &def)?;
    let size = if cover {
        PhysicalSize::new(2560, 1440)
    } else {
        PhysicalSize::new(1280, 720)
    };
    let attr = Window::default_attributes()
        .with_inner_size(size)
        .with_visible(false);
    let window = Arc::new(el.create_window(attr)?);
    let mut gfx = Renderer::new(window, assets)?;
    gfx.enable_external_cyrillic()?;
    #[cfg(feature = "visual-tools")]
    let mut forest = {
        gfx.set_unclipped_spruces(reference);
        let mut csv = fs::File::create(output.join("spruces.csv"))?;
        writeln!(csv, "scene,unclipped,near,far,hdr")?;
        csv
    };
    gfx.resize(size.width, size.height, false);
    gfx.ui.begin(size.width, size.height);
    let mut log = fs::File::create(output.join("frames.csv"))?;
    writeln!(log, "scene,frame,draw_ms")?;
    let mut gpu = fs::File::create(output.join("gpu.csv"))?;
    writeln!(
        gpu,
        "scene,sample,near_ms,far_ms,hdr_ms,post_ms,rear_ms,lamps_ms"
    )?;
    let drivers = Simulation::new(def.clone(), Weather::new(0, 12., 1.)).drivers();

    for (name, preset, hour, station) in [
        ("optics_sky", 0, 23.067, 2400.),
        ("optics_live", 0, 23.067, 2400.),
        ("optics_empty", 0, 23.067, 2400.),
        ("optics_low", 0, 23.067, 2400.),
        ("optics_traffic", 0, 23.067, 2400.),
        ("optics_fog", 5, 23.067, 2400.),
        ("optics_rain", 7, 23.067, 2400.),
        ("optics_off", 0, 23.067, 2400.),
        ("optics_broken", 0, 23.067, 2400.),
        ("optics_passenger", 0, 23.067, 2400.),
        ("optics_passenger_empty", 0, 23.067, 2400.),
        ("squall_trail", 3, 14., 33.),
        ("squall_track", 4, 12., 33.),
        ("squall_clean", 4, 12., 33.),
        ("squall_storm", 6, 23., 33.),
        ("squall_cockpit", 3, 10., 52.),
        ("squall_pools", 7, 17.8, 24.),
        ("squall_rain", 7, 22., 24.),
        ("squall_ice", 0, 16.9, 704.),
        ("squall_fog", 5, 23., 71.),
        ("squall_fog_off", 5, 23., 71.),
        ("squall_crosswind", 4, 15., 29.),
        ("glare_front", 6, 22., 24.),
        ("glare_plain", 6, 22., 24.),
        ("glare_far", 6, 22., 24.),
        ("glare_rear", 7, 22., 24.),
        ("glare_lod", 0, 23., 8192.),
        ("glare_dent", 6, 22., 24.),
        ("glare_profile", 0, 22., 24.),
        ("glare_player", 6, 22., 24.),
        ("inside_idle", 0, 15., 24.),
        ("inside_accel", 0, 15., 24.),
        ("inside_brake", 0, 15., 24.),
        ("inside_mirror", 0, 15., 24.),
        ("inside_turn", 0, 15., 24.),
        ("inside_drive", 0, 15., 24.),
        ("inside_night", 7, 22., 24.),
        ("pane_idle", 7, 12., 24.),
        ("pane_mid", 7, 12., 24.),
        ("pane_clear", 7, 12., 24.),
        ("pane_frost", 4, 15., 24.),
        ("pane_dark", 7, 21., 30.),
        ("pane_snow", 2, 15., 45.),
        ("pane_exterior", 7, 12., 89.),
        ("pane_fast", 7, 17.68, 96.),
        ("pane_low", 7, 12., 24.),
        ("pane_park", 0, 16., 24.),
        #[cfg(feature = "visual-tools")]
        ("pane_without", 0, 16., 24.),
        ("pane_rest_front", 0, 16., 24.),
        ("pane_rest_top", 0, 13., 24.),
        ("pane_tip", 7, 12., 24.),
        ("pane_full", 7, 12., 24.),
        ("pane_controls", 7, 14., 24.),
        ("glacier", 0, 16.65, 103.),
        ("glacier_off", 0, 16.65, 103.),
        ("glacier_night", 0, 22., 103.),
        ("glacier_rain", 7, 17.65, 103.),
        ("glacier_face", 0, 17.05, 83.),
        ("glacier_drops", 7, 11., 103.),
        ("glacier_frost", 4, 12., 103.),
        ("glacier_glass", 0, 14., 103.),
        ("glacier_pass", 0, 14., 103.),
        ("glacier_roof", 0, 13., 552.),
        ("summit", 0, 9.5, 65.),
        ("summit_spray", 3, 10., 90.),
        ("summit_mist", 7, 23., 90.),
        ("summit_evening", 0, 16.9, 49.),
        ("lodge", 2, 15., 28.),
        ("lodge_night", 0, 22., 28.),
        ("village_dusk", 0, 17.8, 24.),
        ("pass", 0, 14., 510.),
        ("gondola", 0, 12.5, 499.),
        ("gondola_moved", 0, 12.5, 499.),
        ("gondola_dusk", 0, 17.65, 503.),
        ("winter_road", 2, 15., 0.),
        ("village_night", 2, 23., 28.),
        ("exterior", 2, 15., 0.),
        ("exterior_off", 2, 15., 0.),
        ("exterior_fxaa", 2, 15., 0.),
        ("exterior_2x", 2, 15., 0.),
        ("forest", 2, 14., 0.),
        ("pavement", 1, 13., 0.),
        ("steering", 1, 13., 0.),
        ("steering_neutral", 1, 13., 0.),
        ("steering_left", 1, 13., 0.),
        ("steering_right", 1, 13., 0.),
        ("steering_back", 1, 13., 0.),
        ("steering_night", 0, 23., 0.),
        ("mirrors", 2, 15., 0.),
        ("mirrors_empty", 2, 15., 0.),
        ("lod_near", 1, 13., 0.),
        ("lod_far", 1, 13., 0.),
        ("clear", 0, 10., 0.),
        ("dawn", 0, 6.85, 0.),
        ("sunset", 0, 17.30, 0.),
        ("snow", 2, 15., 0.),
        ("packed", 3, 10., 0.),
        ("blizzard", 4, 12., 0.),
        ("slush", 7, 11., 0.),
        ("rain", 7, 11., 0.),
        ("ice", 1, 14., 691.),
        ("night", 6, 23., 0.),
        ("night_dry", 0, 23., 0.),
        ("rain_lights", 7, 23., 0.),
        ("rain_dark", 7, 23., 0.),
        ("rain_broken", 7, 23., 0.),
        ("rain_dimmer", 7, 23., 0.),
        ("rain_no_bloom", 7, 23., 0.),
        ("rain_no_reflections", 7, 23., 0.),
        ("twilight", 0, 17.8, 0.),
        ("sunrise", 0, 6.35, 0.),
        ("night_mirrors", 6, 23., 0.),
        ("snow_low", 2, 15., 0.),
        ("snow_1024", 2, 15., 0.),
        ("snow_no_sun_shadows", 2, 15., 0.),
        ("screen_day", 0, 14.25, 235.),
        ("screen_night", 0, 23.75, 235.),
        ("screen_wide", 0, 14.25, 235.),
        ("screen_trip", 0, 23.75, 235.),
        ("screen_touch", 0, 14.25, 235.),
        ("screen_blind", 0, 23.75, 235.),
        ("screen_wipers", 0, 14.25, 235.),
        ("screen_cockpit", 0, 14.25, 235.),
        ("screen_cockpit_night", 0, 23.75, 235.),
        ("screen_solo", 0, 14.25, 235.),
        ("screen_ice", 0, 15., 563.),
        ("screen_reverse", 0, 14.25, 235.),
        ("screen_reverse_empty", 0, 14.25, 235.),
        ("screen_reverse_off", 0, 14.25, 235.),
        ("screen_reverse_night", 0, 23.75, 235.),
        ("screen_turned", 0, 9.5, 755.),
        ("sky_day", 0, 13., 0.),
        ("sky_day_far", 0, 13., 4096.),
        ("sky_night", 0, 23., 0.),
        ("sky_night_far", 0, 23., 4096.),
        ("sky_night_step", 0, 23., 4097.),
        ("beam_traffic", 0, 23., 0.),
        ("beam_unshadowed", 0, 23., 0.),
        ("beam_left", 0, 23., 0.),
        ("beam_right", 0, 23., 0.),
        ("beam_intact", 0, 23., 0.),
        ("beam_off", 0, 23., 0.),
        ("beam_broken", 0, 23., 0.),
        ("beam_steer", 0, 23., 0.),
        ("beam_low", 0, 23., 0.),
        ("beam_brake", 7, 23., 0.),
        ("beam_park", 7, 23., 0.),
        ("beam_reverse", 7, 23., 0.),
        ("beam_crest", 0, 23., 410.),
        ("beam_rain", 7, 23., 190.),
        ("beam_dusk", 0, 18.27, 0.),
        ("beam_fog", 5, 5., 100.),
        ("precision_body", 1, 13., 0.),
        ("precision_body_far", 1, 13., 8192.),
        ("precision_rim", 1, 13., 0.),
        ("precision_rim_far", 1, 13., 8192.),
        ("precision_cabin", 1, 13., 0.),
        ("precision_cabin_far", 1, 13., 8192.),
        ("tablet_close", 1, 13., 0.),
        ("tablet_far", 1, 13., 8192.),
        ("glass_driver", 1, 13., 8192.),
        ("glass_driver_empty", 1, 13., 8192.),
        ("glass_center", 1, 13., 8192.),
        ("glass_center_empty", 1, 13., 8192.),
        ("glass_passenger", 1, 13., 8192.),
        ("glass_passenger_empty", 1, 13., 8192.),
        ("traffic_close", 1, 13., 0.),
        ("traffic_far", 1, 13., 8192.),
        ("traffic_step", 1, 13., 8192.003),
    ] {
        if (cover && name != "glacier_face") || optics != name.starts_with("optics_") {
            continue;
        }
        if squall_only && !name.starts_with("squall_") {
            break;
        }
        if (timber_only || sleet_only || summit_only) && name.starts_with("squall_") {
            continue;
        }
        if steering_only && !name.starts_with("steering") {
            continue;
        }
        if display_only
            && !["screen_", "tablet_", "precision_cabin"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
        {
            continue;
        }
        if timber_only && name == "pane_idle" {
            break;
        }
        if sleet_only && (name.starts_with("glare_") || name.starts_with("inside_")) {
            continue;
        }
        if sleet_only && name == "glacier" {
            break;
        }
        if summit_only && name == "exterior" {
            break;
        }
        let mut weather = Weather::new(preset, hour, 1.);
        if name == "slush" {
            // A thaw while snow is still present on the ground.
            weather.cover = 0.47;
        }
        let mut car = Car::spawn(station);
        if optics {
            car.distance = station;
            car.vel = car.rot() * Vec3::NEG_Z * if name == "optics_low" { 9. } else { 238. / 3.6 };
            car.pitch = (engine_core::road::elevation(station + 1.)
                - engine_core::road::elevation(station - 1.))
                * 0.5;
            if name == "optics_broken" {
                car.dents.ends[..2].fill(0.95);
            }
        }
        if name.starts_with("squall_") {
            if matches!(name, "squall_track" | "squall_clean") {
                weather.precip = 0.;
            }
            let speed = if matches!(name, "squall_track" | "squall_clean") {
                0.
            } else {
                29.
            };
            car.vel = car.rot() * Vec3::NEG_Z * speed;
            if name == "squall_crosswind" {
                car.yaw += 0.19;
            }
            for wheel in &mut car.wheels {
                wheel.normal = 4439.;
                wheel.slip = if name == "squall_crosswind" {
                    0.36
                } else {
                    0.044
                };
                wheel.omega = speed / def.radius;
            }
        }
        if matches!(name, "summit_spray" | "summit_mist") {
            car.vel = car.rot() * Vec3::NEG_Z * 41.;
        }
        if name == "pane_fast" {
            car.vel = car.rot() * Vec3::NEG_Z * 41.;
        }
        if name.starts_with("precision_") || name.starts_with("tablet_") {
            car.yaw = 0.;
            car.steer = 0.057;
        }
        let (eye, aim, fov) = match name {
            "squall_track" | "squall_clean" => (
                Vec3::new(-1.04, 0.65, 7.6),
                Vec3::new(-0.49, 0.08, 4.2),
                52.,
            ),
            "squall_trail" | "squall_rain" => {
                (Vec3::new(-3.1, 1.66, 6.65), Vec3::new(0., 0.74, 0.3), 49.)
            }
            "squall_cockpit" => (Vec3::from(def.eye), Vec3::new(-0.26, 0.64, -9.), 75.),
            "squall_crosswind" | "squall_storm" => {
                (Vec3::new(0., 2.52, 6.95), Vec3::new(0., 0.98, -3.3), 53.)
            }
            "squall_pools" | "squall_ice" => {
                (Vec3::new(0., 0.48, -2.36), Vec3::new(0.12, 0.02, -8.2), 64.)
            }
            "inside_mirror" | "inside_turn" => (
                Vec3::new(-0.205, 1.128, 0.17),
                Vec3::new(0.048, 1.104, -0.275),
                27.,
            ),
            "inside_drive" | "inside_night" => {
                (Vec3::from(def.eye), Vec3::new(-0.26, 0.64, -9.), 75.)
            }
            "glare_player" => (Vec3::new(5.1, 1.38, -5.7), Vec3::new(0., 0.78, -1.12), 22.),
            "pane_controls" => (
                Vec3::new(-0.02, 1.04, -0.09),
                Vec3::new(0., 0.848, -0.62),
                23.,
            ),
            "pane_rest_top" | "pane_tip" => {
                (Vec3::new(0., 2.85, -1.84), Vec3::new(0., 0.96, -1.05), 31.)
            }
            "pane_rest_front" | "pane_exterior" => (
                Vec3::new(-1.6, 1.77, -2.36),
                Vec3::new(-0.2, 1.11, -0.71),
                43.,
            ),
            s if s.starts_with("pane_") => (def.eye.into(), Vec3::new(-0.26, 0.64, -9.), 75.),
            "glacier" | "glacier_off" | "glacier_night" | "glacier_rain" => {
                (Vec3::new(3.12, 1.52, 4.87), Vec3::new(0., 0.97, 0.28), 36.)
            }
            "glacier_glass" | "glacier_pass" | "glacier_frost" | "glacier_drops" => (
                Vec3::new(-2.51, 1.56, 0.18),
                Vec3::new(-0.74, 1.02, -0.12),
                38.,
            ),
            "glacier_roof" => (Vec3::new(0.86, 3.55, 3.7), Vec3::new(0., 1.1, 0.), 45.),
            "glacier_face" => (
                Vec3::new(-3.48, 1.12, -4.58),
                Vec3::new(0., 0.92, -0.25),
                37.,
            ),
            "summit_spray" | "summit_mist" => {
                (Vec3::new(-2.2, 1.69, 5.95), Vec3::new(0., 1.05, -1.), 41.)
            }
            "summit" | "summit_evening" | "village_dusk" | "village_night" | "winter_road" => {
                (Vec3::new(0., 2.8, 7.2), Vec3::new(0., 1.35, -4.), 52.)
            }
            "lodge" | "lodge_night" => (
                Vec3::new(-4.4, 1.12, 3.8),
                Vec3::new(0.35, 1.17, -0.25),
                47.,
            ),
            "gondola" | "gondola_moved" | "gondola_dusk" => {
                (Vec3::new(-1.25, 1.53, 7.8), Vec3::new(0.1, 1.52, -4.), 46.)
            }
            "pass" => (Vec3::new(0., 1.3, -2.5), Vec3::new(0., 1.4, -12.), 58.),
            "tablet_close" | "tablet_far" => (
                Vec3::new(-0.02, 1.04, -0.09375),
                Vec3::new(0., 0.848, -0.625),
                23.,
            ),
            "glass_driver" | "glass_driver_empty" => {
                (def.eye.into(), Vec3::new(-0.92, 0.96, -0.56), 22.)
            }
            "glass_center" | "glass_center_empty" => {
                (def.eye.into(), Vec3::new(0., 1.206, -0.25), 22.)
            }
            "glass_passenger" | "glass_passenger_empty" => {
                (def.eye.into(), Vec3::new(0.92, 0.96, -0.56), 14.)
            }
            "traffic_close" | "traffic_far" | "traffic_step" => (Vec3::ZERO, Vec3::NEG_Z, 38.),
            "precision_body" | "precision_body_far" => {
                (Vec3::new(-3.9, 1.22, -4.7), Vec3::Y * 0.75, 32.)
            }
            "precision_rim" | "precision_rim_far" => (
                Vec3::new(-2.2, 0.42, -1.62),
                Vec3::new(-0.74, 0.36, -1.445),
                37.,
            ),
            "precision_cabin" | "precision_cabin_far" => {
                (Vec3::from(def.eye), Vec3::new(-0.32, 0.78, -0.65), 70.)
            }
            "beam_traffic" | "beam_unshadowed" => {
                (Vec3::new(0., 7., 6.), Vec3::new(0., 0., -13.), 49.)
            }
            "beam_brake" | "beam_park" | "beam_reverse" | "beam_dusk" | "beam_rain" => {
                (Vec3::new(0., 2.52, 6.45), Vec3::new(0., 1.08, -3.3), 53.)
            }
            n if n.starts_with("beam_") => {
                (Vec3::new(0., 1.16, -0.85), Vec3::new(0., 0.54, -8.), 65.)
            }
            name if name.starts_with("screen_") => {
                let reverse = name.starts_with("screen_reverse");
                if name == "screen_turned" {
                    car.yaw += std::f32::consts::PI;
                }
                if reverse {
                    car.steer = 0.13;
                }
                car.vel = car.rot() * Vec3::NEG_Z * if reverse { -2.5 } else { 34.5 };
                car.battery_kw = if name == "screen_night" { -37. } else { 89. };
                car.distance = 12586.;
                car.consumed_wh = 2980.;
                car.recovered_wh = 465.;
                (
                    Vec3::new(-0.02, 1.04, -0.09),
                    Vec3::new(0., 0.848, -0.62),
                    23.,
                )
            }
            "optics_passenger" | "optics_passenger_empty" => {
                (def.eye.into(), Vec3::new(0.92, 0.96, -0.56), 14.)
            }
            n if n.starts_with("optics_") => {
                (Vec3::from(def.eye), Vec3::new(-0.26, 0.64, -9.), 75.)
            }
            "mirrors" | "mirrors_empty" | "night_mirrors" => {
                (Vec3::from(def.eye), Vec3::new(-0.26, 0.64, -9.), 75.)
            }
            "dawn" => (Vec3::new(4.05, 0.75, 4.63), Vec3::new(-0.15, 0.95, 0.), 34.),
            "sunset" => (Vec3::new(3.4, 0.72, -4.92), Vec3::new(-0.02, 0.96, 0.), 35.),
            "steering" => {
                car.steer = 0.24;
                (Vec3::from(def.eye), Vec3::new(-0.45, 0.78, -0.65), 70.)
            }
            n if n.starts_with("steering_") => {
                car.steer = match n {
                    "steering_neutral" => 0.,
                    "steering_left" => -0.125,
                    "steering_back" => 0.247,
                    _ => 0.125,
                };
                (Vec3::from(def.eye), Vec3::new(-0.45, 0.79, -0.52), 35.)
            }
            "forest" => (Vec3::new(8.7, 1.35, 0.), Vec3::new(16., 3., -9.), 52.),
            "pavement" => (Vec3::new(-1.6, 0.29, -3.), Vec3::new(-1.6, 0., -4.), 53.),
            "exterior" | "exterior_off" | "exterior_fxaa" | "exterior_2x" => {
                (Vec3::new(-3.9, 1.22, -4.7), Vec3::Y * 0.75, 32.)
            }
            "snow"
            | "night"
            | "night_dry"
            | "rain_lights"
            | "rain_dark"
            | "rain_broken"
            | "rain_dimmer"
            | "rain_no_bloom"
            | "rain_no_reflections"
            | "twilight"
            | "sunrise"
            | "snow_low"
            | "snow_1024"
            | "snow_no_sun_shadows" => (Vec3::new(0., 2.52, 6.45), Vec3::new(0., 1.08, -3.3), 53.),
            _ => (Vec3::new(0., 0.9, -2.4), Vec3::new(0., 0.15, -7.), 65.),
        };
        if name.starts_with("beam_") {
            car.pitch = (engine_core::road::elevation(station + 1.)
                - engine_core::road::elevation(station - 1.))
                * 0.5;
            if matches!(name, "beam_left" | "beam_broken") {
                car.dents.ends[1] = 0.95;
            }
            if matches!(name, "beam_right" | "beam_broken") {
                car.dents.ends[0] = 0.95;
            }
            if name == "beam_reverse" {
                car.vel = car.rot() * Vec3::Z * 2.5;
            }
            if name == "beam_steer" {
                car.steer = 0.32;
            }
            if name == "beam_brake" {
                car.brake = 1.;
            }
        }
        let mut camera = View {
            eye: car.pos + car.rot() * eye,
            aim: car.pos + car.rot() * aim,
            fov,
        };
        let mut traffic = drivers.map(|mut driver| {
            driver.s += station;
            driver
        });
        if name.starts_with("glare_") {
            for d in &mut traffic {
                d.s = station + 188.;
            }
            if name != "glare_player" {
                let mut other = engine_core::Driver::new(station + 26., -1., 19.);
                other.brake = true;
                if name == "glare_dent" {
                    other.dents.ends[1] = 0.99;
                }
                let rot = glam::Quat::from_rotation_y(-other.yaw());
                let (eye, aim, fov) = match name {
                    "glare_rear" => (Vec3::new(-4.4, 1.55, 5.9), Vec3::new(0., 0.85, 1.04), 23.),
                    "glare_far" => (Vec3::new(8.2, 1.8, -10.9), Vec3::new(0., 0.76, 0.), 37.),
                    "glare_lod" => (Vec3::new(10.3, 1.9, -34.), Vec3::new(0., 0.82, 0.), 9.),
                    "glare_profile" => {
                        (Vec3::new(6.7, 1.42, -2.5), Vec3::new(0., 0.94, -0.55), 26.)
                    }
                    _ => (Vec3::new(5.1, 1.38, -5.7), Vec3::new(0., 0.78, -1.12), 22.),
                };
                camera = View {
                    eye: other.pos() + rot * eye,
                    aim: other.pos() + rot * aim,
                    fov,
                };
                traffic[0] = other;
            }
        }
        if name.starts_with("sky_") {
            camera.eye = Vec3::new(0., 42., -station);
            camera.aim = camera.eye + Vec3::new(0., 1., -1.);
            camera.fov = 55.;
        }
        if name == "glacier_pass" {
            traffic[0] = engine_core::Driver::new(station, -1., 0.);
        }
        if matches!(name, "beam_traffic" | "beam_unshadowed") {
            traffic[0] = engine_core::Driver::new(12., 1., 0.);
        }
        if name == "beam_rain" {
            traffic[0].s = station + 35.;
            traffic[4].s = station + 19.;
            traffic[4].brake = true;
        }
        if name.starts_with("screen_") && !name.starts_with("screen_reverse") {
            traffic[0].s = station + 12.;
            traffic[1].s = station + 35.;
            traffic[3].s = station + 24.;
            traffic[3].brake = true;
            traffic[4].s = station + 4.;
        } else if name.starts_with("screen_reverse") {
            traffic[0].s = station + 142.;
            traffic[4].s = station + 65.;
        }
        if name.starts_with("screen_reverse") && name != "screen_reverse_empty" {
            traffic[2].s = station - 11.;
            traffic[4].s = station - 14.;
        }
        gfx.imperial = name.starts_with("screen_reverse");
        gfx.console.page = match name {
            "screen_wide" => engine_renderer::ConsolePage::Expanded,
            "screen_trip" => engine_renderer::ConsolePage::Trip,
            _ => engine_renderer::ConsolePage::Map,
        };
        if name == "screen_blind" {
            traffic[4].s = station - 2.;
        }
        if name == "screen_touch" {
            camera = View::console(&car, 16. / 9.);
        }
        gfx.console.assist = name.starts_with("screen_") && !name.starts_with("screen_reverse");
        gfx.console.russian = name.starts_with("screen_") && name != "screen_turned";
        if name.starts_with("screen_cockpit") {
            camera = View {
                eye: car.pos + car.rot() * Vec3::from(def.eye),
                aim: car.pos + car.rot() * Vec3::new(-0.26, 0.64, -9.),
                fov: 75.,
            };
        }
        if name.starts_with("rain_") || matches!(name, "night_dry" | "twilight" | "sunrise") {
            traffic[0].s = 28.;
            traffic[4].s = 16.;
            traffic[4].brake = name != "rain_dimmer";
            if name == "rain_broken" {
                car.dents.ends[0] = 0.9;
                traffic[4].dents.ends[2] = 0.9;
            }
        }
        if matches!(name, "mirrors" | "night_mirrors") {
            traffic[2].s = -9.;
            traffic[4].s = -12.;
        }
        if optics {
            for d in &mut traffic {
                d.s = station + 280.;
            }
            if matches!(name, "optics_sky" | "optics_live" | "optics_passenger") {
                traffic[2].s = station - 8.;
                traffic[3].s = station - 12.;
                traffic[4].s = station - 8.;
            }
            if name == "optics_traffic" {
                traffic[0] = engine_core::Driver::new(station + 55., -1., 19.);
            }
        }
        if name.starts_with("glass_") {
            if name.ends_with("_empty") {
                for d in &mut traffic {
                    d.s = station + 120.;
                }
            } else {
                traffic[2].s = station - 8.;
                traffic[3].s = station - 12.;
                traffic[4].s = station - 8.;
            }
        }
        if name.starts_with("traffic_") {
            let other = engine_core::Driver::new(35., 1., 0.);
            traffic[0] = other;
            traffic[0].s += station;
            let yaw = glam::Quat::from_rotation_y(other.yaw() - traffic[0].yaw());
            let target = traffic[0].pos();
            camera.eye = target + yaw * Vec3::new(-2.75, 1.58, 3.75);
            camera.aim = target + yaw * Vec3::new(-0.25, 0.93, 0.);
        }
        if matches!(name, "lod_near" | "lod_far") {
            // Magnify the same oncoming car either side of the 32 m transition.
            let target = traffic[0].pos();
            let range = if name == "lod_near" { 31.9 } else { 32.1 };
            camera = View {
                eye: target + Vec3::new(-0.15, 0.052, 1.).normalize() * range,
                aim: target + Vec3::Y * 0.74,
                fov: 6.,
            };
        }
        let mut wipers = engine_core::Wipers::default();
        if name.starts_with("pane_") {
            if name == "pane_controls" {
                for _ in 0..2 {
                    wipers.cycle();
                }
            }
            let ticks = match name {
                "pane_idle" | "pane_low" | "pane_park" => 0,
                "pane_fast" => 19,
                "pane_tip" => 14,
                "pane_full" => 37,
                "pane_mid" | "pane_exterior" => 25,
                "pane_clear" => 68,
                "pane_frost" => 50,
                "pane_dark" => 30,
                _ => 100,
            };
            for _ in 0..ticks {
                wipers.advance(1. / 60., weather, car.speed());
            }
        }
        if matches!(name, "inside_idle" | "inside_accel" | "inside_brake") {
            camera = View::footwell(&car);
        }
        if name.starts_with("inside_") {
            let (input, brake, accel) = match name {
                "inside_accel" => (1., false, Vec3::NEG_Z * 4.),
                "inside_brake" => (-1., true, Vec3::Z * 5.),
                "inside_turn" => (0., false, Vec3::X * 5.3),
                _ => (0., false, Vec3::ZERO),
            };
            for _ in 0..55 {
                car.cabin.step(
                    input,
                    brake,
                    car.body(),
                    car.body() * accel * engine_core::STEP,
                    0.,
                    engine_core::STEP,
                );
            }
        }
        if name == "screen_wipers" {
            wipers.select(engine_core::WiperMode::Fast);
        }
        let mut frame = Frame {
            wipers,
            camera,
            car: &car,
            drivers: if name == "screen_solo"
                || name.starts_with("precision_")
                || name.starts_with("tablet_")
            {
                &[]
            } else {
                &traffic
            },
            vehicle: &def,
            time: if name == "gondola_moved" { 4.5 } else { 2.5 },
            weather,
            color: match name {
                name if name.starts_with("screen_") => [0.54, 0.008, 0.016],
                "glacier_face" => [0.54, 0.008, 0.016],
                s if s.starts_with("glacier") => [0.038, 0.076, 0.125],
                _ => [0.54, 0.58, 0.62],
            },
            customization: Default::default(),
            optics: if name == "screen_blind" {
                engine_renderer::Optics {
                    blink: [false, true],
                    ..Default::default()
                }
            } else {
                Default::default()
            },
            lights: (optics && name != "optics_off")
                || (name.starts_with("squall_") && name != "squall_fog_off")
                || name.starts_with("glare_")
                || matches!(name, "inside_night" | "steering_night")
                || name.starts_with("pane_")
                || name.starts_with("snow")
                || name.starts_with("glacier")
                || matches!(
                    name,
                    "village_night"
                        | "village_dusk"
                        | "lodge_night"
                        | "winter_road"
                        | "summit_evening"
                        | "summit_mist"
                        | "gondola_dusk"
                )
                || (name.starts_with("beam_")
                    && !matches!(
                        name,
                        "beam_off" | "beam_brake" | "beam_park" | "beam_reverse"
                    ))
                || matches!(
                    name,
                    "screen_night" | "screen_reverse" | "screen_cockpit_night"
                )
                || (name.starts_with("rain_") && name != "rain_dark")
                || matches!(
                    name,
                    "night"
                        | "night_dry"
                        | "twilight"
                        | "sunrise"
                        | "night_mirrors"
                        | "exterior"
                        | "exterior_off"
                        | "exterior_fxaa"
                        | "exterior_2x"
                        | "mirrors"
                        | "mirrors_empty"
                ),
            shadows: match name {
                "snow_1024" | "beam_low" => 1,
                "snow_no_sun_shadows" | "beam_unshadowed" => 0,
                _ => 2,
            },
            reflections: (!optics || name == "optics_live")
                && name != "glacier_off"
                && !name.starts_with("precision_")
                && !matches!(name, "rain_no_reflections" | "screen_reverse_off"),
            textures: name != "snow_low",
            aa: match name {
                _ if cover || optics => 3,
                name if name.starts_with("sky_") => 0,
                "exterior_off" => 0,
                "exterior_fxaa" => 1,
                "exterior_2x" => 3,
                _ => 2,
            },
            bloom: !matches!(name, "rain_no_bloom" | "glare_plain"),
            effects: if name == "pane_low" { 0 } else { 2 },
        };
        #[cfg(feature = "visual-tools")]
        if name == "pane_without" {
            gfx.inspect_wipers(false);
        }
        let path = output.join(format!("{name}.png"));
        gfx.draw(&frame, None)?;
        #[cfg(feature = "visual-tools")]
        {
            let active = frame.lights
                && weather.day() < 0.99
                && frame.shadows != 0
                && !matches!(name, "beam_broken" | "optics_broken");
            ensure!(
                (gfx.lamp_draws() > 0) == active,
                "{name}: unexpected lamp draw count"
            );
            ensure!(
                gfx.draws()[3] == if frame.bloom { 5 } else { 2 },
                "{name}: incorrect bloom pass count"
            );
        }
        #[cfg(feature = "visual-tools")]
        let mut probe;
        #[cfg(feature = "visual-tools")]
        if name.starts_with("squall_") && name != "squall_clean" {
            probe = car.clone();
            gfx.record_tracks(&frame);
            for i in 1..=64 {
                let lag = (64 - i) as f32 * 0.25;

                probe.pos = engine_core::road::point(
                    station - lag,
                    engine_core::road::INNER + lag * lag * 0.007,
                );
                probe.distance = i as f32 * 0.25;
                let record = Frame {
                    car: &probe,
                    time: frame.time - lag / 24.,
                    ..frame
                };
                gfx.record_tracks(&record);
            }
            frame.car = &probe;
        }
        gfx.draw(&frame, Some(&path))?;
        #[cfg(feature = "visual-tools")]
        if name == "pane_without" {
            gfx.inspect_wipers(true);
        }
        #[cfg(feature = "visual-tools")]
        {
            let [near, far, hdr] = gfx.spruce_counts();
            writeln!(forest, "{name},{reference},{near},{far},{hdr}")?;
            ensure!(
                frame.textures || near + far + hdr == 0,
                "geometry in low mode"
            );
            if weather.day() == 0. || frame.shadows == 0 || weather.clouds >= 0.94 {
                ensure!(near + far == 0, "instances in disabled cascades");
            }
        }
        if cover || optics {
            continue;
        }
        let rgb = image::open(&path)?.into_rgb8();
        let data = rgb.as_raw();
        // Compare solid surfaces after translation. For the mirrors move
        // only traffic out of shot and check that all three feeds respond.
        let check = match name {
            "inside_accel" => Some(("inside_idle", 743, 240, 131, 268, 4800..29000)),
            "inside_brake" => Some(("inside_idle", 480, 273, 226, 223, 9000..45500)),
            "glare_plain" => Some(("glare_front", 964, 365, 85, 78, 0..60)),
            "inside_turn" => Some(("inside_mirror", 322, 184, 430, 385, 21000..85000)),
            "pane_without" => Some(("pane_park", 540, 204, 540, 195, 0..10)),
            "pane_clear" => Some(("pane_idle", 540, 220, 375, 185, 1800..19400)),
            "pane_mid" => Some(("pane_idle", 540, 220, 375, 185, 2700..21800)),
            "glacier_pass" => Some(("glacier_glass", 268, 430, 530, 155, 1000..80000)),
            "glacier_off" => Some(("glacier", 353, 319, 350, 164, 6500..57401)),
            "gondola_moved" => Some(("gondola", 395, 133, 61, 65, 620..3800)),
            "precision_rim_far" => Some(("precision_rim", 975, 78, 265, 300, 0..200)),
            "precision_cabin_far" => Some(("precision_cabin", 85, 460, 205, 170, 0..140)),
            "precision_body_far" => Some(("precision_body", 208, 464, 61, 64, 0..160)),
            // The projected road and the car heading legitimately change with station.
            // Compare fixed controls only. Both captures must still contain a speed glyph.
            "tablet_far" => Some(("tablet_close", 46, 90, 530, 118, 0..120)),
            "screen_solo" => Some(("screen_day", 155, 210, 355, 190, 2500..38000)),
            "screen_wipers" => Some(("screen_day", 626, 460, 570, 90, 7500..48000)),
            "screen_trip" => Some(("screen_night", 640, 150, 510, 345, 5000..174000)),
            "screen_blind" => Some(("screen_night", 146, 274, 416, 271, 5100..105000)),
            // The night cabin profile darkens the interior seen through the
            // side pane, so the traffic-only delta is intentionally a little
            // smaller than the original 4,000-pixel floor.
            "glass_driver_empty" => Some(("glass_driver", 511, 312, 130, 96, 3500..12481)),
            // The same material pass is visible through the passenger pane.
            "glass_passenger_empty" => Some(("glass_passenger", 626, 321, 94, 77, 1600..7239)),
            "glass_center_empty" => Some(("glass_center", 604, 361, 72, 57, 1200..4105)),
            "traffic_far" => Some(("traffic_close", 855, 546, 150, 80, 0..800)),
            "traffic_step" => Some(("traffic_far", 427, 317, 57, 55, 0..160)),
            _ => None,
        };
        if let Some((reference, x0, y0, width, height, range)) = check {
            let near = image::open(output.join(format!("{reference}.png")))?.into_rgb8();
            let mut changed = 0;
            for y in y0..y0 + height {
                for x in x0..x0 + width {
                    if near.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x, y)[1]) > 12 {
                        changed += 1;
                    }
                }
            }
            println!(
                "{name} | {changed} changed pixels out of {}",
                width * height
            );
            ensure!(
                range.contains(&changed),
                "{name}: {changed} pixels changed, expected {range:?}"
            );
            // The opposite pedal stays put. Bloom must still respond to
            // the visible headlamp after removing off-body highlights.
            if let Some((xrange, yrange, min, max)) = match name {
                "inside_accel" => Some((480..706, 273..496, 0, 180)),
                "inside_brake" => Some((743..874, 240..508, 0, 180)),
                "glare_plain" => Some((580..726, 358..459, 400, 12000)),
                _ => None,
            } {
                let mut count = 0;
                for y in yrange {
                    for x in xrange.clone() {
                        count += usize::from(
                            near.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x, y)[1]) > 12,
                        );
                    }
                }
                ensure!(
                    (min..=max).contains(&count),
                    "{name}: secondary region changed by {count} pixels"
                );
            }
            if name == "pane_clear" || name == "pane_mid" {
                let occluded = (500..620)
                    .flat_map(|y| (420..690).map(move |x| (x, y)))
                    .filter(|&(x, y)| near.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x, y)[1]) > 12)
                    .count();
                ensure!(
                    occluded < 30,
                    "windshield leaked onto dashboard: {occluded}"
                );
            }
            if name == "pane_without" {
                let pixels = (399..440)
                    .flat_map(|y| (540..1080).map(move |x| (x, y)))
                    .filter(|&(x, y)| near.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x, y)[1]) > 12)
                    .count();
                println!("Parked blades below sightline | {pixels} pixels");
                ensure!(pixels < 3200, "parked arms too conspicuous: {pixels}");
            }
            if name == "tablet_far" {
                let count = (136..208)
                    .flat_map(|y| (58..122).map(move |x| (x, y)))
                    .filter(|&(x, y)| rgb.get_pixel(x, y)[1] < 100)
                    .count();
                ensure!(
                    (900..3000).contains(&count),
                    "missing dashboard digit: {count}"
                );
            }
        }
        if name == "screen_touch" {
            use engine_renderer::ConsoleAction::*;
            for (p, action) in [
                ([425., 589.], Lights),
                ([518., 589.], Defrost),
                ([612., 589.], Wipers),
                ([703., 589.], Assist),
                ([794., 589.], Map),
                ([886., 589.], Dome),
                ([305., 365.], Expand),
            ] {
                ensure!(
                    gfx.console_action(&car, p) == Some(action),
                    "missed {action:?} at {p:?}, hit {:?}",
                    gfx.console_action(&car, p)
                );
            }
        }
        if name.starts_with("sky_") && (name.ends_with("_far") || name.ends_with("_step")) {
            let origin = if name.starts_with("sky_day") {
                "sky_day.png"
            } else {
                "sky_night.png"
            };
            let origin = image::open(output.join(origin))?.into_rgb8();
            ensure!(
                *data == *origin.as_raw(),
                "{name}: sky shifted during translation"
            );
        }
        ensure!(
            rgb.dimensions() == (size.width, size.height) && data.iter().max() != data.iter().min(),
            "{name}: empty or wrong-sized capture"
        );
        if matches!(
            name,
            "screen_reverse_empty" | "screen_reverse_off" | "screen_night"
        ) {
            let other = if name == "screen_night" {
                "screen_day.png"
            } else {
                "screen_reverse.png"
            };
            let reference = image::open(output.join(other))?.into_rgb8();
            let mut diff = 0;
            for y in 205..590 {
                for x in 500..1180 {
                    if reference.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x, y)[1]) > 18 {
                        diff += 1;
                    }
                }
            }
            let min = if name == "screen_reverse_empty" {
                1200
            } else {
                60000
            };
            ensure!(
                diff > min,
                "{name} display failed to respond, changed {diff} pixels"
            );
        }
        if let Some(reference) = match name {
            "beam_unshadowed" => Some("beam_traffic"),
            "beam_right" => Some("beam_left"),
            "beam_off" | "beam_low" | "beam_steer" => Some("beam_intact"),
            "beam_broken" => Some("beam_off"),
            "beam_park" => Some("beam_brake"),
            "beam_reverse" => Some("beam_park"),
            n if n.starts_with("rain_") && n != "rain_lights" => Some("rain_lights"),
            _ => None,
        } {
            let lit = image::open(output.join(format!("{reference}.png")))?.into_rgb8();
            // Mean channel loss in fixed road/traffic patches. Keep the
            // broken lamp checks well away from the dented car geometry.
            let loss = |x0: u32, y0: u32, w: u32, h: u32, channel: usize| {
                let mut sum = 0.;
                for y in y0..y0 + h {
                    for x in x0..x0 + w {
                        sum += lit.get_pixel(x, y)[channel] as f32
                            - rgb.get_pixel(x, y)[channel] as f32;
                    }
                }
                sum / (w * h) as f32
            };
            match name {
                "beam_unshadowed" => {
                    ensure!(
                        loss(628, 199, 24, 61, 1) < -30.,
                        "traffic does not block the beam"
                    );
                    ensure!(
                        loss(467, 200, 25, 61, 1).abs() < 4.,
                        "shadow covers adjacent lane"
                    );
                }
                "beam_right" => {
                    ensure!(loss(438, 368, 64, 48, 1) > 20., "incorrect left beam");
                    ensure!(loss(786, 368, 64, 48, 1) < -20., "incorrect right beam");
                }
                "beam_off" => ensure!(loss(612, 361, 56, 48, 1) > 70., "missing road illumination"),
                "beam_broken" => ensure!(
                    loss(612, 361, 56, 48, 1).abs() < 2.,
                    "failed lamps still light the road"
                ),
                "beam_low" => ensure!(
                    loss(612, 361, 56, 48, 1).abs() < 6.,
                    "low quality loses near beam"
                ),
                "beam_steer" => ensure!(
                    loss(438, 368, 64, 48, 1) > 10. && loss(786, 368, 64, 48, 1) < -10.,
                    "beam did not follow steering"
                ),
                "beam_park" => ensure!(
                    loss(522, 510, 52, 42, 0) > 100.,
                    "brakes should work with lights off"
                ),
                "beam_reverse" => {
                    ensure!(loss(605, 659, 76, 41, 2) < -36., "missing reverse spill");
                    ensure!(
                        loss(544, 527, 25, 13, 2) < -65.,
                        "missing white reversing strip"
                    );
                    ensure!(
                        loss(525, 513, 15, 11, 2).abs() < 15.,
                        "white light fills rear housing"
                    );
                }
                "rain_dark" => ensure!(loss(529, 339, 136, 35, 1) > 22., "low beams missing"),
                "rain_broken" => {
                    ensure!(loss(477, 350, 68, 33, 1) > 8., "left beam stayed on");
                    ensure!(
                        loss(735, 335, 19, 32, 0) > 12.,
                        "broken rear lamp still reflects"
                    );
                    ensure!(loss(776, 335, 19, 32, 0).abs() < 4., "healthy lamp lost");
                }
                "rain_no_bloom" => ensure!(loss(535, 268, 44, 18, 2) > 6., "missing lamp scatter"),
                _ => ensure!(
                    loss(729, 339, 73, 40, 0) > 5.,
                    "missing brake light reflection"
                ),
            }
        }
        if name.starts_with("exterior_") {
            let high = image::open(output.join("exterior.png"))?.into_rgb8();
            let changed = data
                .iter()
                .zip(high.as_raw())
                .filter(|(a, b)| a.abs_diff(**b) > 5)
                .count();
            ensure!(
                changed > 500,
                "anti-aliasing setting has no effect in {name}"
            );
        }
        if name == "mirrors_empty" {
            // Same camera, light and weather. Only the two cars behind us moved.
            let nearby = image::open(output.join("mirrors.png"))?.into_rgb8();
            for (pane, x0, y0, x1, y1) in [
                ("driver", 275, 425, 390, 492),
                ("center", 995, 265, 1210, 323),
            ] {
                let mut changed = 0;
                for y in y0..y1 {
                    for x in x0..x1 {
                        if nearby.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x, y)[1]) > 23 {
                            changed += 1;
                        }
                    }
                }
                println!("mirror {pane} | {changed} pixels changed with close traffic");
                ensure!(changed > 125, "rear traffic missing from {pane} mirror");
            }
        }
        if name == "snow" {
            // Both fixed canopy patches lost nearly all contrast when bark
            // height was accidentally passed through a flat varying.
            for x0 in [0, 960] {
                let mut detail = 0u32;
                for y in 60..200 {
                    for x in x0..x0 + 319 {
                        detail +=
                            rgb.get_pixel(x, y)[1].abs_diff(rgb.get_pixel(x + 1, y)[1]) as u32;
                    }
                }
                ensure!(detail > 2 * 319 * 140, "missing spruce detail at x={x0}");
            }
        }
        if samples > 0
            && (name == "screen_day"
                || name.starts_with("snow")
                || matches!(
                    name,
                    "night"
                        | "gondola"
                        | "village_dusk"
                        | "summit_spray"
                        | "clear"
                        | "mirrors"
                        | "night_mirrors"
                        | "rain"
                        | "rain_lights"
                        | "twilight"
                ))
        {
            // Exercise the rotating probe refresh cycle as well as static captures.
            for _ in 0..30 {
                frame.time += 1. / 60.;
                gfx.draw(&frame, None)?;
            }
            gfx.reset_profile();
            let mut timings = Vec::with_capacity(samples);
            for _ in 0..samples {
                // Alternate refresh and reuse at 60 Hz. Do not phase-lock the display to the
                // eight-frame GPU query interval.
                frame.time += if name == "screen_day" {
                    1. / 59.
                } else {
                    1. / 60.
                };
                let t = Instant::now();
                gfx.draw(&frame, None)?;
                timings.push(t.elapsed().as_secs_f64() * 1000.);
            }
            for (i, t) in timings.iter().enumerate() {
                writeln!(log, "{name},{i},{t:.6}")?;
            }
            let extra = gfx.profile_extra();
            if name == "screen_day" {
                let mut times: Vec<_> = gfx
                    .profile_display()
                    .iter()
                    .copied()
                    .filter(|v| *v > 0.)
                    .collect();
                times.sort_by(f32::total_cmp);
                if !times.is_empty() {
                    println!(
                        "Display GPU | {} active samples | median {:.4} ms, p95 {:.4} ms",
                        times.len(),
                        times[times.len() / 2],
                        times[(times.len() * 95).div_ceil(100) - 1]
                    );
                }
            }
            ensure!(
                extra.len() == gfx.profile().len() && gfx.profile_lamps().len() == extra.len(),
                "mismatched GPU samples"
            );
            for (i, [near, far, hdr]) in gfx.profile().iter().copied().enumerate() {
                let [post, rear] = extra[i];
                let lamps = gfx.profile_lamps()[i];
                if !frame.lights || weather.day() >= 0.99 || frame.shadows == 0 {
                    ensure!(lamps == 0., "{name}: stale lamp timing");
                }
                if weather.day() == 0. || frame.shadows == 0 || weather.clouds >= 0.94 {
                    ensure!(near == 0. && far == 0., "{name}: stale shadow timing");
                }
                if !matches!(name, "mirrors" | "night_mirrors" | "screen_day") {
                    ensure!(rear == 0., "{name}: stale rear timing");
                }
                writeln!(
                    gpu,
                    "{name},{i},{near:.6},{far:.6},{hdr:.6},{post:.6},{rear:.6},{lamps:.6}"
                )?;
            }
            if !extra.is_empty() {
                ensure!(
                    extra.iter().any(|v| v[0] > 0.),
                    "{name}: no post timestamps"
                );
                if matches!(name, "mirrors" | "night_mirrors") {
                    ensure!(
                        extra.iter().any(|v| v[1] > 0.),
                        "{name}: no rear timestamps"
                    );
                }
            }
            timings.sort_by(f64::total_cmp);
            let percentile = |p: usize| timings[(samples * p).div_ceil(100) - 1];
            println!(
                "{name} | {samples} draws | wall p50 {:.3} ms, p95 {:.3} ms",
                percentile(50),
                percentile(95)
            );
        }
    }
    Ok(())
}
