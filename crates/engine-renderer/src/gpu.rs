mod foliage;
mod materials;
mod visibility;
use super::pipeline::group;
use engine_scene::{Chunk, Mesh, SIZE};
use glam::{Mat4, Vec3, Vec4};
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
    pub(super) fn draw_miniatures(&self, pass: &mut RenderPass<'_>, count: u32) {
        pass.set_index_buffer(self.i.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(0, self.v.slice(..));
        pass.draw_indexed(0..self.count, 0, 0..count);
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
/// The same car-relative clip matrix as the vertex shader. Four side
/// planes reject objects behind the eye as well. Leave depth to the GPU.
pub(super) struct Frustum {
    planes: [Vec4; 4],
    origin: Vec3,
}
impl Frustum {
    pub fn new(vp: &[f32; 16], origin: Vec3) -> Self {
        let m = Mat4::from_cols_array(vp);
        let (x, y, w) = (m.row(0), m.row(1), m.row(3));
        Self {
            planes: [w + x, w - x, w + y, w - y],
            origin,
        }
    }
    fn intersects(&self, center: Vec3, extent: Vec3) -> bool {
        let local = (center - self.origin).extend(1.);
        self.planes
            .iter()
            .all(|p| p.dot(local) + p.truncate().abs().dot(extent) >= 0.)
    }
    pub fn car(&self, pos: Vec3) -> bool {
        // Enclose a fully rotated body, the mirrors and suspension travel.
        self.intersects(pos + Vec3::Y * 0.75, Vec3::new(2.95, 1.65, 2.95))
    }
}
#[derive(Clone, Copy)]
struct TileBounds {
    center: Vec3,
    extent: Vec3,
}
impl TileBounds {
    fn new(chunk: &Chunk) -> Self {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for v in &chunk.land.vertices {
            lo = lo.min(v.p.into());
            hi = hi.max(v.p.into());
        }
        for t in &chunk.trees {
            let root = Vec3::from(t.pos);
            let crown = Vec3::new(0.55, 1.3, 0.55) * t.height;
            lo = lo.min(root - crown * Vec3::new(1., 0.05, 1.));
            hi = hi.max(root + crown);
        }
        // Wind, snow and subpixel movement at tile seams.
        Self {
            center: (lo + hi) * 0.5,
            extent: (hi - lo) * 0.5 + Vec3::splat(1.0),
        }
    }
}

pub struct Tile {
    bounds: TileBounds,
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
    pub fn visible(&self, view: &Frustum) -> bool {
        // Moving gondolas can travel well outside their unloaded positions.
        self.wide || view.intersects(self.bounds.center, self.bounds.extent)
    }
    fn upload(d: &Device, q: &Queue, id: i32, chunk: Chunk, slot: Option<Self>) -> Self {
        let center = (id as f32 + 0.5) * SIZE as f32;
        let bounds = TileBounds::new(&chunk);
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
            slot.bounds = bounds;
            slot.chimneys = chunk.chimneys;
            slot.wide = chunk.has_lift;
            slot.near = near;
            slot.count = count;
            slot.land.count = chunk.land.indices.len() as u32;
            return slot;
        }
        Self {
            bounds,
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
    warm: BTreeMap<i32, Tile>,
    spare: Vec<Tile>,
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
            warm: BTreeMap::new(),
            spare: Vec::with_capacity(2),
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
            // At most one extra upload per steady frame. Never draw the warm
            // ring. In steady motion its buffers rotate through the active ring.
            if let Ok((i, chunk)) = self.ready.try_recv()
                && (i - id).abs() == 6
                && !self.warm.contains_key(&i)
            {
                self.warm
                    .insert(i, Tile::upload(d, q, i, chunk, self.spare.pop()));
            }
            return;
        }
        self.current = Some(id);
        // Keep the just-departed tile warm for reversing over a seam.
        self.warm.append(&mut self.loaded);
        while let Some(&j) = self.warm.keys().find(|&&j| (j - id).abs() > 6) {
            self.spare.push(self.warm.remove(&j).unwrap());
        }
        for j in id - 5..=id + 5 {
            // A teleport or a slow worker must never leave a gap.
            let tile = self
                .warm
                .remove(&j)
                .unwrap_or_else(|| Tile::upload(d, q, j, Chunk::generate(j), self.spare.pop()));
            self.loaded.insert(j, tile);
        }
        self.spare.truncate(2);
        for j in [id - 6, id + 6] {
            if !self.warm.contains_key(&j) {
                let _ = self.request.try_send(j);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lens_keeps_crossing_traffic_and_rejects_cars_outside_the_view() {
        for origin in [Vec3::ZERO, Vec3::new(12., -3., -36000.)] {
            for dir in [Vec3::Z, Vec3::NEG_Z, Vec3::X] {
                let view = crate::View {
                    eye: Vec3::Y,
                    aim: Vec3::Y + dir,
                    fov: 90.,
                };
                let lens = Frustum::new(&view.matrix(1.).to_cols_array(), origin);
                let right = dir.cross(Vec3::Y);
                let front = origin + dir * 30.;
                assert!(lens.car(front));
                assert!(lens.car(front + right * 31.));
                assert!(!lens.car(front + right * 38.));
                assert!(!lens.car(origin - dir * 20.));
                assert!(lens.car(origin));
            }
        }
    }
    #[test]
    fn tile_bounds_contain_road_and_treetops() {
        for id in [-12, 0, 3, 10, 639] {
            let c = Chunk::generate(id);
            let b = TileBounds::new(&c);
            let inside = |p: Vec3| (p - b.center).abs().cmple(b.extent).all();
            assert!(
                c.land
                    .vertices
                    .iter()
                    .all(|v| inside(Vec3::from(v.p) + Vec3::Y * 0.44))
            );
            assert!(
                c.trees
                    .iter()
                    .all(|t| inside(Vec3::from(t.pos) + Vec3::Y * t.height))
            );
        }
    }
}
