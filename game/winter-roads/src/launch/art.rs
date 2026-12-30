//! Launch artwork is generated at the client resolution, before DX12 exists.
//! It needs no game assets, camera, HUD, display atlas or menu state.
use crate::{i18n::Language, motion, ui::CREST};
use ab_glyph::{Font, FontArc, ScaleFont, point};
use anyhow::Result;
use image::{
    Rgba, RgbaImage,
    imageops::{FilterType, overlay, resize},
};
use std::{fs, path::PathBuf};

const WHITE: [u8; 3] = [244, 247, 252];
const SILVER: [u8; 3] = [177, 190, 207];

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Phase {
    Assets,
    Graphics,
    Menu,
}

impl Phase {
    pub fn file(self) -> &'static str {
        match self {
            Self::Assets => "loading",
            Self::Graphics => "graphics",
            Self::Menu => "menu",
        }
    }
}

fn smooth(t: f32) -> f32 {
    let v = t.clamp(0., 1.);
    v * v * (3. - 2. * v)
}
fn bell(x: f32) -> f32 {
    1. / (1. + x * x)
}

// Two families of contour lines. A changing gap compresses the lines
// at the folds. Filter the high frequencies before they start to alias.
fn fold(y: f32, edge: f32, span: f32, light: f32, height: f32) -> f32 {
    let d = y - edge;
    let u = d / span;
    let mut v = 0.16 * light * bell(d * 18.);
    if !(0.0..1.0).contains(&u) {
        return v;
    }
    let period = (height * span.abs() / 42.).max(0.01);
    let wave = (u * 42.0).fract();
    let line = (1. - (wave - 0.5).abs() * period).max(0.);
    v += light * (1. - smooth(u)) * (0.035 + 0.69 * line * smooth((period - 1.25) / 1.9));
    v
}

fn background(w: u32, h: u32) -> RgbaImage {
    let mut dst = RgbaImage::new(w, h);
    let hf = h as f32;
    let wf = w as f32;
    let mut seed = 0x9e3779b9_u32;
    // Keep the quiet centre of the composition intact at any aspect ratio.
    for ix in 0..w {
        let x = (ix as f32 + 0.5) / wf;
        let a = 0.31 + 0.073 * (7.1 * x + 0.2).sin() - 0.72 * x;
        let b = 0.84 + 0.14 * (5.2 * x - 0.3).sin() - 0.10 * x;
        let top = -0.42 + 0.78 * x;
        let bottom = 0.16 + 0.32 * (5.7 * x - 0.1).cos();
        let glow = 56. * bell((x - 0.19) * 6.);
        let rim = 91. * bell((x - 0.78) * 7.);
        for iy in 0..h {
            let y = (iy as f32 + 0.5) / hf;
            let top_light = fold(y, a, top, glow, hf);
            let low_light = fold(y, b, bottom, rim, hf);
            let soft = 9. * bell(3.2 * x) * bell((y - a) * 4.)
                + 11. * bell(4. * (x - 1.)) * bell((y - b) * 4.);
            let (base, light) = (9. + soft, top_light + low_light);
            // Fine, stationary dither for dark gradients on 8-bit monitors.
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let k = base + (seed >> 24) as f32 / 123. - 0.5;
            dst.put_pixel(
                ix,
                iy,
                Rgba([
                    (k + 0.61 * light) as u8,
                    (k * 1.19 + 0.79 * light) as u8,
                    (k * 1.5 + light) as u8,
                    255,
                ]),
            );
        }
    }
    dst
}

fn blend(dst: &mut RgbaImage, x: i32, y: i32, color: [u8; 3], alpha: f32) {
    let Some(pixel) = dst.get_pixel_mut_checked(x as u32, y as u32) else {
        return;
    };
    for (out, ink) in pixel.0.iter_mut().zip(color) {
        *out = (*out as f32 + (ink as f32 - *out as f32) * alpha + 0.5) as u8;
    }
}

fn crest(img: &mut RgbaImage, x: f32, y: f32, scale: f32) {
    for [l, t, a, r, b] in CREST {
        let (top, bottom) = (y + t * scale, y + 23. * scale);
        let mut coverage = vec![0.; (56. * scale).ceil() as usize + 2];
        for row in top.floor() as i32..bottom.ceil() as i32 {
            coverage.fill(0.);
            for sub in 0..4 {
                let v = ((row as f32 + (sub as f32 + 0.5) / 4.) - top) / (bottom - top);
                if !(0.0..1.0).contains(&v) {
                    continue;
                }
                let start = x.fract() + (l + (r - l) * v) * scale;
                let end = start + (a + (b - a) * v) * scale;
                for (col, value) in coverage
                    .iter_mut()
                    .enumerate()
                    .take(end.ceil() as usize)
                    .skip(start.floor() as usize)
                {
                    *value += (end.min(col as f32 + 1.) - start.max(col as f32)) * 0.25;
                }
            }
            for (col, &amount) in coverage.iter().enumerate() {
                if amount > 0. {
                    blend(img, x.floor() as i32 + col as i32, row, WHITE, amount);
                }
            }
        }
    }
}

struct Face<'a> {
    font: &'a FontArc,
    size: f32,
    tracking: f32,
    ink: [u8; 3],
}
impl Face<'_> {
    fn draw(&self, img: &mut RgbaImage, s: &str, anchor: [f32; 2], align: f32, opacity: f32) {
        let font = self.font.as_scaled(self.size);
        let advance = |c| font.h_advance(font.glyph_id(c)) + self.tracking;
        let width = s.chars().map(advance).sum::<f32>() - self.tracking;
        let mut x = anchor[0] - width * align;
        for c in s.chars() {
            let mut glyph = font.scaled_glyph(c);
            glyph.position = point(x, anchor[1].round());
            if let Some(outline) = font.outline_glyph(glyph) {
                let min = outline.px_bounds().min;
                outline.draw(|u, v, a| {
                    blend(
                        img,
                        min.x as i32 + u as i32,
                        min.y as i32 + v as i32,
                        self.ink,
                        a * opacity,
                    )
                });
            }
            x += advance(c);
        }
    }
}

fn logo(img: &mut RgbaImage, data: &[u8], left: f32, mid: f32, height: f32) -> Result<f32> {
    let src = image::load_from_memory(data)?.into_rgba8();
    let width = (height * src.width() as f32 / src.height() as f32).round() as u32;
    let small = resize(&src, width, height.round() as u32, FilterType::Lanczos3);
    overlay(
        img,
        &small,
        left.round() as i64,
        (mid - height * 0.5).round() as i64,
    );
    Ok(left + width as f32)
}

pub struct Artwork {
    pub pixels: RgbaImage,
    font: FontArc,
    scale: f32,
    footer: f32,
    language: Language,
    clean: RgbaImage,
}

impl Artwork {
    pub fn new(w: u32, h: u32, language: Language) -> Result<Self> {
        let fonts = PathBuf::from(std::env::var("WINDIR")?).join("Fonts");
        let bold = FontArc::try_from_vec(fs::read(fonts.join("segoeuib.ttf"))?)?;
        let regular = FontArc::try_from_vec(fs::read(fonts.join("segoeui.ttf"))?)?;
        let mut pixels = background(w, h);
        let (wf, hf) = (w as f32, h as f32);
        let scale = (wf / 1280.).min(hf / 720.);
        let cx = wf * 0.5;
        let cy = hf * 0.46;
        let emblem = scale * 2.46;
        crest(&mut pixels, cx - 28. * emblem, cy - 101. * scale, emblem);
        Face {
            font: &bold,
            size: 59. * scale,
            tracking: 8.1 * scale,
            ink: WHITE,
        }
        .draw(&mut pixels, "WINTER ROADS", [cx, cy + 21. * scale], 0.5, 1.);
        let small = scale.max(0.82);
        Face {
            font: &regular,
            size: 19.5 * small,
            tracking: 0.6 * small,
            ink: SILVER,
        }
        .draw(
            &mut pixels,
            "Created by Klieer",
            [cx, cy + 69. * scale],
            0.5,
            1.,
        );
        let footer = hf - 54. * scale;
        let end = logo(
            &mut pixels,
            include_bytes!("../../branding/wgpu.png"),
            wf * 0.05,
            footer,
            42. * small,
        )?;
        logo(
            &mut pixels,
            include_bytes!("../../branding/bevy_logo_dark.png"),
            end + 25. * small,
            footer,
            24. * small,
        )?;
        let cw = (wf * 0.05 + 238. * small).ceil() as u32;
        let ch = (97. * small).ceil() as u32;
        let clean = image::imageops::crop_imm(&pixels, w - cw, h - ch, cw, ch).to_image();
        Ok(Self {
            pixels,
            font: regular,
            scale: small,
            footer,
            language,
            clean,
        })
    }

    pub fn status_origin(&self) -> (u32, u32) {
        (
            self.pixels.width() - self.clean.width(),
            self.pixels.height() - self.clean.height(),
        )
    }

    pub fn phase(&mut self, phase: Phase) {
        self.animate(phase, phase, motion::PAGE, None);
    }

    /// The fixed artwork stays intact. Only the small corner under the
    /// status is restored. Time is shared across phases, including fast loads.
    pub fn animate(&mut self, previous: Phase, phase: Phase, age: f32, time: Option<f32>) {
        let (x, y) = self.status_origin();
        let img = &mut self.pixels;
        overlay(img, &self.clean, x.into(), y.into());
        let s = self.scale;
        let right = img.width() as f32 * 0.95;
        let t = if previous == phase {
            1.
        } else {
            (age / motion::PAGE).clamp(0., 1.)
        };
        // Exchange labels at the dimmest point, avoiding double text on
        // narrow screens. Both languages use the same fixed right edge.
        let (label, alpha, offset) = if phase == Phase::Menu {
            // The first game frame can arrive within a single tick. Never
            // hold it back just to let the outgoing transition complete.
            let a = motion::ease(t);
            (phase, 0.65 + 0.35 * a, 2. * (1. - a))
        } else if t < 0.4 {
            (previous, 1. - t / 0.4, -6. * motion::ease(t / 0.4))
        } else {
            let a = motion::ease((t - 0.4) / 0.6);
            (phase, a, 6. * (1. - a))
        };
        let text = match label {
            Phase::Assets => self.language.pick("Loading", "Загрузка"),
            Phase::Graphics => self
                .language
                .pick("Preparing graphics", "Подготовка графики"),
            Phase::Menu => self.language.pick("Starting", "Запуск"),
        };
        Face {
            font: &self.font,
            size: 18. * s,
            tracking: 0.28 * s,
            ink: SILVER,
        }
        .draw(
            img,
            text,
            [right - 45. * s, self.footer + (5. + offset) * s],
            1.,
            alpha,
        );
        for i in 0..3 {
            let active = |p: Phase| if i <= p as usize { 1. } else { 0. };
            let settled = active(previous) + (active(phase) - active(previous)) * motion::ease(t);
            let wave = time.map_or(0., |seconds| motion::sweep(seconds, i));
            let amount = if time.is_some() {
                let base = settled * 0.34;
                base + (1. - base) * wave
            } else {
                settled
            };
            let ink = std::array::from_fn(|j| {
                let dim = [67., 81., 98.][j];
                (dim + ([166., 209., 255.][j] - dim) * amount).round() as u8
            });
            // Slide along the stroke itself. Integrate both ends across
            // pixel boundaries to keep the 12 px mark smooth at 100% DPI.
            let origin = (self.footer - 6. * s).round();
            let top = origin - 2. * s * wave;
            let bottom = top + (12. * s).round();
            for row in top.floor() as i32..bottom.ceil() as i32 {
                let v = (bottom.min(row as f32 + 1.) - top.max(row as f32)).clamp(0., 1.);
                let x = right - (24. - 8. * i as f32) * s - (row as f32 - origin) * 0.52;
                for col in x.floor() as i32..(x + 4. * s).ceil() as i32 {
                    let a = ((x + 4. * s).min(col as f32 + 1.) - x.max(col as f32)).clamp(0., 1.);
                    blend(img, col, row, ink, a * v);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_is_local_to_the_status_and_loops_on_every_stage() -> Result<()> {
        let mut art = Artwork::new(1280, 720, Language::Ru)?;
        let (x, y) = art.status_origin();
        let background = art.pixels.clone();
        for phase in [Phase::Assets, Phase::Graphics, Phase::Menu] {
            art.animate(phase, phase, 1., Some(0.));
            let first = art.pixels.clone();
            art.animate(phase, phase, 1., Some(motion::PAGE));
            assert_ne!(art.pixels, first);
            assert!(
                art.pixels
                    .enumerate_pixels()
                    .all(|(i, j, p)| (i >= x && j >= y) || p == background.get_pixel(i, j))
            );
            art.animate(phase, phase, 1., Some(3. * motion::PAGE));
            assert_eq!(first, art.pixels);
        }
        Ok(())
    }

    // Fixed durations for an inspectable loop, without a timer in the game.
    #[test]
    #[ignore = "explicitly export a motion review sequence"]
    fn export_motion() -> Result<()> {
        let folder = PathBuf::from(std::env::var("WINTER_MOTION_DIR")?);
        fs::create_dir_all(&folder)?;
        let mut art = Artwork::new(1280, 720, Language::Ru)?;
        let phases = [Phase::Assets, Phase::Graphics, Phase::Menu];
        for i in 0..270 {
            let age = ((i + 15) % 90) as f32 / 60.;
            let stage = (i + 15) / 90 % 3;
            let previous = phases[(stage + 2) % 3];
            art.animate(previous, phases[stage], age, Some(i as f32 / 60.));
            if i == 0 {
                art.pixels.save(folder.join("screen.png"))?;
            }
            image::imageops::crop_imm(&art.pixels, 960, 612, 320, 108)
                .to_image()
                .save(folder.join(format!("frame-{i:03}.png")))?;
        }
        Ok(())
    }

    #[test]
    fn stage_changes_leave_no_text_behind() -> Result<()> {
        for (w, h, lang) in [
            (800, 450, Language::En),
            (1280, 720, Language::Ru),
            (3840, 450, Language::Ru),
        ] {
            let mut art = Artwork::new(w, h, lang)?;
            art.phase(Phase::Assets);
            let original = art.pixels.clone();
            art.animate(Phase::Assets, Phase::Graphics, 0.15, Some(0.35));
            assert_ne!(original, art.pixels);
            art.phase(Phase::Graphics);
            assert_ne!(original, art.pixels);
            art.phase(Phase::Menu);
            art.phase(Phase::Assets);
            assert_eq!(original, art.pixels);
        }
        Ok(())
    }
}
