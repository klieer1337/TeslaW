mod external;
use ab_glyph::{Font, FontArc, PxScale, ScaleFont, point};
use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use std::{collections::HashMap, sync::Arc};
pub type Color = [f32; 4];
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Ink {
    p: [f32; 2],
    uv: [f32; 2],
    color: Color,
}
#[derive(Default)]
struct Glyph {
    uv: [f32; 4],
    rect: [f32; 4],
    advance: f32,
}
pub struct Canvas {
    glyphs: Arc<HashMap<(bool, char), Glyph>>,
    pub(crate) vertices: Vec<Ink>,
    pub width: f32,
    pub height: f32,
}
impl Canvas {
    pub(crate) fn new() -> Result<(Self, Vec<u8>)> {
        let mut glyphs = HashMap::new();
        let mut pixels = vec![0; 2048 * 1024];
        let path = std::path::PathBuf::from(std::env::var("WINDIR")?).join("Fonts");
        for (index, name) in ["segoeui.ttf", "segoeuib.ttf"].iter().enumerate() {
            let font = FontArc::try_from_vec(std::fs::read(path.join(name))?)?;
            let font = font.as_scaled(PxScale::from(88.));
            for (idx, ch) in (32u8..=126).map(char::from).chain("°–".chars()).enumerate() {
                let cell = idx + index * 100;
                let (x, y) = (cell % 20 * 102 + 2, cell / 20 * 102 + 2);
                let mut g = font.scaled_glyph(ch);
                g.position = point(0., font.ascent());
                let mut entry = Glyph {
                    advance: font.h_advance(g.id),
                    ..Default::default()
                };
                if let Some(outline) = font.outline_glyph(g) {
                    let b = outline.px_bounds();
                    entry.rect = [b.min.x, b.min.y, b.width(), b.height()];
                    entry.uv = [
                        x as f32 / 2048.,
                        y as f32 / 1024.,
                        b.width() / 2048.,
                        b.height() / 1024.,
                    ];
                    outline.draw(|a, b, v| {
                        pixels[(y + b as usize) * 2048 + x + a as usize] = (v * 255.) as u8
                    });
                }
                glyphs.insert((index == 1, ch), entry);
            }
        }
        Ok((
            Self {
                glyphs: Arc::new(glyphs),
                vertices: Vec::with_capacity(15000),
                width: 1280.,
                height: 720.,
            },
            pixels,
        ))
    }
    pub(crate) fn layer(&self) -> Self {
        Self {
            glyphs: self.glyphs.clone(),
            vertices: Vec::with_capacity(15000),
            width: self.width,
            height: self.height,
        }
    }
    pub(crate) fn text_width(&self, size: f32, bold: bool, s: &str) -> f32 {
        s.chars()
            .filter_map(|ch| self.glyphs.get(&(bold, ch)))
            .map(|g| g.advance * size / 88.)
            .sum()
    }
    pub fn begin(&mut self, w: u32, h: u32) {
        self.vertices.clear();
        let scale = (w as f32 / 1280.).min(h as f32 / 720.);
        self.width = w as f32 / scale;
        self.height = h as f32 / scale;
    }
    fn vertex(&self, [x, y]: [f32; 2], uv: [f32; 2], color: Color) -> Ink {
        Ink {
            p: [x * 2. / self.width - 1., 1. - y * 2. / self.height],
            uv,
            color,
        }
    }
    /// Two edges of a filled strip in canvas coordinates. A collapsed edge draws a triangle.
    pub fn strip(&mut self, a: [[f32; 2]; 2], b: [[f32; 2]; 2], color: Color) {
        self.shaded_strip(a, b, [color; 2], [color; 2]);
    }
    pub fn shaded_strip(
        &mut self,
        a: [[f32; 2]; 2],
        b: [[f32; 2]; 2],
        ca: [Color; 2],
        cb: [Color; 2],
    ) {
        let p = self.vertex(a[0], [-1.; 2], ca[0]);
        let q = self.vertex(a[1], [-1.; 2], ca[1]);
        let r = self.vertex(b[1], [-1.; 2], cb[1]);
        let s = self.vertex(b[0], [-1.; 2], cb[0]);
        self.vertices.extend_from_slice(&[p, q, r, p, r, s]);
    }
    fn quad(&mut self, rect: [f32; 4], uv: [f32; 4], left: Color, right: Color) {
        let [x, y, w, h] = rect;
        let [u, v, a, b] = uv;
        for (i, j) in [(0., 0.), (1., 0.), (1., 1.), (0., 0.), (1., 1.), (0., 1.)] {
            self.vertices.push(self.vertex(
                [x + i * w, y + j * h],
                [u + i * a, v + j * b],
                if i == 0. { left } else { right },
            ));
        }
    }
    pub fn rect(&mut self, r: [f32; 4], c: Color) {
        self.quad(r, [-1.; 4], c, c)
    }
    pub fn gradient(&mut self, r: [f32; 4], l: Color, h: Color) {
        self.quad(r, [-1.; 4], l, h)
    }
    pub fn text(
        &mut self,
        at: [f32; 2],
        size: f32,
        spacing: f32,
        bold: bool,
        c: Color,
        s: &str,
    ) -> f32 {
        let scale = size / 88.;
        let [mut x, y] = at;
        for ch in s.chars() {
            if let Some(g) = self.glyphs.get(&(bold, ch)) {
                let [a, b, w, h] = g.rect;
                let advance = g.advance;
                if w > 0. {
                    self.quad(
                        [x + a * scale, y + b * scale, w * scale, h * scale],
                        g.uv,
                        c,
                        c,
                    );
                }
                x += advance * scale + spacing;
            }
        }
        x
    }
}
