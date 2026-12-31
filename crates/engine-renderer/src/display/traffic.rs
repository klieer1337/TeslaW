//! Perspective road and car instances share a single camera and a road-relative origin.
use super::{Canvas, Color, Frame, rgb, tint};
use bytemuck::{Pod, Zeroable};
use engine_core::road;
use glam::{Mat4, Vec2, Vec3, Vec4};

pub(super) const FLOOR: f32 = 625.;
pub(super) const TOP: f32 = 167.;
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct Instance {
    clip: [f32; 16],
    paint: [f32; 4],
    lights: [f32; 4],
}

#[derive(Default)]
pub(super) struct Traffic {
    pub instances: Vec<Instance>,
    pub width: f32,
}
struct Camera {
    station: f32,
    x: f32,
    dir: f32,
    heading: f32,
    vp: Mat4,
}
impl Camera {
    fn new(f: &Frame<'_>, width: f32) -> Self {
        let car = f.car;
        let station = -car.pos.z;
        let dir = car.road_direction();
        let heading = road::heading(station) + if dir < 0. { std::f32::consts::PI } else { 0. };
        // Back out smoothly to bring cars alongside and just behind the player into view.
        let mut near = 0f32;
        for d in f.drivers {
            let gap = (d.s - station) * dir;
            let side = (d.offset() - road::offset(car.pos)).abs();
            let proximity = (1. - (gap + 2.).abs() / 11.).clamp(0., 1.);
            near = near.max(proximity * (1. - (side - 4.).max(0.) / 4.).max(0.));
        }
        let k = 1. + 0.34 * near;
        let eye = Vec3::new(0., 6.38, 11.55) * k;
        let (s, c) = 0.32f32.sin_cos();
        let focus = 740.;
        let horizon = 86. - near * 42.;
        let center = Vec2::new(width * 0.5, horizon + focus * s / c);
        // Off-axis projection into the shared 1440 x 720 logical canvas.
        let projection = Mat4::from_cols(
            Vec4::X * (focus / 720.),
            Vec4::Y * (focus / 360.),
            Vec4::new(1. - center.x / 720., center.y / 360. - 1., 0., -1.),
            Vec4::Z,
        );
        let vp = projection * Mat4::look_to_rh(eye, Vec3::new(0., -s, -c), Vec3::Y);
        Self {
            station,
            x: car.pos.x,
            dir,
            heading,
            vp,
        }
    }
    fn local(&self, s: f32, x: f32) -> Vec3 {
        let (sn, cs) = self.heading.sin_cos();
        let dx = x - self.x;
        let ds = s - self.station;
        Vec3::new(dx * cs - ds * sn, 0., -ds * cs - dx * sn)
    }
    fn screen(&self, p: Vec3) -> Vec2 {
        let q = self.vp * p.extend(1.);
        Vec2::new(720. * (1. + q.x / q.w), 360. * (1. - q.y / q.w))
    }
    fn row(&self, d: f32) -> Row {
        let s = self.station + self.dir * d;
        let p = self.local(s, road::center(s));
        let origin = self.screen(p);
        let scale = self.screen(p + Vec3::X).x - origin.x;
        Row { origin, scale }
    }
}
#[derive(Clone, Copy)]
struct Row {
    origin: Vec2,
    scale: f32,
}
impl Row {
    fn edge(self, x: f32, w: f32) -> [[f32; 2]; 2] {
        let p = self.origin + Vec2::X * (x * self.scale);
        let r = Vec2::X * (w * self.scale * 0.5);
        [(p - r).into(), (p + r).into()]
    }
}
fn opacity(mut color: Color, alpha: f32) -> Color {
    color[3] = alpha;
    color
}

fn road_view(c: &mut Canvas, cam: &Camera, f: &Frame<'_>, day: f32, guide: bool, width: f32) {
    let sky = tint(0x1b1d21, 0xf6f7f8, day);
    let floor = tint(0x35383e, 0xd4d8de, day);
    let bed = tint(0x44484f, 0xbec4cb, day);
    let lane = tint(0x9ca1aa, 0xffffff, day);
    c.shaded_strip(
        [[0., 0.], [width, 0.]],
        [[0., FLOOR], [width, FLOOR]],
        [sky; 2],
        [floor; 2],
    );
    let offset = road::offset(f.car.pos) * cam.dir;
    let target = road::nearest_lane(offset);
    let lead = guide
        && offset > 0.
        && offset < road::ASPHALT_EDGE
        && f.car.speed() > 3.
        && (f.car.yaw - cam.heading).cos() > 0.86;
    // Keep all the dashes fixed to road stations when the vehicle changes speed.
    let phase = (cam.station * cam.dir).rem_euclid(9.);
    let mut previous = cam.row(-6.);
    for i in -5..=76 {
        let d = i as f32;
        let next = cam.row(d);
        let fade = |r: Row| ((r.origin.y - 156.) / 132.).clamp(0., 1.);
        let mut strip = |x: f32, w: f32, color: Color, a: f32| {
            c.shaded_strip(
                previous.edge(x, w),
                next.edge(x, w),
                [opacity(color, fade(previous) * a); 2],
                [opacity(color, fade(next) * a); 2],
            );
        };
        strip(0., road::ASPHALT_EDGE * 2., bed, 0.82);
        for side in [-1., 1.] {
            strip(side * road::ASPHALT_EDGE, 0.1, lane, 0.9);
            strip(side * 0.095, 0.068, lane, 0.96);
            strip(side * road::RAIL, 0.25, bed, 0.95);
        }
        if lead && d >= 0. {
            let path = |z: f32| {
                let t = (z / 18.).clamp(0., 1.);
                offset + (target - offset) * t * t * (3. - 2. * t)
            };
            for (w, a) in [(1.48, 0.20), (0.5, 0.95)] {
                let blue = rgb(0x147eff);
                c.shaded_strip(
                    previous.edge(path(d - 1.), w),
                    next.edge(path(d), w),
                    [opacity(blue, fade(previous) * a); 2],
                    [opacity(blue, fade(next) * a); 2],
                );
            }
        }
        previous = next;
    }
    for j in -1..=9 {
        let start = 9. * j as f32 - phase;
        if start + 3.6 < -5. || start > 76. {
            continue;
        }
        let a = cam.row(start.max(-5.));
        let b = cam.row(start + 3.6);
        for x in [-road::LANE_WIDTH, road::LANE_WIDTH] {
            let color = |r: Row| opacity(lane, ((r.origin.y - 163.) / 109.).clamp(0., 1.));
            c.shaded_strip(
                a.edge(x, 0.115),
                b.edge(x, 0.115),
                [color(a); 2],
                [color(b); 2],
            );
        }
    }
}

fn shadow(c: &mut Canvas, cam: &Camera, model: Mat4, alert: bool) {
    let point = |x, z| {
        cam.screen(model.transform_point3(Vec3::new(x, 0., z)))
            .to_array()
    };
    let ink = if alert { rgb(0xff442a) } else { rgb(0x0b111c) };
    let alpha = if alert { 0.99 } else { 0.76 };
    let core = opacity(ink, alpha);
    let edge = opacity(ink, 0.);
    let v = |p: Vec2, k: f32| point(1.55 * p.x * k, 3.18 * p.y * k);
    let mut a = Vec2::X;
    for i in 1..=20 {
        let b = Vec2::from_angle(i as f32 * std::f32::consts::TAU / 20.);
        c.shaded_strip(
            [v(a, 0.52), v(b, 0.52)],
            [v(a, 1.), v(b, 1.)],
            [core; 2],
            [edge; 2],
        );
        c.strip([point(0., 0.); 2], [v(a, 0.52), v(b, 0.52)], core);
        a = b;
    }
}
impl Traffic {
    pub fn paint(&mut self, c: &mut Canvas, f: &Frame<'_>, day: f32, width: f32, guide: bool) {
        self.width = width;
        self.instances.clear();
        let cam = Camera::new(f, width);
        road_view(c, &cam, f, day, guide, width);
        let mut add =
            |p: Vec3, yaw: f32, paint: [f32; 3], brake: f32, blink: [bool; 2], player: bool| {
                let model = Mat4::from_translation(p) * Mat4::from_rotation_y(cam.heading - yaw);
                let blind = !player && p.z > -1.5 && p.z < 6. && p.x.abs() < 5.4 && p.x.abs() > 1.4;
                let alert = blind && f.optics.blink[usize::from(p.x > 0.)];
                shadow(c, &cam, model, alert);
                let [r, g, b] = if alert { [0.98, 0.15, 0.08] } else { paint };
                self.instances.push(Instance {
                    clip: (cam.vp * model).to_cols_array(),
                    paint: [r, g, b, brake],
                    lights: [
                        blink[0] as u8 as f32,
                        blink[1] as u8 as f32,
                        player as u8 as f32,
                        0.,
                    ],
                });
            };
        let car = f.car;
        add(
            Vec3::ZERO,
            car.yaw,
            f.color.map(|x| x.sqrt().clamp(0.06, 0.98)),
            car.brake,
            f.optics.blink,
            true,
        );
        let [r, g, b, _] = tint(0xa6acb5, 0x939ba6, day);
        for (i, d) in f.drivers.iter().enumerate() {
            let p = cam.local(d.s, d.pos().x);
            if !(-48. ..=8.).contains(&p.z) {
                continue;
            }
            let on = (f.time + 0.173 * i as f32).rem_euclid(0.72) < 0.35;
            let blink = d.indicators().map(|b| b && on);
            add(p, d.yaw(), [r, g, b], d.brake as u8 as f32, blink, false);
        }
    }
}
