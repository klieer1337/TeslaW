//! The in-world centre display. Keep the driver readout and moving route
//! together in one offscreen draw, independent of the player's HUD.
use super::{
    Frame, gpu,
    ui::{Canvas, Color, Ink},
};
use glam::Vec2;
use wgpu::*;

mod navigation;

pub(super) struct Display {
    pub view: TextureView,
    layer: Canvas,
    ink: Buffer,
    last: Option<Refresh>,
}

// Refresh the vector layer at 30 Hz. The camera feed and steering
// guides are sampled independently on every frame.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Refresh {
    tick: u32,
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
    pub fn new(d: &Device, format: TextureFormat, ui: &Canvas) -> Self {
        Self {
            view: gpu::view(d, 1024, 512, format),
            layer: ui.layer(),
            ink: gpu::buffer(d, (size_of::<Ink>() * 32768) as u64, BufferUsages::VERTEX),
            last: None,
        }
    }

    pub fn prepare(&mut self, f: &Frame<'_>, imperial: bool, backup: bool, capture: bool) -> bool {
        let next = Refresh {
            tick: (f.time * 30.) as u32,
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
        let day = f.weather.day();
        if backup {
            c.rect([520., 0., 920., 720.], rgb(0x101b28));
            c.text([565., 16.], 76., 0., true, rgb(0xf0f6ff), "Rear camera");
            let amber = rgb(0xffba57);
            for x in [1250., 1300., 1350.] {
                line(c, Vec2::new(x, 41.), Vec2::new(x + 20., 67.), 9., amber);
                line(c, Vec2::new(x + 20., 62.), Vec2::new(x, 88.), 9., amber);
            }
        } else {
            navigation::paint(c, f, day, imperial);
            if let Some(mode) = next.wipers {
                wiper_card(c, mode, day);
            }
        }
        instruments(c, f, imperial, day);
        true
    }

    pub fn render(
        &mut self,
        encoder: &mut CommandEncoder,
        q: &Queue,
        pipeline: &RenderPipeline,
        atlas: &BindGroup,
    ) {
        let c = &self.layer;
        let bytes = bytemuck::cast_slice(&c.vertices);
        debug_assert!(bytes.len() as u64 <= self.ink.size());
        q.write_buffer(&self.ink, 0, bytes);
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("Cabin instruments"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &self.view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(wgpu::Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, atlas, &[]);
        pass.set_vertex_buffer(0, self.ink.slice(..));
        pass.draw(0..c.vertices.len() as u32, 0..1);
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

fn wiper_card(c: &mut Canvas, mode: engine_core::WiperMode, day: f32) {
    let bg = tint(0x1e2a38, 0xf6f8fb, day);
    let fg = tint(0xfafcff, 0x151e2b, day);
    let blue = rgb(0x1571df);
    let mut pill = |x: f32, y: f32, w: f32, h: f32, color: Color| {
        disk(c, Vec2::new(x + h * 0.5, y + h * 0.5), h * 0.5, color);
        disk(c, Vec2::new(x + w - h * 0.5, y + h * 0.5), h * 0.5, color);
        c.rect([x + h * 0.5, y, w - h, h], color);
    };
    pill(543., 563., 874., 133., bg);
    use engine_core::WiperMode::*;
    let slots = [
        (Off, 632., 154.),
        (Intermittent, 764., 102.),
        (Frequent, 868., 102.),
        (Slow, 980., 114.),
        (Fast, 1108., 138.),
        (Auto, 1295., 206.),
    ];
    for (item, x, width) in slots {
        if item == mode {
            pill(x - width * 0.5, 579., width, 101., blue);
        }
    }
    for (item, x, _) in slots {
        center(
            c,
            x,
            595.,
            62.,
            true,
            if item == mode { rgb(0xffffff) } else { fg },
            item.label(),
        );
    }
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

fn instruments(c: &mut Canvas, f: &Frame<'_>, imperial: bool, day: f32) {
    let car = f.car;
    let v = car.speed();
    let kw = car.battery_kw.round() as i32;
    let fg = rgb(0xf6faff);
    let dim = rgb(0x9caec2);
    let mint = rgb(0x4fe9b2);
    let bg = tint(0x0b111c, 0x1b2533, day);
    c.gradient([0., 0., 520., 720.], bg, tint(0x131e2d, 0x263344, day));
    c.text([40., 26.], 65., 0., true, fg, &clock(f.weather.hour));
    let temp = if imperial {
        format!("{:.0}°F", f.weather.temp * 1.8 + 32.)
    } else {
        format!("{:.0}°C", f.weather.temp)
    };
    center(c, 290., 29., 60., false, dim, &temp);
    // Headlamp lens and three dipped rays.
    let high = f.lights && f.optics.high > 0.5;
    let lamp = if lamp_fault(f) {
        rgb(0xffb74a)
    } else if high {
        rgb(0x56adff)
    } else if f.lights {
        mint
    } else {
        rgb(0x516175)
    };
    disk(c, Vec2::new(445., 63.), 23., lamp);
    c.rect([418., 38., 22., 51.], tint(0x121c2a, 0x243142, day));
    for y in [45., 61., 77.] {
        line(
            c,
            Vec2::new(429., y),
            Vec2::new(398., y + if high { 0. } else { 7. }),
            6.,
            lamp,
        );
    }
    let digits = speed(v, imperial).to_string();
    let font = (435. / c.text_width(1., true, &digits)).min(320.);
    center(c, 260., 246. - font * 0.52, font, true, fg, &digits);
    let reverse = reversing(f);
    disk(
        c,
        Vec2::new(179., 418.),
        39.,
        if reverse { rgb(0xffb74a) } else { mint },
    );
    center(
        c,
        179.,
        381.,
        72.,
        true,
        bg,
        if reverse { "R" } else { "D" },
    );
    c.text(
        [242., 377.],
        75.,
        0.,
        false,
        fg,
        if imperial { "mph" } else { "km/h" },
    );
    // Physical telltales stay in the cabin even with the external HUD off.
    for (i, active) in f.optics.blink.into_iter().enumerate() {
        if active {
            let sign = i as f32 * 2. - 1.;
            let tip = Vec2::new(260. + sign * 226., 417.);
            let tail = tip - Vec2::X * (sign * 62.);
            line(c, tail, tip, 12., mint);
            for y in [-27., 27.] {
                line(c, tip, tip + Vec2::new(-sign * 29., y), 12., mint);
            }
        }
    }
    let pivot = 180.;
    c.rect([44., 511., 432., 14.], rgb(0x425369));
    let load = if kw < 0 {
        (kw as f32 / 100.).max(-1.) * 136.
    } else {
        (kw as f32 / 360.).min(1.) * 296.
    };
    c.rect(
        [pivot + load.min(0.), 511., load.abs(), 14.],
        if kw < 0 { mint } else { fg },
    );
    c.rect([pivot - 2., 503., 4., 30.], fg);
    c.text(
        [42., 535.],
        48.,
        0.,
        true,
        if kw < 0 { mint } else { dim },
        if kw < 0 { "REGEN" } else { "POWER" },
    );
    let watts = format!("{kw} kW");
    c.text(
        [476. - c.text_width(50., true, &watts), 532.],
        50.,
        0.,
        true,
        fg,
        &watts,
    );
    c.rect([42., 604., 434., 2.], rgb(0x364457));
    let trip = if imperial {
        format!("{:.1} mi", car.distance / 1609.344)
    } else {
        format!("{:.1} km", car.distance * 0.001)
    };
    c.text([42., 630.], 52., 0., true, dim, "TRIP");
    c.text(
        [476. - c.text_width(56., false, &trip), 626.],
        56.,
        0.,
        false,
        fg,
        &trip,
    );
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
