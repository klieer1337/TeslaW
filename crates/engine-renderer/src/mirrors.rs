//! One HDR rear camera for all three mirrors, projected into the original GLB surfaces.
use super::{DEPTH, Frame, Globals, HDR, Renderer, View, gpu::*, pipeline::Layouts};
use engine_scene::{Mesh, Vertex};
use glam::Vec3;
use wgpu::*;

const W: u32 = 768;
const H: u32 = 288;
const ASPECT: f32 = W as f32 / H as f32;

fn pane(v: &Vertex) -> usize {
    if v.p[0] < -0.45 {
        0
    } else if v.p[0] > 0.45 {
        2
    } else {
        1
    }
}

// Store UVs on the original glass inserts. They share the opaque car draw,
// so the mirror can't compete with an identical surface in the depth buffer.
fn project(body: &mut Mesh) -> bool {
    let mut lo = [Vec3::splat(f32::INFINITY); 3];
    let mut hi = [Vec3::splat(f32::NEG_INFINITY); 3];
    for v in body.vertices.iter().filter(|v| v.props[2] == 6.) {
        let i = pane(v);
        lo[i] = lo[i].min(v.p.into());
        hi[i] = hi[i].max(v.p.into());
    }
    for v in body.vertices.iter_mut().filter(|v| v.props[2] == 6.) {
        let i = pane(v);
        let xy = (Vec3::from(v.p) - lo[i]) / (hi[i] - lo[i]).max(Vec3::splat(1e-5));
        // An x-inversion makes objects on the driver's left stay on their left.
        let (left, width, top, height) = match i {
            0 => (0.055, 0.475, 0.135, 0.78),
            2 => (0.470, 0.475, 0.135, 0.78),
            _ => (0.215, 0.57, 0.194, 0.45),
        };
        v.uv = [1. - left - width * xy.x, top + height * (1. - xy.y)];
    }
    lo.iter().any(|v| v.is_finite())
}

pub(super) struct Mirrors {
    pub(super) color: TextureView,
    depth: TextureView,
    uniform: Buffer,
    scene: BindGroup,
}
impl Mirrors {
    pub fn new(
        d: &Device,
        layouts: &Layouts,
        materials: &Materials,
        sampler: &Sampler,
        body: &mut Mesh,
        display: &TextureView,
    ) -> Option<Self> {
        if !project(body) {
            return None;
        }
        let color = view(d, W, H, HDR);
        let depth = view(d, W, H, DEPTH);
        let uniform = buffer(d, size_of::<Globals>() as u64, BufferUsages::UNIFORM);
        // Never bind the rear pass's own target as a sampled texture.
        let scene = materials.bind(
            d,
            &layouts.scene,
            &uniform,
            &materials.spruce,
            sampler,
            [display, &materials.spruce, &materials.empty_cube],
        );
        Some(Self {
            color,
            depth,
            uniform,
            scene,
        })
    }
    pub fn active(&self, frame: &Frame) -> bool {
        super::display::in_cabin(frame)
    }
    pub fn render(&self, r: &Renderer, encoder: &mut CommandEncoder, frame: &Frame) {
        let car = frame.car;
        let eye = car.pos + car.body() * Vec3::new(0., 1.24, 1.96);
        let dir = car.body() * Vec3::new(0., -0.077, 1.).normalize();
        let rear = Frame {
            camera: View {
                eye,
                aim: eye + dir,
                fov: 41.,
            },
            textures: false,
            ..*frame
        };
        r.q.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&rear.globals(ASPECT, r.imperial)),
        );
        let mut pass = r.begin(
            encoder,
            &RenderPassDescriptor {
                label: Some("Cockpit rear view"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &self.color,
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
            4,
        );
        let tiles = r.tiles.values().filter(|t| {
            let z = t.center + eye.z;
            z.abs() < 165. && z * dir.z < 38. && t.visible(eye, dir, ASPECT, rear.camera.fov)
        });
        let cars = |pass: &mut super::DrawPass, glass: bool| {
            for (i, d) in frame.drivers.iter().enumerate() {
                let delta = d.pos() - eye;
                if delta.dot(dir) > -2. && delta.length_squared() < 125. * 125. {
                    pass.set_vertex_buffer(1, r.ids.slice(4 * (i as u64 + 1)..));
                    let geo = if glass {
                        &r.glass
                    } else if delta.length_squared() < 18. * 18. {
                        &r.body
                    } else {
                        &r.far
                    };
                    geo.draw(pass, 0..1);
                }
            }
        };
        let p = &r.pipes;
        pass.set_bind_group(0, &self.scene, &[]);
        pass.set_bind_group(1, &r.shadows.binding, &[]);
        pass.set_pipeline(&p.solid);
        pass.set_vertex_buffer(1, r.ids.slice(..));
        for t in tiles.clone() {
            t.land.draw(&mut pass, 0..1);
        }
        cars(&mut pass, false);
        pass.set_pipeline(&p.tree);
        for t in tiles {
            t.draw_trees(&mut pass);
        }
        pass.set_pipeline(&p.summit);
        pass.set_vertex_buffer(1, r.ids.slice(..));
        r.mountains
            .draw_range(&mut pass, dir, ASPECT, rear.camera.fov);
        pass.set_pipeline(&p.sky);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&p.trail);
        r.trails.draw(&mut pass);
        pass.set_pipeline(&p.glass);
        cars(&mut pass, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_glb_mirror_projection() {
        let root = std::path::Path::new("../../assets");
        let def = engine_core::Definition::read(&root.join("vehicles/model3.json")).unwrap();
        let (mut mesh, _) = engine_scene::load_car(&root.join(&def.file), &def).unwrap();
        let indices = mesh.indices.clone();
        assert!(project(&mut mesh));
        assert_eq!(mesh.indices, indices);
        for i in 0..3 {
            let group: Vec<_> = mesh
                .vertices
                .iter()
                .filter(|v| v.props[2] == 6. && pane(v) == i)
                .collect();
            assert!(group.len() > 3);
            assert!(
                group
                    .iter()
                    .all(|v| v.uv.iter().all(|x| (0.0..=1.0).contains(x)))
            );
            for axis in 0..2 {
                let min = group.iter().map(|v| v.uv[axis]).fold(1., f32::min);
                let max = group.iter().map(|v| v.uv[axis]).fold(0., f32::max);
                assert!(max - min > 0.4);
            }
        }
    }
}
