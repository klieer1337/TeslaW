//! Local HDR environment for the player's clear coat and exterior glass.
//! Order and screen basis match WebGPU cube map coordinates. Avoid a look-at
//! singularity above and below the car by constructing each basis explicitly.
use super::{DEPTH, Frame, Globals, HDR, Renderer, gpu::*, pipeline::Layouts};
use engine_core::Weather;
use glam::{Mat4, Vec3, Vec4};
use wgpu::*;

const EDGE: u32 = 224;
const ALL: u8 = 0x3f;
const AXES: [(Vec3, Vec3, Vec3); 6] = [
    (Vec3::NEG_Z, Vec3::Y, Vec3::X),
    (Vec3::Z, Vec3::Y, Vec3::NEG_X),
    (Vec3::X, Vec3::NEG_Z, Vec3::Y),
    (Vec3::X, Vec3::Z, Vec3::NEG_Y),
    (Vec3::X, Vec3::Y, Vec3::Z),
    (Vec3::NEG_X, Vec3::Y, Vec3::NEG_Z),
];

fn matrices(face: usize) -> (Mat4, Mat4) {
    let (right, up, forward) = AXES[face];
    let basis = |f: Vec3| Mat4::from_cols(right.extend(0.), up.extend(0.), f.extend(0.), Vec4::W);
    let proj = Mat4::perspective_rh(std::f32::consts::FRAC_PI_2, 1., 260., 0.075);
    (proj * basis(-forward).transpose(), basis(forward))
}

pub(super) fn cube(d: &Device, edge: u32) -> (Texture, TextureView) {
    let tex = d.create_texture(&TextureDescriptor {
        label: Some("Paint reflection cube"),
        size: Extent3d {
            width: edge,
            height: edge,
            depth_or_array_layers: 6,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: HDR,
        usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = tex.create_view(&TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..Default::default()
    });
    (tex, view)
}

#[derive(Clone, Copy)]
struct Sample {
    pos: Vec3,
    time: f32,
    weather: Weather,
    lights: bool,
    traffic: bool,
}

#[derive(Default)]
struct Schedule {
    previous: Option<Sample>,
    synced: bool,
    next: usize,
}
impl Schedule {
    fn refresh(&mut self, now: Sample, fast: bool, capture: bool) -> u8 {
        let last = self.previous.replace(now);
        let reset = last.is_none_or(|old| {
            old.pos.distance_squared(now.pos) > 36.
                || old.lights != now.lights
                || old.traffic != now.traffic
                || (old.weather.hour - now.weather.hour).abs() > 0.05
                || (old.weather.clouds - now.weather.clouds).abs() > 0.08
                || (old.weather.cover - now.weather.cover).abs() > 0.04
                || (old.weather.fog - now.weather.fog).abs() > 0.002
        });
        let stopped = last.is_some_and(|s| s.time == now.time && s.pos == now.pos);
        if reset || capture || (stopped && !self.synced) {
            self.synced = true;
            self.next = 0;
            return ALL;
        }
        // A paused photo session can orbit the car without moving the probe.
        if stopped {
            return 0;
        }
        self.synced = false;
        // Alternate the two roadsides with the view ahead, behind and above.
        const CYCLE: [usize; 6] = [0, 1, 5, 4, 2, 3];
        let mut mask = 0;
        for _ in 0..if fast { 2 } else { 1 } {
            mask |= 1 << CYCLE[self.next];
            self.next = (self.next + 1) % CYCLE.len();
        }
        mask
    }
}

struct Face {
    color: TextureView,
    scene: BindGroup,
    uniform: Buffer,
}

pub(super) struct Probe {
    pub color: TextureView,
    depth: TextureView,
    faces: [Face; 6],
    schedule: Schedule,
    origins: [Vec3; 6],
}
impl Probe {
    pub fn new(d: &Device, l: &Layouts, m: &Materials, s: &Sampler, display: &TextureView) -> Self {
        let (texture, color) = cube(d, EDGE);
        let depth = view(d, EDGE, EDGE, DEPTH);
        let faces = std::array::from_fn(|i| {
            let uniform = buffer(d, size_of::<Globals>() as u64, BufferUsages::UNIFORM);
            let scene = m.bind(
                d,
                &l.scene,
                &uniform,
                &m.spruce,
                s,
                [display, &m.spruce, &m.empty_cube],
            );
            let color = texture.create_view(&TextureViewDescriptor {
                base_array_layer: i as u32,
                array_layer_count: Some(1),
                dimension: Some(TextureViewDimension::D2),
                ..Default::default()
            });
            Face {
                color,
                scene,
                uniform,
            }
        });
        Self {
            color,
            depth,
            faces,
            schedule: Schedule::default(),
            origins: [Vec3::ZERO; 6],
        }
    }

    pub fn prepare(&mut self, f: &Frame, globals: &mut Globals, capture: bool) -> u8 {
        if !f.reflections || super::display::in_cabin(f) {
            self.schedule.previous = None;
            return 0;
        }
        let pos = f.car.pos + Vec3::Y * 1.16;
        let sample = Sample {
            pos,
            weather: f.weather,
            time: f.time,
            lights: f.lights,
            traffic: !f.drivers.is_empty(),
        };
        let mask = self
            .schedule
            .refresh(sample, f.car.speed().abs() > 32., capture);
        for (i, p) in self.origins.iter_mut().enumerate() {
            if mask & (1 << i) != 0 {
                *p = pos;
            }
            globals.probe_origins[i] = (*p - f.car.pos).extend(1.).into();
        }
        mask
    }

    pub fn render(
        &self,
        r: &Renderer,
        encoder: &mut CommandEncoder,
        f: &Frame,
        main: &Globals,
        mask: u8,
    ) {
        for (index, face) in self.faces.iter().enumerate() {
            if mask & (1 << index) == 0 {
                continue;
            }
            let origin = self.origins[index];
            let (projection, sky) = matrices(index);
            let globals = main.reflected(projection, sky, origin, f.car.pos);
            r.q.write_buffer(&face.uniform, 0, bytemuck::bytes_of(&globals));
            let mut pass = r.begin_part(
                encoder,
                &RenderPassDescriptor {
                    label: Some("Exterior reflection"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &face.color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::BLACK),
                            store: StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                        view: &self.depth,
                        depth_ops: Some(Operations {
                            load: LoadOp::Clear(0.),
                            store: StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                },
                2,
                index == mask.trailing_zeros() as usize,
                false,
            );
            let dir = AXES[index].2;
            let nearby = r.tiles.values().filter(|t| {
                let z = -t.center - origin.z;
                match index {
                    2 | 3 => z.abs() < 55.,
                    4 | 5 => (-26.0..161.).contains(&(dir.z * z)),
                    _ => z.abs() < 118.,
                }
            });
            let p = &r.pipes;
            pass.set_bind_group(0, &face.scene, &[]);
            pass.set_bind_group(1, &r.shadows.binding, &[]);
            pass.set_pipeline(&p.solid);
            pass.set_vertex_buffer(1, r.ids.slice(..));
            for t in nearby.clone() {
                t.land.draw(&mut pass, 0..1);
            }
            if index != 2 {
                for (i, c) in f.drivers.iter().enumerate() {
                    let delta = c.pos() - origin;
                    if delta.length_squared() < 72. * 72.
                        && delta.dot(dir) + 3. > 0.56 * delta.length()
                    {
                        pass.set_vertex_buffer(1, r.ids.slice(4 * (i as u64 + 1)..));
                        r.far.draw(&mut pass, 0..1);
                    }
                }
            }
            if index != 3 {
                pass.set_pipeline(&p.tree);
                for t in nearby {
                    t.draw_trees(&mut pass);
                }
                if index != 2 {
                    pass.set_pipeline(&p.summit);
                    pass.set_vertex_buffer(1, r.ids.slice(..));
                    r.mountains.draw_range(&mut pass, dir, 1., 90.);
                }
                pass.set_pipeline(&p.sky);
                pass.draw(0..3, 0..1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn faces_match_cube_sampling_and_share_every_edge() {
        for (i, (_, _, axis)) in AXES.iter().enumerate() {
            let (vp, sky) = matrices(i);
            assert!(sky.transform_vector3(Vec3::Z).abs_diff_eq(*axis, 0.00001));
            for corner in [
                Vec3::new(1., 1., 1.),
                Vec3::new(-1., 1., 1.),
                Vec3::new(1., -1., 1.),
                Vec3::new(-1., -1., 1.),
            ] {
                let ray = sky.transform_vector3(corner);
                let pixel = vp.project_point3(ray * 30.);
                assert!(pixel.truncate().abs_diff_eq(corner.truncate(), 0.00001));
                assert!(pixel.z > 0. && pixel.z < 1.);
                let neighbours = (0..6)
                    .filter(|&j| {
                        let b = matrices(j).1.transpose().transform_vector3(ray);
                        b.z > 0. && b.x.abs() == 1. && b.y.abs() == 1.
                    })
                    .count();
                assert_eq!(neighbours, 3);
            }
        }
    }

    #[test]
    fn updates_cover_every_face_and_reset_on_photo_and_lighting_changes() {
        let mut s = Schedule::default();
        let mut sample = Sample {
            pos: Vec3::ZERO,
            time: 0.,
            weather: Weather::new(2, 15., 1.),
            lights: true,
            traffic: true,
        };
        assert_eq!(s.refresh(sample, false, false), ALL);
        assert_eq!(s.refresh(sample, false, false), 0);
        for fast in [false, true] {
            let mut updated = 0;
            for _ in 0..if fast { 3 } else { 6 } {
                sample.time += 1. / 60.;
                let mask = s.refresh(sample, fast, false);
                assert_eq!(updated & mask, 0);
                updated |= mask;
            }
            assert_eq!(updated, ALL);
        }
        assert_eq!(s.refresh(sample, false, false), ALL);
        assert_eq!(s.refresh(sample, false, false), 0);
        sample.weather.hour += 0.25;
        assert_eq!(s.refresh(sample, false, false), ALL);
        sample.pos.z += 140.;
        assert_eq!(s.refresh(sample, false, false), ALL);
        assert_eq!(s.refresh(sample, true, true), ALL);
    }
}
