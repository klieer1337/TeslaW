//! Screen-space primitives only. The cabin display owns a separate Canvas.
use engine_renderer::ui::{Canvas, Color};
use glam::Vec2;
pub const fn rgb(v: u32) -> Color {
    [
        (v >> 16) as f32 / 255.,
        ((v >> 8) & 255) as f32 / 255.,
        (v & 255) as f32 / 255.,
        1.,
    ]
}
pub const BASE: Color = rgb(0x0c0d0e);
pub const SURFACE: Color = rgb(0x15171a);
pub const RAISED: Color = rgb(0x292d33);
pub const LINE: Color = rgb(0x40444b);
pub const WHITE: Color = rgb(0xf5f6f8);
pub const DIM: Color = rgb(0xbcc3cd);
pub const BLUE: Color = rgb(0x315dcc);
pub const FOCUS: Color = rgb(0x91baff);
pub const MINT: Color = rgb(0x72e1bb);
pub const AMBER: Color = rgb(0xffc170);
pub const RED: Color = rgb(0xff8a82);
pub const ICE: Color = rgb(0x89dcff);
pub const DARK: Color = alpha(BASE, 0.89);
pub const SMALL: f32 = 18.;
pub const BODY: f32 = 21.;
pub const LABEL: f32 = 24.;
pub const TITLE: f32 = 54.;
pub const EDGE: f32 = 28.;
pub const RADIUS: f32 = 6.;
pub const fn alpha(mut c: Color, a: f32) -> Color {
    c[3] *= a;
    c
}
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
pub type Rect = [f32; 4];

pub fn contains([x, y, w, h]: Rect, p: [f32; 2]) -> bool {
    (x..x + w).contains(&p[0]) && (y..y + h).contains(&p[1])
}

/// Small corner arcs, tessellated as disjoint spans to avoid seams on translucent fills.
pub fn panel(c: &mut Canvas, [x, y, w, h]: Rect, r: f32, color: Color) {
    let r = r.min(w * 0.5).min(h * 0.5);
    if r <= 0. {
        c.rect([x, y, w, h], color);
        return;
    }
    c.rect([x, y + r, w, h - 2. * r], color);
    let mut last = [r, 0.];
    for i in 1..=4 {
        let (s, k) = (i as f32 * std::f32::consts::FRAC_PI_8).sin_cos();
        let next = [r * (1. - s), r * (1. - k)];
        for (edge, dir) in [(y, 1.), (y + h, -1.)] {
            let span = |[inset, v]: [f32; 2]| {
                [[x + inset, edge + dir * v], [x + w - inset, edge + dir * v]]
            };
            c.strip(span(last), span(next), color);
        }
        last = next;
    }
}

pub fn line(c: &mut Canvas, a: [f32; 2], b: [f32; 2], weight: f32, ink: Color) {
    let a = Vec2::from(a);
    let b = Vec2::from(b);
    let v = (b - a).normalize_or_zero().perp();
    let core = (weight * 0.5 - 0.45).max(0.1);
    let span = |p: Vec2, s: f32, e: f32| [(p + s * v).into(), (p + e * v).into()];
    c.strip(span(a, -core, core), span(b, -core, core), ink);
    for sign in [-1., 1.] {
        let (s, e) = (sign * core, sign * (core + 0.9));
        let colors = [ink, alpha(ink, 0.)];
        c.shaded_strip(span(a, s, e), span(b, s, e), colors, colors);
    }
}
pub fn path(c: &mut Canvas, x: f32, y: f32, points: &[[f32; 2]], weight: f32, ink: Color) {
    for p in points.windows(2) {
        line(
            c,
            [x + p[0][0], y + p[0][1]],
            [x + p[1][0], y + p[1][1]],
            weight,
            ink,
        );
    }
}
pub fn chevron(c: &mut Canvas, x: f32, y: f32, dir: f32, color: Color) {
    path(
        c,
        x,
        y,
        &[[-3. * dir, -6.], [3. * dir, 0.], [-3. * dir, 6.]],
        2.,
        color,
    );
}
pub fn arrow(c: &mut Canvas, x: f32, y: f32, color: Color) {
    c.rect([x - 9., y - 1., 17., 2.], color);
    path(c, x, y, &[[2., -7.], [9., 0.], [2., 7.]], 2., color);
}

/// Two snowy crests share a cut that follows the road up to the pass.
// Top edge x, y, width and bottom edge x, width. Both sizes of the
// wordmark have the same silhouette, including the cut through the snow.
pub const CREST: [[f32; 5]; 5] = [
    [13., 7., 8., 0., 8.],
    [13., 7., 8., 20., 8.],
    [32., 0., 8., 15., 8.],
    [32., 0., 9., 47., 9.],
    [34., 11., 1., 26., 8.],
];
pub fn mark(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    for [u, top, a, v, b] in CREST {
        c.strip(
            [[x + u, y + top], [x + u + a, y + top]],
            [[x + v, y + 23.], [x + v + b, y + 23.]],
            ink,
        );
    }
}
pub fn brand(c: &mut Canvas, x: f32, y: f32) {
    mark(c, x, y + 2., WHITE);
    c.text([x + 72., y], 24., 3.4, true, WHITE, "WINTER ROADS");
}
#[derive(Clone, Copy)]
pub enum Icon {
    Garage,
    Settings,
    About,
    Play,
    Home,
    Retry,
    Road,
    Flag,
    Photo,
    Snow,
    Light,
    Wiper,
    Check,
    Warning,
}
pub fn icon(c: &mut Canvas, kind: Icon, x: f32, y: f32, ink: Color) {
    let mut stroke = |p: &[[f32; 2]]| path(c, x, y, p, 1.9, ink);
    match kind {
        Icon::Garage => {
            stroke(&[
                [-11., -2.],
                [-7., -8.],
                [7., -8.],
                [11., -2.],
                [11., 6.],
                [-11., 6.],
                [-11., -2.],
                [11., -2.],
            ]);
            for a in [-9., 5.] {
                c.rect([x + a, y + 1., 4., 2.], ink);
                c.rect([x + a, y + 6., 4., 3.], ink);
            }
        }
        Icon::Settings => {
            for (v, u) in [(-7., -3.), (0., 5.), (7., -5.)] {
                c.rect([x - 10., y + v - 1., 20., 2.], ink);
                panel(c, [x + u - 2., y + v - 3., 4., 6.], 1., ink);
            }
        }
        Icon::About => {
            let mut last = [10., 0.];
            for i in 1..=24 {
                let (s, k) = (std::f32::consts::TAU * i as f32 / 24.).sin_cos();
                let next = [10. * k, 10. * s];
                stroke(&[last, next]);
                last = next;
            }
            c.rect([x - 1., y - 1., 2., 6.], ink);
            c.rect([x - 1., y - 5., 2., 2.], ink);
        }
        Icon::Play => c.strip([[x - 6., y - 9.], [x - 6., y + 9.]], [[x + 9., y]; 2], ink),
        Icon::Home => {
            stroke(&[[-11., 0.], [0., -9.], [11., 0.]]);
            stroke(&[[-8., -2.], [-8., 8.], [8., 8.], [8., -2.]]);
        }
        Icon::Retry => {
            stroke(&[
                [-9., -3.],
                [-5., -8.],
                [2., -9.],
                [8., -5.],
                [9., 2.],
                [5., 8.],
                [-2., 9.],
                [-8., 5.],
            ]);
            stroke(&[[-9., -10.], [-9., -2.], [-2., -2.]]);
        }
        Icon::Road => {
            for s in [-1., 1.] {
                stroke(&[[s * 9., 9.], [s * 4., -9.]]);
            }
            for a in [-9., -3., 4.] {
                c.rect([x - 1., y + a, 2., 4.], ink);
            }
        }
        Icon::Flag => {
            c.rect([x - 9., y - 9., 2., 19.], ink);
            for row in 0..3 {
                for col in 0..4 {
                    if (row + col) % 2 == 0 {
                        c.rect(
                            [x - 7. + col as f32 * 4., y - 9. + row as f32 * 4., 4., 4.],
                            ink,
                        );
                    }
                }
            }
        }
        Icon::Photo => {
            stroke(&[
                [-11., -5.],
                [-5., -5.],
                [-3., -8.],
                [3., -8.],
                [5., -5.],
                [11., -5.],
                [11., 8.],
                [-11., 8.],
                [-11., -5.],
            ]);
            stroke(&[
                [-4., 1.],
                [-3., -2.],
                [0., -3.],
                [3., -2.],
                [4., 1.],
                [3., 4.],
                [0., 5.],
                [-3., 4.],
                [-4., 1.],
            ]);
        }
        Icon::Snow => {
            for i in 0..6 {
                let (s, k) = (std::f32::consts::TAU * i as f32 / 6.).sin_cos();
                let at = |u: f32, v: f32| [k * u + s * v, -s * u + k * v];
                stroke(&[[0., 0.], at(0., 11.)]);
                stroke(&[at(-3., 8.), at(0., 5.), at(3., 8.)]);
            }
        }
        Icon::Light => {
            stroke(&[
                [1., -7.],
                [7., -5.],
                [10., -1.],
                [10., 2.],
                [7., 5.],
                [1., 7.],
                [0., 0.],
                [1., -7.],
            ]);
            for a in [-5., 0., 5.] {
                stroke(&[[-11., a + 2.], [-3., a]]);
            }
        }
        Icon::Wiper => {
            stroke(&[
                [-6., 7.],
                [-11., -5.],
                [-5., -7.],
                [5., -7.],
                [11., -5.],
                [6., 7.],
                [-6., 7.],
            ]);
            stroke(&[[0., 7.], [6., -3.]]);
        }
        Icon::Check => stroke(&[[-8., 0.], [-2., 6.], [9., -6.]]),
        Icon::Warning => {
            stroke(&[[-10., 8.], [0., -10.], [10., 8.], [-10., 8.]]);
            c.rect([x - 1., y - 3., 2., 5.], ink);
            c.rect([x - 1., y + 4., 2., 2.], ink);
        }
    }
}

pub fn hint(c: &mut Canvas, x: f32, y: f32, key: &str, label: &str) -> f32 {
    let w = (c.measure(20., true, key) + 16.).max(27.);
    panel(c, [x, y, w, 28.], 4., LINE);
    c.text([x + 8., y + 3.], 20., 0., true, WHITE, key);
    c.text([x + w + 8., y + 2.], BODY, 0., true, WHITE, label) + 22.
}
pub fn meter(c: &mut Canvas, [x, y, w, h]: Rect, t: f32, ink: Color) {
    c.rect([x, y, w, h], LINE);
    c.rect([x, y, w * t.clamp(0., 1.), h], ink);
}
pub fn temperature(temp: f32, imperial: bool) -> String {
    if imperial {
        format!("{:.0}°F", temp * 1.8 + 32.)
    } else {
        format!("{temp:.0}°C")
    }
}
pub fn hour(h: f32) -> String {
    let min = (h * 60.).floor() as i32;
    format!("{:02}:{:02}", min / 60, min % 60)
}
