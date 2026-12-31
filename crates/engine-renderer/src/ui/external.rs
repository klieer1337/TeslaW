//! Extend both the external overlay and the cabin display with one shared atlas.
use super::*;
use crate::{Renderer, gpu::texture, pipeline::group};
use wgpu::{BindingResource, TexelCopyBufferLayout, TextureFormat, TextureUsages};

impl Canvas {
    pub fn measure(&self, size: f32, bold: bool, text: &str) -> f32 {
        self.text_width(size, bold, text)
    }

    fn external_font() -> Result<(Self, Vec<u8>)> {
        // A fresh table and image, never the Arc shared with an in-world display.
        let (mut canvas, mut pixels) = Self::new()?;
        let glyphs = Arc::get_mut(&mut canvas.glyphs).expect("new canvas owns its glyphs");
        pixels.resize(2048 * 2048, 0);
        for glyph in glyphs.values_mut() {
            glyph.uv[1] *= 0.5;
            glyph.uv[3] *= 0.5;
        }
        let path = std::path::PathBuf::from(std::env::var("WINDIR")?).join("Fonts");
        for (face, name) in ["segoeui.ttf", "segoeuib.ttf"].iter().enumerate() {
            let font = FontArc::try_from_vec(std::fs::read(path.join(name))?)?;
            let font = font.as_scaled(PxScale::from(88.));
            for (index, ch) in ('А'..='я').chain("Ёё·".chars()).enumerate() {
                let cell = face * 100 + index;
                let (x, y) = (cell % 20 * 102 + 2, 1024 + cell / 20 * 102 + 2);
                let mut g = font.scaled_glyph(ch);
                g.position = point(0., font.ascent());
                let advance = font.h_advance(g.id);
                let outline = font
                    .outline_glyph(g)
                    .ok_or_else(|| anyhow::anyhow!("Missing glyph {ch}"))?;
                let b = outline.px_bounds();
                anyhow::ensure!(
                    b.width() < 100. && b.height() < 100.,
                    "Oversized glyph {ch}"
                );
                outline.draw(|a, b, v| {
                    pixels[(y + b as usize) * 2048 + x + a as usize] = (v * 255.) as u8
                });
                glyphs.insert(
                    (face == 1, ch),
                    Glyph {
                        rect: [b.min.x, b.min.y, b.width(), b.height()],
                        uv: [x as f32, y as f32, b.width(), b.height()].map(|v| v / 2048.),
                        advance,
                    },
                );
            }
        }
        Ok((canvas, pixels))
    }
}
impl Renderer {
    pub fn enable_external_cyrillic(&mut self) -> Result<()> {
        if self.external_font.is_some() {
            return Ok(());
        }
        let (ui, pixels) = Canvas::external_font()?;
        let font = texture(
            &self.d,
            2048,
            2048,
            TextureFormat::R8Unorm,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            1,
        );
        self.q.write_texture(
            font.as_image_copy(),
            &pixels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2048),
                rows_per_image: None,
            },
            font.size(),
        );
        self.external_font = Some(group(
            &self.d,
            &self.layouts.ui,
            &[
                BindingResource::TextureView(&font.create_view(&Default::default())),
                BindingResource::Sampler(&self.sampler),
            ],
        ));
        self.display.set_font(&ui);
        self.ui = ui;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_fonts_keep_the_original_glyphs_and_pixels() {
        let (old, pixels) = Canvas::new().unwrap();
        let (new, extended) = Canvas::external_font().unwrap();
        assert_eq!(&pixels[..], &extended[..pixels.len()]);
        for bold in [false, true] {
            assert_eq!(old.measure(22., bold, "Русский"), 0.);
            assert!(new.measure(22., bold, "Ёжик") > 0.);
            assert_eq!(
                old.measure(22., bold, "Drive 52"),
                new.measure(22., bold, "Drive 52")
            );
        }
    }
}
