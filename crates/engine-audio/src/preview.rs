//! Offline mix through the real Kira renderer, without a system output device.
use super::*;
use engine_core::{Controls, Simulation};
use glam::Vec3;
use kira::backend::{Backend, Renderer};

struct Capture(Option<Renderer>);
impl Backend for Capture {
    type Settings = ();
    type Error = ();
    fn setup(_: (), _: usize) -> Result<(Self, u32), ()> {
        Ok((Self(None), 48000))
    }
    fn start(&mut self, renderer: Renderer) -> Result<(), ()> {
        self.0 = Some(renderer);
        Ok(())
    }
}

#[test]
fn driving_mix_has_headroom_and_separation() {
    let d = Definition::read("../../assets/vehicles/model3.json".as_ref()).unwrap();
    let manager = AudioManager::<Capture>::new(Default::default()).unwrap();
    let mut audio = Audio::prepare(&d, manager).unwrap();
    let mut weather = Weather::new(4, 16., 1.);
    let mut sim = Simulation::new(d, weather);
    let mut samples = Vec::new();
    let mut wipers = engine_core::Wipers::default();
    let mix = [84, 83, 83, 50];
    for frame in 0..660 {
        if frame == 298 {
            weather = Weather::new(7, 19., 1.);
        }
        let input = Controls {
            pedal: match frame {
                0..=23 | 260..=294 | 456..=479 => 0.,
                480.. => -1.,
                _ => 1.,
            },
            tc: true,
            abs: true,
            esp: true,
            center_lane: true,
            ..Default::default()
        };
        sim.tick(1. / 60., input, weather);
        let c = sim.car();
        let inside = (190..390).contains(&frame);
        audio.listener(
            c.pos
                + c.rot()
                    * if inside {
                        Vec3::new(-0.45, 1.17, 0.19)
                    } else {
                        Vec3::new(0., 2.52, 6.45)
                    },
            c.pos + c.rot() * Vec3::NEG_Z * 6.,
        );
        wipers.advance(1. / 60., weather, c.speed());
        audio.wipers(wipers, mix, true, inside);
        audio.update(c, weather, &sim.drivers(), mix, true, inside);
        let renderer = audio.manager.backend_mut().0.as_mut().unwrap();
        let mut block = [0.; 1600];
        renderer.on_start_processing();
        renderer.process(&mut block, 2);
        samples.extend(block);
    }
    let peak = samples.iter().copied().map(f32::abs).fold(0., f32::max);
    let rms = (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
    let separation = samples
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[a, b]| (a - b).abs())
        .sum::<f32>()
        / samples.len() as f32;
    println!("Kira 48 kHz, stereo: peak {peak:.4}, RMS {rms:.4}, difference {separation:.4}");
    assert!(samples.iter().all(|v| v.is_finite()));
    assert!(peak < 1. && rms > 0.004 && separation > 0.0004);
    if let Some(path) = std::env::var_os("WINTER_MIX_PREVIEW") {
        use std::io::Write;
        let mut file = std::fs::File::create_new(path).unwrap();
        let bytes = (samples.len() * 2) as u32;
        file.write_all(b"RIFF").unwrap();
        file.write_all(&(36 + bytes).to_le_bytes()).unwrap();
        file.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0").unwrap();
        file.write_all(&48000u32.to_le_bytes()).unwrap();
        file.write_all(&192000u32.to_le_bytes()).unwrap();
        file.write_all(b"\x04\0\x10\0data").unwrap();
        file.write_all(&bytes.to_le_bytes()).unwrap();
        let len = samples.len();
        let pcm: Vec<u8> = samples
            .iter()
            .enumerate()
            .flat_map(|(i, x)| {
                let fade = (i.min(len - i) as f32 / 7200.).min(1.);
                ((x * fade * 32767.) as i16).to_le_bytes()
            })
            .collect();
        file.write_all(&pcm).unwrap();
    }
}
