use crate::{Frame, gpu::buffer};
use bytemuck::{Pod, Zeroable};
use engine_core::road;
use glam::Vec3;
use wgpu::{Buffer, BufferUsages, Device, Queue};

const CAPACITY: usize = 1792;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Strip {
    a: [f32; 4],
    b: [f32; 4],
}
pub struct Trails {
    upload: Buffer,
    previous: Option<[Vec3; 4]>,
    cursor: usize,
    count: usize,
}
impl Trails {
    pub fn new(d: &Device) -> Self {
        Self {
            upload: buffer(
                d,
                (CAPACITY * size_of::<Strip>()) as u64,
                BufferUsages::VERTEX,
            ),
            previous: None,
            cursor: 0,
            count: 0,
        }
    }
    pub fn update(&mut self, q: &Queue, f: &Frame) {
        let c = f.car;
        if f.drivers.is_empty() || c.distance < 0.01 {
            self.previous = None;
            self.cursor = 0;
            self.count = 0;
            return;
        }
        let rot = c.rot();
        let hub = |i| c.pos + rot * c.bent_hub(f.vehicle, i);
        if let Some(old) = self.previous {
            let delta = (hub(0) - old[0]) * Vec3::new(1., 0., 1.);
            if delta.length_squared() < 0.135 * 0.135 {
                return;
            }
        }
        let now = [0, 1, 2, 3].map(|i| {
            let mut p = hub(i);
            p.y = engine_scene::snow_height(p, f.weather.cover) + 0.009;
            p
        });
        if let Some(old) = self.previous {
            let d = now[0].distance(old[0]);
            if d < 5.
                && (f.weather.cover > 0.08
                    || c.slip() > 0.19
                    || c.wheels.iter().any(|w| w.powder > 0.))
            {
                let strips = [0, 1, 2, 3].map(|i| {
                    let w = c.wheels[i];
                    let pressure = (w.normal / 4439.).clamp(0., 1.4);
                    let fresh = (f.weather.cover * 0.68 + w.powder * 4.3).min(1.);
                    let overlap = if i < 2 { 0.56 } else { 0.82 };
                    let mark = if fresh > 0.052 && !matches!(w.surface, Some(road::Surface::Ice)) {
                        fresh * (0.62 + pressure * 0.38) * overlap
                    } else {
                        -((w.slip - 0.18) * 1.3).clamp(0., 0.74)
                    };
                    Strip {
                        a: old[i].extend(f.time).into(),
                        b: now[i].extend(if w.normal > 0. { mark } else { 0. }).into(),
                    }
                });
                q.write_buffer(
                    &self.upload,
                    (self.cursor * size_of::<Strip>()) as u64,
                    bytemuck::cast_slice(&strips),
                );
                self.cursor = (self.cursor + 4) % CAPACITY;
                self.count = (self.count + 4).min(CAPACITY);
            }
        }
        self.previous = Some(now);
    }
    pub fn draw(&self, pass: &mut super::DrawPass) {
        pass.set_vertex_buffer(0, self.upload.slice(..));
        pass.draw(0..42, 0..self.count as u32);
    }
}
