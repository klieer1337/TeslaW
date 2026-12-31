//! The in-world centre display. Keep the driver readout and moving route
//! together in one offscreen draw, independent of the player's HUD.
use super::{
    Frame, gpu,
    ui::{Canvas, Color, Ink},
};
use glam::Vec2;
use wgpu::*;

mod navigation;
mod panel;
mod touch;
mod traffic;
pub use touch::ConsoleAction;
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ConsolePage {
    #[default]
    Map,
    Expanded,
    Trip,
}
pub(crate) use traffic::Instance;

/// Display-only preferences. The simulation owns the controls and driving data.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Console {
    pub russian: bool,
    pub page: ConsolePage,
    pub assist: bool,
}
impl Console {
    pub fn toggle_scene(&mut self) {
        self.page = if self.page == ConsolePage::Expanded {
            ConsolePage::Map
        } else {
            ConsolePage::Expanded
        };
    }
    fn text<'a>(self, en: &'a str, ru: &'a str) -> &'a str {
        if self.russian { ru } else { en }
    }
}
const SPLIT: f32 = 684.;
const REVERSE: f32 = 520.;

pub(super) struct Display {
    pub view: TextureView,
    layer: Canvas,
    depth: TextureView,
    instances: Buffer,
    scene: traffic::Traffic,
    ground_end: u32,
    ink: Buffer,
    last: Option<Refresh>,
    surface: Option<touch::Surface>,
}

// Refresh the vector layer at 30 Hz. The camera feed and steering
// guides are sampled independently on every frame.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Refresh {
    tick: u32,
    console: Console,
    imperial: bool,
    backup: bool,
    lights: bool,
    high: bool,
    blink: [bool; 2],
    failed_lamp: bool,
    reverse: bool,
    wipers: Option<engine_core::WiperMode>,
}

pub(super) fn in_cabin(f: &Frame<'_>) -> bool {
    let eye = f.car.body().conjugate() * (f.camera.eye - f.car.pos);
    eye.x.abs() < 1.04 && (0.25..1.65).contains(&eye.y) && (-0.60..1.68).contains(&eye.z)
}
pub(super) fn reversing(f: &Frame<'_>) -> bool {
    f.car.speed() < -0.2
}

impl Display {
    pub fn new(d: &Device, format: TextureFormat, ui: &Canvas, body: &engine_scene::Mesh) -> Self {
        Self {
            view: gpu::view(d, 1024, 512, format),
            layer: ui.layer(),
            depth: gpu::view(d, 1024, 512, super::DEPTH),
            instances: gpu::buffer(d, (6 * size_of::<Instance>()) as u64, BufferUsages::VERTEX),
            scene: traffic::Traffic::default(),
            ground_end: 0,
            ink: gpu::buffer(d, (size_of::<Ink>() * 40960) as u64, BufferUsages::VERTEX),
            last: None,
            surface: touch::Surface::from_mesh(body),
        }
    }

    pub fn touch(&self, car: &engine_core::Car, aspect: f32, at: Vec2) -> Option<ConsoleAction> {
        let p = self.surface.as_ref()?.pick(car, aspect, at)?;
        touch::action(self.last?, p)
    }
    pub fn set_font(&mut self, ui: &Canvas) {
        self.layer = ui.layer();
        self.last = None;
    }
    pub fn prepare(
        &mut self,
        f: &Frame<'_>,
        console: Console,
        imperial: bool,
        backup: bool,
        capture: bool,
    ) -> bool {
        let next = Refresh {
            tick: (f.time * 30.) as u32,
            console,
            imperial,
            backup,
            lights: f.lights,
            high: f.optics.high > 0.5,
            blink: f.optics.blink,
            failed_lamp: lamp_fault(f),
            reverse: reversing(f),
            wipers: (f.wipers.indicator() > 0.).then_some(f.wipers.mode()),
        };
        if !capture && self.last == Some(next) {
            return false;
        }
        self.last = Some(next);
        let c = &mut self.layer;
        c.begin(1024, 512);
        let day = if f.weather.day() > 0.38 { 1. } else { 0. };
        let width = if backup {
            REVERSE
        } else if console.page == ConsolePage::Expanded {
            1440.
        } else {
            SPLIT
        };
        self.scene.paint(c, f, day, width, console.assist);
        self.ground_end = c.vertices.len() as u32;
        if backup {
            c.rect([width, 0., 1440. - width, traffic::FLOOR], rgb(0x171a20));
            c.text(
                [width + 36., 16.],
                41.,
                0.,
                true,
                rgb(0xfafafa),
                console.text("Rear camera", "Камера заднего вида"),
            );
        } else if console.page == ConsolePage::Trip {
            panel::trip(c, f, day, imperial, console);
        } else if console.page == ConsolePage::Map {
            navigation::paint(c, f, day, imperial, console);
        }
        panel::instruments(c, f, imperial, day, console, width);
        if !backup && let Some(mode) = next.wipers {
            panel::wipers(c, mode, day, console);
        }
        true
    }

    pub fn render(
        &self,
        encoder: &mut CommandEncoder,
        q: &Queue,
        pipes: &super::Pipelines,
        atlas: &BindGroup,
        models: [&gpu::Geometry; 2],
        timestamp_writes: Option<RenderPassTimestampWrites<'_>>,
    ) {
        let c = &self.layer;
        let bytes = bytemuck::cast_slice(&c.vertices);
        debug_assert!(bytes.len() as u64 <= self.ink.size());
        q.write_buffer(&self.ink, 0, bytes);
        q.write_buffer(
            &self.instances,
            0,
            bytemuck::cast_slice(&self.scene.instances),
        );
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Cabin instruments and 3D traffic"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(wgpu::Color::BLACK),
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
            timestamp_writes,
            ..Default::default()
        });
        let pixels = |n: f32| (n * 512. / 720.).round() as u32;
        let width = pixels(self.scene.width);
        pass.set_pipeline(&pipes.tablet);
        pass.set_bind_group(0, atlas, &[]);
        pass.set_vertex_buffer(0, self.ink.slice(..));
        pass.set_scissor_rect(0, 0, width, pixels(traffic::FLOOR));
        pass.draw(0..self.ground_end, 0..1);
        pass.set_pipeline(&pipes.miniatures);
        pass.set_scissor_rect(
            0,
            pixels(traffic::TOP),
            width,
            pixels(traffic::FLOOR) - pixels(traffic::TOP),
        );
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for mesh in models {
            mesh.draw_miniatures(&mut pass, self.scene.instances.len() as u32);
        }
        pass.set_pipeline(&pipes.tablet);
        pass.set_vertex_buffer(0, self.ink.slice(..));
        pass.set_scissor_rect(0, 0, 1024, 512);
        pass.draw(self.ground_end..c.vertices.len() as u32, 0..1);
    }
}

fn rgb(hex: u32) -> Color {
    [
        (hex >> 16) as f32 / 255.,
        ((hex >> 8) & 255) as f32 / 255.,
        (hex & 255) as f32 / 255.,
        1.,
    ]
}

fn tint(night: u32, day: u32, t: f32) -> Color {
    let a = rgb(night);
    let b = rgb(day);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn line(c: &mut Canvas, a: Vec2, b: Vec2, width: f32, color: Color) {
    let n = (b - a).normalize_or_zero().perp() * width * 0.5;
    c.strip(
        [(a - n).into(), (a + n).into()],
        [(b - n).into(), (b + n).into()],
        color,
    );
}

fn disk(c: &mut Canvas, p: Vec2, r: f32, color: Color) {
    for i in 0..24 {
        let edge =
            |j| (p + Vec2::from_angle(j as f32 * std::f32::consts::TAU / 24.) * r).to_array();
        c.strip([p.into(); 2], [edge(i), edge(i + 1)], color);
    }
}

fn center(c: &mut Canvas, x: f32, y: f32, size: f32, bold: bool, color: Color, text: &str) {
    let w = c.text_width(size, bold, text);
    c.text([x - w * 0.5, y], size, 0., bold, color, text);
}

fn clock(hour: f32) -> String {
    let minutes = (hour.rem_euclid(24.) * 60.).floor() as u32 % 1440;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn speed(velocity: f32, imperial: bool) -> u32 {
    (velocity.abs() * if imperial { 2.236_94 } else { 3.6 }).round() as u32
}

fn lamp_fault(f: &Frame<'_>) -> bool {
    f.lights && f.car.dents.ends[..2].iter().any(|d| *d >= 0.61)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn units_and_clock_follow_the_simulation() {
        assert_eq!(clock(14.25), "14:15");
        assert_eq!(clock(24.), "00:00");
        assert_eq!(speed(-2.5, false), 9);
        assert_eq!(speed(34.5, true), 77);
    }
}
