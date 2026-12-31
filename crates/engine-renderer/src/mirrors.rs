//! Three independent HDR views share one render pass and a depth atlas.
use super::{DEPTH, Frame, Globals, HDR, Renderer, View, gpu::*, pipeline::Layouts};
use engine_scene::{Mesh, Vertex};
use glam::Vec3;
use wgpu::*;

const W: u32 = 768;
const H: u32 = 288;
const SIDE: u32 = 320;
const WIDTH: u32 = W + 2 * SIDE;
// Centre is also the calibrated reversing camera. Wing mirrors sit just
// behind the housings, with a sliver of bodywork on the inboard edge.
fn lens(frame: &Frame, index: usize) -> (View, [u32; 3]) {
    let side = index as f32 - 1.;
    let (offset, dir, fov, rect) = if index == 1 {
        (
            Vec3::new(0., 1.24, 1.96),
            Vec3::new(0., -0.077, 1.),
            41.,
            [0, W, H],
        )
    } else {
        (
            Vec3::new(side * 1.065, 1.04, -0.39),
            Vec3::new(side * 0.326, -0.105, 1.),
            37.,
            [if index == 0 { W } else { W + SIDE }, SIDE, 208],
        )
    };
    let eye = frame.car.pos + frame.car.body() * offset;
    (
        View {
            eye,
            aim: eye + frame.car.body() * dir.normalize(),
            fov,
        },
        rect,
    )
}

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
fn project(body: &mut Mesh) -> Option<[[Vec3; 2]; 3]> {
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
        v.uv = [1. - xy.x, 1. - xy.y];
    }
    lo.iter()
        .all(|v| v.is_finite())
        .then(|| std::array::from_fn(|i| [lo[i], hi[i]]))
}

pub(super) struct Mirrors {
    pub(super) color: TextureView,
    depth: TextureView,
    bounds: [[Vec3; 2]; 3],
    uniform: [Buffer; 3],
    scene: [BindGroup; 3],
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
        let bounds = project(body)?;
        let color = view(d, WIDTH, H, HDR);
        let depth = view(d, WIDTH, H, DEPTH);
        let uniform =
            std::array::from_fn(|_| buffer(d, size_of::<Globals>() as u64, BufferUsages::UNIFORM));
        // Never bind the rear pass's own target as a sampled texture.
        let scene = uniform.each_ref().map(|camera| {
            materials.bind(
                d,
                &layouts.scene,
                camera,
                &materials.spruce,
                sampler,
                [display, &materials.spruce, &materials.empty_cube],
            )
        });
        Some(Self {
            color,
            bounds,
            depth,
            uniform,
            scene,
        })
    }
    pub fn active(&self, frame: &Frame) -> bool {
        super::display::in_cabin(frame)
    }
    pub fn render(
        &self,
        r: &Renderer,
        encoder: &mut CommandEncoder,
        frame: &Frame,
        globals: &Globals,
    ) {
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
        for index in 0..3 {
            let reverse = index == 1 && globals.instruments[3] > 1.5;
            if !reverse && frame.car.damage <= 0. && !globals.visible_glass(self.bounds[index]) {
                continue;
            }
            let (camera, [x, w, h]) = lens(frame, index);
            let aspect = w as f32 / h as f32;
            let eye = camera.eye;
            let dir = (camera.aim - eye).normalize();
            let data = globals.mirror(camera, aspect, frame.car.pos);
            r.q.write_buffer(&self.uniform[index], 0, bytemuck::bytes_of(&data));
            pass.set_viewport(x as f32, 0., w as f32, h as f32, 0., 1.);
            pass.set_scissor_rect(x, 0, w, h);
            let lens = Frustum::new(&data.relative_vp, frame.car.pos);
            let tiles = r.tiles.values().filter(|t| {
                let z = t.center + eye.z;
                z.abs() < 165. && t.visible(&lens)
            });
            let cars = |pass: &mut super::DrawPass, glass: bool| {
                for (i, d) in frame.drivers.iter().enumerate() {
                    let delta = d.pos() - eye;
                    if delta.length_squared() < 125. * 125. && lens.car(d.pos()) {
                        pass.set_vertex_buffer(1, r.ids.slice(4 * (i as u64 + 1)..));
                        let geo = if glass {
                            &r.glass
                        } else if delta.length_squared() < 10. * 10. {
                            &r.body
                        } else {
                            &r.far
                        };
                        geo.draw(pass, 0..1);
                    }
                }
            };
            let p = &r.pipes;
            pass.set_bind_group(0, &self.scene[index], &[]);
            pass.set_bind_group(1, &r.shadows.binding, &[]);
            pass.set_pipeline(&p.solid);
            pass.set_vertex_buffer(1, r.ids.slice(..));
            for t in tiles.clone() {
                t.land.draw(&mut pass, 0..1);
            }
            if index != 1 {
                r.far.draw(&mut pass, 0..1);
            }
            cars(&mut pass, false);
            pass.set_pipeline(&p.tree);
            for t in tiles {
                t.draw_trees(&mut pass);
            }
            pass.set_pipeline(&p.summit);
            pass.set_vertex_buffer(1, r.ids.slice(..));
            r.mountains.draw_range(&mut pass, dir, aspect, camera.fov);
            pass.set_pipeline(&p.sky);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&p.trail);
            r.trails.draw(&mut pass);
            pass.set_pipeline(&p.glass);
            if index != 1 {
                pass.set_vertex_buffer(1, r.ids.slice(..));
                r.glass.draw(&mut pass, 0..1);
            }
            cars(&mut pass, true);
            if frame.effects > 0 && frame.weather.cover > 0.08 && !frame.drivers.is_empty() {
                pass.set_pipeline(&p.spray);
                pass.draw(0..6, 0..9 * 48);
            }
            if frame.weather.precip > 0.01 {
                pass.set_pipeline(&p.snow);
                let density = 1800. + 1650. * frame.effects as f32;
                pass.draw(0..6, 0..(frame.weather.precip * density) as u32);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_views_at_long_range_and_after_a_glance() {
        let def = engine_core::Definition::read(std::path::Path::new(
            "../../assets/vehicles/model3.json",
        ))
        .unwrap();
        let car = engine_core::Car::spawn(8350.);
        let camera = View {
            eye: car.pos + car.body() * Vec3::from(def.eye),
            aim: car.pos + car.body() * Vec3::new(-0.26, 0.64, -9.),
            fov: 75.,
        };
        let mut frame = Frame {
            camera,
            car: &car,
            drivers: &[],
            vehicle: &def,
            time: 0.,
            weather: engine_core::Weather::new(0, 23., 1.),
            color: [0.; 3],
            lights: true,
            shadows: 2,
            reflections: false,
            textures: true,
            aa: 2,
            bloom: true,
            effects: 2,
            wipers: Default::default(),
            customization: Default::default(),
            optics: Default::default(),
        };
        let mut mesh =
            engine_scene::load_car(&std::path::Path::new("../../assets").join(&def.file), &def)
                .unwrap()
                .0;
        let bounds = project(&mut mesh).unwrap();
        let forward = frame.globals(16. / 9., false);
        assert!(forward.visible_glass(bounds[0]) && forward.visible_glass(bounds[1]));
        let mut previous = -1.;
        for (index, [lo, hi]) in bounds.into_iter().enumerate() {
            frame.camera.aim = car.pos + car.body() * ((lo + hi) * 0.5);
            // With 17 degrees both centre and passenger glass can
            // intersect the frustum. Isolate a single insert for this check.
            frame.camera.fov = 10.;
            let globals = frame.globals(16. / 9., false);
            assert!(globals.visible_glass([lo, hi]));
            assert!(!globals.visible_glass(bounds[(index + 1) % 3]));
            let (camera, [x, w, h]) = lens(&frame, index);
            assert!(x + w <= WIDTH && h <= H);
            let dir = car.body().conjugate() * (camera.aim - camera.eye);
            assert!(dir.x > previous + 0.25 && dir.z > 0.9);
            previous = dir.x;
            let position = car.body().conjugate() * (camera.eye - car.pos);
            assert!((position.x - (index as f32 - 1.) * 1.065).abs() < 0.002);
        }
    }

    #[test]
    fn original_glb_mirror_projection() {
        let root = std::path::Path::new("../../assets");
        let def = engine_core::Definition::read(&root.join("vehicles/model3.json")).unwrap();
        let (mut mesh, _) = engine_scene::load_car(&root.join(&def.file), &def).unwrap();
        let indices = mesh.indices.clone();
        assert!(project(&mut mesh).is_some());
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
