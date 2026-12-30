use image::{Rgba, RgbaImage};

/// Area filter for a 2:1 mip step, including odd widths like 627 -> 313.
/// A destination cell covers at most three source samples along each axis.
fn weights(dst: u32, src: u32) -> Vec<(u32, [f32; 3])> {
    (0..dst)
        .map(|i| {
            let first = i * src / dst;
            let w = std::array::from_fn(|j| {
                let left = (first + j as u32) * dst;
                let overlap = ((i + 1) * src)
                    .min(left + dst)
                    .saturating_sub((i * src).max(left));
                overlap as f32 / src as f32
            });
            (first, w)
        })
        .collect()
}

pub(super) struct Filter {
    linear: [f32; 256],
    srgb: [u8; 4096],
}

impl Filter {
    pub fn new() -> Self {
        Self {
            linear: std::array::from_fn(|i| {
                let x = i as f32 / 255.;
                if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            }),
            srgb: std::array::from_fn(|i| {
                let x = i as f32 / 4095.;
                let y = if x <= 0.0031308 {
                    12.92 * x
                } else {
                    1.055 * x.powf(1. / 2.4) - 0.055
                };
                (y * 255.).round() as u8
            }),
        }
    }

    pub fn downsample(&self, image: &RgbaImage) -> RgbaImage {
        let w = (image.width() / 2).max(1);
        let h = (image.height() / 2).max(1);
        let xs = weights(w, image.width());
        let ys = weights(h, image.height());
        RgbaImage::from_fn(w, h, |x, y| {
            let (left, wx) = xs[x as usize];
            let (top, wy) = ys[y as usize];
            let mut rgb = glam::Vec3::ZERO;
            let mut alpha = 0.;
            for (j, dy) in wy.into_iter().enumerate() {
                if dy == 0. {
                    continue;
                }
                for (i, dx) in wx.into_iter().enumerate() {
                    if dx == 0. {
                        continue;
                    }
                    let [r, g, b, a] = image.get_pixel(left + i as u32, top + j as u32).0;
                    let weight = dx * dy * f32::from(a);
                    // Premultiply only while filtering. Spruce is sampled as straight sRGB.
                    alpha += weight;
                    rgb += glam::Vec3::from([r, g, b].map(|c| self.linear[c as usize])) * weight;
                }
            }
            if alpha < 0.5 {
                return Rgba([0; 4]);
            }
            let [r, g, b] = (rgb / alpha)
                .to_array()
                .map(|x| self.srgb[(x.clamp(0., 1.) * 4095.).round() as usize]);
            Rgba([r, g, b, alpha.round() as u8])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_pixels_do_not_tint_needles() {
        let src = RgbaImage::from_fn(2, 2, |x, _| {
            if x == 0 {
                Rgba([255, 0, 0, 0])
            } else {
                Rgba([0, 128, 64, 255])
            }
        });
        assert_eq!(
            Filter::new().downsample(&src).get_pixel(0, 0).0,
            [0, 128, 64, 128]
        );
    }

    #[test]
    fn odd_dimensions_keep_last_row_and_average_in_linear_space() {
        let src = RgbaImage::from_fn(5, 3, |_, y| {
            let value = if y == 2 { 255 } else { 0 };
            Rgba([value, value, value, 255])
        });
        let result = Filter::new().downsample(&src);
        assert_eq!(result.dimensions(), (2, 1));
        assert!(result.pixels().all(|p| p.0 == [156, 156, 156, 255]));
    }

    #[test]
    fn tapered_tree_covers_both_atlas_silhouettes() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/textures/spruce.png");
        let mut image = image::open(path).unwrap().into_rgba8();
        let filter = Filter::new();
        for level in 0..8 {
            let (w, h) = image.dimensions();
            for (x, y, p) in image.enumerate_pixels() {
                if p[3] < 108 {
                    continue;
                }
                let u = (2. * (x as f32 + 0.5) / w as f32).fract();
                let v = (y as f32 + 0.5) / h as f32;
                assert!(
                    (u - 0.5).abs() <= 0.1 + 0.8 * v,
                    "clipped at mip {level}: {u}, {v}"
                );
            }
            if level < 7 {
                image = filter.downsample(&image);
            }
        }
    }
}
