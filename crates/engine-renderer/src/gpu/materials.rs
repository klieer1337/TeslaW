use super::upload;
use crate::pipeline::group;
use image::RgbaImage;
use wgpu::*;

pub(crate) struct Materials {
    pub spruce: TextureView,
    pub empty_cube: TextureView,
    bough: TextureView,
    detail: TextureView,
    repeat: Sampler,
}
impl Materials {
    pub fn new(
        d: &Device,
        q: &Queue,
        trees: RgbaImage,
        branch: RgbaImage,
        maps: Vec<RgbaImage>,
    ) -> Self {
        let tex = d.create_texture(&TextureDescriptor {
            label: Some("Packed slopes, relief and roughness"),
            size: Extent3d {
                width: 512,
                height: 512,
                depth_or_array_layers: maps.len() as u32,
            },
            mip_level_count: 10,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (z, map) in maps.into_iter().enumerate() {
            let mut size = 512;
            let mut level = map.into_raw();
            for mip_level in 0..10 {
                q.write_texture(
                    TexelCopyTextureInfo {
                        mip_level,
                        origin: Origin3d {
                            x: 0,
                            y: 0,
                            z: z as u32,
                        },
                        ..tex.as_image_copy()
                    },
                    &level,
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * size),
                        rows_per_image: None,
                    },
                    Extent3d {
                        width: size,
                        height: size,
                        depth_or_array_layers: 1,
                    },
                );
                if size == 1 {
                    break;
                }
                downsample(&mut level, size as usize);
                size /= 2;
            }
        }
        let repeat = d.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        Self {
            spruce: upload(d, q, trees),
            empty_cube: crate::probe::cube(d, 1).1,
            bough: upload(d, q, branch),
            detail: tex.create_view(&Default::default()),
            repeat,
        }
    }
    pub fn bind(
        &self,
        d: &Device,
        layout: &BindGroupLayout,
        uniform: &Buffer,
        atlas: &TextureView,
        s: &Sampler,
        screens: [&TextureView; 3],
    ) -> BindGroup {
        group(
            d,
            layout,
            &[
                uniform.as_entire_binding(),
                BindingResource::TextureView(atlas),
                BindingResource::Sampler(s),
                BindingResource::TextureView(&self.bough),
                BindingResource::TextureView(&self.detail),
                BindingResource::Sampler(&self.repeat),
                BindingResource::TextureView(screens[0]),
                BindingResource::TextureView(screens[1]),
                BindingResource::TextureView(screens[2]),
            ],
        )
    }
}
// Filter all four data channels independently. The fourth channel is not opacity.
fn downsample(data: &mut Vec<u8>, n: usize) {
    let stride = 4 * n;
    for y in 0..n / 2 {
        for x in 0..n / 2 {
            for c in 0..4 {
                let i = y * 2 * stride + x * 8 + c;
                let sum = data[i] as u32
                    + data[i + 4] as u32
                    + data[i + stride] as u32
                    + data[i + stride + 4] as u32;
                data[y * stride / 2 + x * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    data.truncate(n * n);
}
#[cfg(test)]
mod tests {
    #[test]
    fn slope_and_roughness_are_independent() {
        let mut pixels = [0, 255, 255, 0, 255, 0, 0, 255].repeat(8);
        super::downsample(&mut pixels, 4);
        super::downsample(&mut pixels, 2);
        assert_eq!(pixels, [128, 128, 128, 128]);
    }
}
