//! Offline tileable micro-surface data. No external images or network needed.
//! RG encodes surface slope, B relief/albedo, A roughness variation.
use glam::Vec2;
use image::{Rgba, RgbaImage};
use rayon::prelude::*;
const N: u32 = 512;
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut m = (x as u32).wrapping_mul(0x1f123bb5) ^ (y as u32).wrapping_mul(0x5f356495) ^ seed;
    m = (m ^ (m >> 16)).wrapping_mul(0x7feb352d);
    m = (m ^ (m >> 15)).wrapping_mul(0x846ca68b);
    ((m ^ (m >> 16)) >> 8) as f32 / 16777216.
}
fn noise(p: Vec2, n: i32, m: i32) -> f32 {
    let g = p * Vec2::new(n as f32, m as f32);
    let b = g.floor();
    let t = g - b;
    let u = t * t * (3. - 2. * t);
    let s = |x: i32, y: i32| {
        hash(
            (b.x as i32 + x).rem_euclid(n),
            (b.y as i32 + y).rem_euclid(m),
            139,
        )
    };
    (s(0, 0) * (1. - u.x) + s(1, 0) * u.x) * (1. - u.y)
        + (s(0, 1) * (1. - u.x) + s(1, 1) * u.x) * u.y
}
fn stone(p: Vec2, freq: i32) -> f32 {
    let g = p * freq as f32;
    let b = g.floor();
    let mut a = 4_f32;
    let mut c = 4_f32;
    let mut tint = 0.;
    for i in -1..=1 {
        for j in -1..=1 {
            let x = (b.x as i32 + i).rem_euclid(freq);
            let y = (b.y as i32 + j).rem_euclid(freq);
            let offset = Vec2::new(hash(x, y, 473), hash(x, y, 159));
            let d = (g - b - Vec2::new(i as f32, j as f32) - offset).length_squared();
            if d < a {
                c = a;
                a = d;
                tint = hash(x, y, 3289);
            } else {
                c = c.min(d);
            }
        }
    }
    ((c.sqrt() - a.sqrt()) * 5.).clamp(0., 1.) * (0.46 + 0.54 * tint)
}
fn field(id: usize, p: Vec2) -> (f32, f32) {
    let grain = noise(p, 357, 357);
    let fine = noise(p, 153, 153);
    let broad = noise(p, 9, 9);
    let h = match id {
        0 => 0.43 * stone(p, 81) + 0.25 * stone(p, 157) + 0.18 * grain + 0.08 * fine + 0.06 * broad,
        1 => {
            0.19 * grain
                + 0.17 * fine
                + 0.15 * noise(p, 62, 55)
                + 0.21 * noise(p, 19, 23)
                + 0.18 * broad
                + 0.10 * stone(p, 96)
        }
        2 => {
            let bend = p + Vec2::X * (noise(p, 6, 9) * 0.024 + noise(p, 20, 19) * 0.011);
            0.41 * noise(bend, 46, 7)
                + 0.22 * noise(bend, 118, 16)
                + 0.21 * noise(bend, 161, 39)
                + 0.16 * grain
        }
        _ => {
            0.58 * stone(p + Vec2::splat(noise(p, 24, 24) * 0.006), 68)
                + 0.15 * fine
                + 0.17 * grain
                + 0.10 * broad
        }
    };
    (h, 0.44 * broad + 0.28 * fine + 0.28 * grain)
}
fn main() -> anyhow::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/textures");
    for (id, name) in ["aggregate", "powder", "bark", "leather"]
        .iter()
        .enumerate()
    {
        let data: Vec<_> = (0..N * N)
            .into_par_iter()
            .map(|i| field(id, Vec2::new((i % N) as f32, (i / N) as f32) / N as f32))
            .collect();
        let at = |x: u32, y: u32| data[((y % N) * N + x % N) as usize];
        let image = RgbaImage::from_fn(N, N, |x, y| {
            let (h, r) = at(x, y);
            let a = at(x + N - 1, y).0 - at(x + 1, y).0;
            let b = at(x, y + N - 1).0 - at(x, y + 1).0;
            Rgba(
                [0.5 + a * 0.68, 0.5 + b * 0.68, h, r]
                    .map(|v| (v.clamp(0., 1.) * 255.).round() as u8),
            )
        });
        image.save(root.join(format!("{name}.png")))?;
        println!("{name} | {N} x {N} RGBA8 linear");
    }
    Ok(())
}
