mod foliage;
mod materials;
mod visibility;
use super::pipeline::group;
use engine_scene::{Chunk, Mesh, SIZE};
use glam::Vec3;
pub(crate) use materials::Materials;
use std::collections::BTreeMap;
pub(crate) use visibility::Spruces;
use wgpu::{util::DeviceExt, *};

pub fn texture(
    d: &Device,
    w: u32,
    h: u32,
    format: TextureFormat,
    usage: TextureUsages,
    mips: u32,
) -> Texture {
    d.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}
pub fn view(d: &Device, w: u32, h: u32, f: TextureFormat) -> TextureView {
    texture(
        d,
        w,
        h,
        f,
        TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
        1,
    )
    .create_view(&Default::default())
}
pub fn upload(d: &Device, q: &Queue, mut image: image::RgbaImage) -> TextureView {
    let t = texture(
        d,
        image.width(),
        image.height(),
        TextureFormat::Rgba8UnormSrgb,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        8,
    );
    let filter = foliage::Filter::new();
    for mip_level in 0..8 {
        q.write_texture(
            TexelCopyTextureInfo {
                mip_level,
                ..t.as_image_copy()
            },
            &image,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * image.width()),
                rows_per_image: None,
            },
            Extent3d {
                width: image.width(),
                height: image.height(),
                depth_or_array_layers: 1,
            },
        );
        if mip_level < 7 {
            image = filter.downsample(&image);
        }
    }
    t.create_view(&Default::default())
}
pub fn buffer(d: &Device, n: u64, usage: BufferUsages) -> Buffer {
    d.create_buffer(&BufferDescriptor {
        label: None,
        size: n,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
pub struct Geometry {
    v: Buffer,
    i: Buffer,
    count: u32,
}
impl Geometry {
    pub fn new(d: &Device, m: &Mesh) -> Self {
        let init = |contents, usage| {
            d.create_buffer_init(&util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        Self {
            v: init(
                bytemuck::cast_slice(&m.vertices),
                BufferUsages::VERTEX | BufferUsages::COPY_DST,
            ),
            i: init(
                bytemuck::cast_slice(&m.indices),
                BufferUsages::INDEX | BufferUsages::COPY_DST,
            ),
            count: m.indices.len() as u32,
        }
    }
    pub fn draw(&self, pass: &mut super::DrawPass, instances: std::ops::Range<u32>) {
        pass.set_index_buffer(self.i.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(0, self.v.slice(..));
        pass.draw_indexed(0..self.count, 0, instances);
    }
    pub fn draw_range(&self, pass: &mut super::DrawPass, axis: Vec3, aspect: f32, fov: f32) {
        pass.set_index_buffer(self.i.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(0, self.v.slice(..));
        for range in engine_scene::massif_ranges(axis, aspect, fov) {
            if !range.is_empty() {
                pass.draw_indexed(range, 0, 0..1);
            }
        }
    }
}
pub struct Shadows {
    pub views: [TextureView; 2],
    pub lamps: TextureView,
    pub lamp_size: (u32, u32),
    pub binding: BindGroup,
    pub quality: u8,
}
impl Shadows {
    pub(super) fn resolution(quality: u8) -> u32 {
        match quality {
            0 => 1,
            1 => 1024,
            _ => 2048,
        }
    }
    pub fn new(d: &Device, l: &BindGroupLayout, quality: u8) -> Self {
        let size = Self::resolution(quality);
        let views = std::array::from_fn(|_| view(d, size, size, super::DEPTH));
        let lamp_size = match quality {
            0 => (1, 1),
            1 => (512, 192),
            _ => (1024, 384),
        };
        let lamps = view(d, lamp_size.0 * 2, lamp_size.1, super::DEPTH);
        let sampler = d.create_sampler(&SamplerDescriptor {
            compare: Some(CompareFunction::LessEqual),
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            ..Default::default()
        });
        let binding = group(
            d,
            l,
            &[
                BindingResource::TextureView(&views[0]),
                BindingResource::TextureView(&views[1]),
                BindingResource::Sampler(&sampler),
                BindingResource::TextureView(&lamps),
            ],
        );
        Self {
            views,
            lamps,
            lamp_size,
            binding,
            quality,
        }
    }
}
pub struct Tile {
    pub land: Geometry,
    trees: Buffer,
    near: [engine_scene::Tree; visibility::PER_TILE],
    count: u32,
    pub center: f32,
    pub chimneys: [Option<Vec3>; 2],
    wide: bool,
}
impl Tile {
    pub fn draw_trees(&self, r: &mut super::DrawPass) {
        r.set_vertex_buffer(0, self.trees.slice(..));
        r.draw(0..12, 0..self.count);
    }
    pub fn visible(&self, eye: Vec3, dir: Vec3, aspect: f32, fov: f32) -> bool {
        // The cable spans 456 m. Its far half can enter a side view long
        // before the road centre is visible. At most one such tile is resident.
        if self.wide {
            return true;
        }
        let offset = Vec3::new(engine_core::road::center(self.center), 7., -self.center) - eye;
        let forward = offset.dot(dir);
        let half = (fov.to_radians() * 0.5).tan();
        let right = dir.cross(Vec3::Y).normalize();
        forward > -104.
            && offset.dot(right).abs() < forward.max(0.) * half * aspect + 125.
            && offset.dot(right.cross(dir)).abs() < forward.max(0.) * half + 103.
    }
}
impl Tile {
    fn upload(d: &Device, q: &Queue, id: i32, chunk: Chunk, slot: Option<Self>) -> Self {
        let center = (id as f32 + 0.5) * SIZE as f32;
        let vertices = bytemuck::cast_slice(&chunk.land.vertices);
        let indices = bytemuck::cast_slice(&chunk.land.indices);
        let trees = bytemuck::cast_slice(&chunk.trees);
        let near = std::array::from_fn(|i| chunk.trees[i]);
        let count = chunk.trees.len() as u32;
        if let Some(mut slot) = slot
            && slot.land.v.size() >= vertices.len() as u64
            && slot.land.i.size() >= indices.len() as u64
            && slot.trees.size() >= trees.len() as u64
        {
            q.write_buffer(&slot.land.v, 0, vertices);
            q.write_buffer(&slot.land.i, 0, indices);
            q.write_buffer(&slot.trees, 0, trees);
            slot.center = center;
            slot.chimneys = chunk.chimneys;
            slot.wide = chunk.has_lift;
            slot.near = near;
            slot.count = count;
            slot.land.count = chunk.land.indices.len() as u32;
            return slot;
        }
        Self {
            land: Geometry::new(d, &chunk.land),
            chimneys: chunk.chimneys,
            wide: chunk.has_lift,
            near,
            trees: d.create_buffer_init(&util::BufferInitDescriptor {
                label: Some("Spruce instances"),
                contents: trees,
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            }),
            count,
            center,
        }
    }
}

use std::sync::mpsc::{self, Receiver, SyncSender};
pub struct Scenery {
    loaded: BTreeMap<i32, Tile>,
    cached: BTreeMap<i32, Chunk>,
    request: SyncSender<i32>,
    ready: Receiver<(i32, Chunk)>,
    current: Option<i32>,
}
impl Scenery {
    pub fn new() -> std::io::Result<Self> {
        let (request, rx) = mpsc::sync_channel(4);
        let (tx, ready) = mpsc::sync_channel(4);
        std::thread::Builder::new()
            .name("road-prefetch".into())
            .spawn(move || {
                for id in rx {
                    if tx.send((id, Chunk::generate(id))).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            loaded: BTreeMap::new(),
            cached: BTreeMap::new(),
            request,
            ready,
            current: None,
        })
    }
    pub fn values(&self) -> impl Iterator<Item = &Tile> + Clone {
        self.loaded.values()
    }
    pub fn update(&mut self, d: &Device, q: &Queue, s: f32) {
        let id = (s / SIZE as f32).floor() as i32;
        if self.current == Some(id) {
            return;
        }
        self.current = Some(id);
        for (i, c) in self.ready.try_iter() {
            self.cached.insert(i, c);
        }
        self.cached.retain(|&i, _| (i - id).abs() <= 6);
        let mut recycle = Vec::new();
        while let Some(&j) = self.loaded.keys().find(|&&j| (j - id).abs() > 5) {
            recycle.push(self.loaded.remove(&j).unwrap());
        }
        for j in id - 5..=id + 5 {
            if self.loaded.contains_key(&j) {
                continue;
            }
            // Seeking to another station may skip all prefetched chunks.
            let chunk = self.cached.remove(&j).unwrap_or_else(|| Chunk::generate(j));
            self.loaded
                .insert(j, Tile::upload(d, q, j, chunk, recycle.pop()));
        }
        for j in [id - 6, id + 6] {
            if !self.cached.contains_key(&j) {
                let _ = self.request.try_send(j);
            }
        }
    }
}
