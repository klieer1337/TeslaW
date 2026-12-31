//! Timber lodges form short hamlets along the pass. Structures belong to
//! the same streamed tile as their footings, local lights and snow cover.
use super::{COLS, Mesh, ROWS, UV, Vec3, beam, point, road};

const TIMBER: f32 = 14.;
const LIT: f32 = 15.;
const POWDER: f32 = 16.;
const BULB: f32 = 17.;
const STONE: f32 = 18.;
const DARK: [f32; 3] = [0.085, 0.041, 0.022];
const INK: [f32; 3] = [0.035, 0.039, 0.046];
const SNOW: [f32; 3] = [0.73, 0.81, 0.91];

struct Building {
    origin: Vec3,
    across: Vec3,
    front: Vec3,
    width: f32,
    depth: f32,
    wall: f32,
    top: f32,
    wood: [f32; 3],
    tone: u32,
}

fn block(m: &mut Mesh, c: Vec3, a: Vec3, b: Vec3, h: f32, color: [f32; 3], kind: f32) {
    // a and b are the two horizontal half-extents.
    let y = Vec3::Y * h * 0.5;
    let q = [c - a - b, c + a - b, c + a + b, c - a + b];
    for i in 0..4 {
        let (p, r) = (q[i], q[(i + 1) % 4]);
        m.quad([p - y, r - y, r + y, p + y], color, kind, UV);
    }
    m.quad(q.map(|p| p + y), color, kind, UV);
    m.quad(q.map(|p| p - y), color, kind, UV);
}

fn panel(m: &mut Mesh, center: Vec3, x: Vec3, h: f32, color: [f32; 3], kind: f32) {
    let y = Vec3::Y * h * 0.5;
    m.quad(
        [
            center - x - y,
            center + x - y,
            center + x + y,
            center - x + y,
        ],
        color,
        kind,
        UV,
    );
}

// Dark outer jamb, recessed glazing, shutters and a projecting sill.
fn window(m: &mut Mesh, c: Vec3, face: Vec3, seed: u32) {
    let x = Vec3::Y.cross(face);
    let at = c + face * 0.045;
    panel(m, at, x * 0.83, 1.86, DARK, TIMBER);
    let warm = match seed % 6 {
        0 => [0.038, 0.065, 0.10],
        1 => [1., 0.54, 0.19],
        2 => [0.65, 0.29, 0.10],
        _ => [1., 0.42, 0.12],
    };
    panel(m, at + face * 0.025, x * 0.67, 1.56, warm, LIT);
    for side in [-1., 1.] {
        let shutter = at + x * (side * 1.03);
        panel(m, shutter, x * 0.19, 1.83, [0.113, 0.044, 0.019], TIMBER);
        for y in [-0.57, 0.57] {
            panel(
                m,
                shutter + face * 0.02 + Vec3::Y * y,
                x * 0.2,
                0.07,
                INK,
                11.,
            );
        }
    }
    let ledge = at - Vec3::Y * 0.935;
    block(m, ledge, x * 0.93, face * 0.21, 0.13, DARK, 11.);
    panel(
        m,
        ledge + face * 0.214 + Vec3::Y * 0.083,
        x * 0.89,
        0.063,
        SNOW,
        POWDER,
    );
}

impl Building {
    fn draw(&self, m: &mut Mesh) -> Vec3 {
        let (a, b, w, d) = (self.across, self.front, self.width, self.depth);
        let (wall, top) = (self.wall, self.top);
        let y = Vec3::Y;
        let p = |x: f32, h: f32, z: f32| self.origin + a * x + y * h + b * z;
        // A masonry plinth stays under the bank even on the downhill side.
        block(
            m,
            p(0., -0.8, 0.),
            a * (w + 0.07),
            b * (d + 0.07),
            6.6,
            [0.34, 0.28, 0.213],
            STONE,
        );
        block(
            m,
            p(0., (wall + 2.49) * 0.5, 0.),
            a * w,
            b * d,
            wall - 2.49,
            self.wood,
            TIMBER,
        );
        let slope = (top - wall) / w;
        let end = w + 0.93;
        let eave = wall - 0.93 * slope;
        for side in [-1., 1.] {
            // Timber gable meets the underside of both pitched roof slabs.
            let z = side * d;
            m.quad(
                [
                    p(-w, wall, z),
                    p(w, wall, z),
                    p(0.002, top, z),
                    p(-0.002, top, z),
                ],
                self.wood,
                TIMBER,
                UV,
            );
            let strip = |v: f32, h: f32| p(v * side, h, d + 1.04);
            let end_b = b * (d + 1.04) * 2.;
            let roof = [
                strip(0., top),
                strip(end, eave),
                strip(end, eave) - end_b,
                strip(0., top) - end_b,
            ];
            m.quad(roof, DARK, TIMBER, UV);
            let drift = y * 0.34;
            let surface = roof.map(|v| v + drift);
            m.quad(surface, SNOW, POWDER, UV);
            for j in 0..3 {
                m.quad(
                    [roof[j], roof[j + 1], surface[j + 1], surface[j]],
                    SNOW,
                    POWDER,
                    UV,
                );
            }
            beam(
                m,
                roof[1] - y * 0.09,
                roof[2] - y * 0.09,
                0.24,
                0.26,
                DARK,
                11.,
            );
            for s in [-1., 1.] {
                let edge = (d + 1.06) * s;
                beam(
                    m,
                    p(0., top - 0.11, edge),
                    p(end * side, eave - 0.11, edge),
                    0.17,
                    0.26,
                    DARK,
                    11.,
                );
                let corner = p(w * side, 0., s * d);
                beam(
                    m,
                    corner - y * 0.5,
                    corner + y * wall,
                    0.25,
                    0.25,
                    DARK,
                    11.,
                );
            }
            for i in -1..=1 {
                let x = i as f32 * w * 0.63;
                let id = self.tone + (i + 1) as u32;
                window(m, p(x, wall - 1.54, z), b * side, id);
                if i == 0 && side > 0. {
                    panel(m, p(0., 1.16, d + 0.09), a * 0.83, 2.52, DARK, TIMBER);
                    panel(
                        m,
                        p(0., 1.55, d + 0.12),
                        a * 0.48,
                        0.85,
                        [0.46, 0.21, 0.084],
                        LIT,
                    );
                } else {
                    window(m, p(x, 1.37, z + side * 0.08), b * side, id + 2);
                }
            }
            if top - wall > 2.12 {
                window(m, p(0., wall + 0.83, z), b * side, self.tone + 3);
            }
            for i in 0..3 {
                let along = (i as f32 - 1.) * d * 0.64;
                window(
                    m,
                    p(w * side, wall - 1.52, along),
                    a * side,
                    self.tone + i + 3,
                );
                window(
                    m,
                    p((w + 0.08) * side, 1.37, along),
                    a * side,
                    self.tone + i + 2,
                );
            }
        }
        // Cantilevered balcony and snow-covered handrail.
        let deck = wall - 2.68;
        block(
            m,
            p(0., deck, d + 0.67),
            a * (w + 0.35),
            b * 0.76,
            0.24,
            DARK,
            11.,
        );
        let rim = d + 1.36;
        for i in 0..=26 {
            let at = p(w * (i as f32 / 13. - 1.), deck, rim);
            beam(m, at, at + y * 1.02, 0.105, 0.13, self.wood, 11.);
        }
        for (height, h, mat, color) in [
            (0.23, 0.1, 11., DARK),
            (1.02, 0.16, 11., DARK),
            (1.135, 0.072, POWDER, SNOW),
        ] {
            beam(
                m,
                p(-w - 0.2, deck + height, rim),
                p(w + 0.2, deck + height, rim),
                0.205,
                h,
                color,
                mat,
            );
        }
        for side in [-1., 1.] {
            let end = p(side * w, deck + 1., rim);
            beam(m, end, end - b * 1.36, 0.17, 0.16, DARK, 11.);
            let post = p(side * (w - 0.25), deck, d + 1.08);
            beam(m, post - y * (deck + 1.), post, 0.22, 0.21, DARK, 11.);
            beam(m, post - y * 0.95, post - b, 0.18, 0.18, DARK, 11.);
        }
        if self.tone % 3 != 1 {
            // Small warm bulbs sit under the front rake. The roof hides them from above.
            for side in [-1., 1.] {
                for j in 0..11 {
                    let x = (0.5 + j as f32) * end / 11.;
                    let at = p(x * side, top - slope * x - 0.31, d + 1.12);
                    let size = if j % 3 == 0 { 0.081 } else { 0.064 };
                    panel(m, at, a * size, 2.4 * size, [1., 0.46, 0.12], 22.);
                }
            }
        } else {
            // A covered porch with a shallow snow-covered roof.
            let porch = p(0., 2.52, d + 1.43);
            block(m, porch, a * 2.08, b * 1.45, 0.18, DARK, 11.);
            block(m, porch + y * 0.15, a * 2.12, b * 1.49, 0.16, SNOW, POWDER);
            for side in [-1., 1.] {
                let col = porch + a * 1.84 * side + b * 1.24;
                beam(m, col - y * 3.4, col, 0.23, 0.23, DARK, 11.);
                beam(
                    m,
                    col - y * 0.88,
                    col - a * side * 0.82,
                    0.14,
                    0.14,
                    DARK,
                    11.,
                );
            }
        }
        let chimney = p(-w * 0.47, top - 0.38, -d * 0.32);
        block(
            m,
            chimney,
            a * 0.45,
            b * 0.38,
            4.,
            [0.275, 0.159, 0.092],
            STONE,
        );
        block(m, chimney + y * 2., a * 0.58, b * 0.51, 0.19, INK, 11.);
        block(
            m,
            chimney + y * 2.15,
            a * 0.57,
            b * 0.50,
            0.13,
            SNOW,
            POWDER,
        );
        let pot = chimney + y * 2.35;
        block(m, pot, a * 0.24, b * 0.24, 0.42, INK, 11.);
        pot + y * 0.21
    }
}

fn plot(id: i32, side: f32) -> bool {
    let n = id.rem_euclid(31);
    if side > 0. {
        matches!(n, 30 | 1 | 2 | 15 | 17 | 24)
    } else {
        matches!(n, 2 | 3 | 14 | 15 | 25 | 26)
    }
}

// Keep the near-tree prefix and the RNG stream intact. In clearings, move
// the dense stand back and leave scattered young firs on the shoulder.
pub(super) fn trees(id: i32, side: f32, x: f32, s: f32, h: f32, i: usize) -> (f32, f32) {
    let n = id.rem_euclid(31);
    let local = s - id as f32 * super::SIZE as f32;
    let clearing = plot(id, side)
        || (n == 0 && side > 0. && (local < 13. || local > 24.))
        || (n == 1 && side < 0. && local > 24.)
        || matches!(n,9..=12|20..=21);
    if !clearing {
        return (x, h);
    }
    let distance = x.abs();
    if i < super::NEAR_TREES && i % 5 == 1 && (local - 24.).abs() > 10. {
        return (
            side * (13.9 + (distance - 13.).abs() * 0.43),
            0.62 + h * 0.14,
        );
    }
    let meadow = matches!(n,9..=12|20..=21);
    let margin = if meadow { 42. } else { 38. };
    let width = if meadow { 38. } else { 39. };
    (
        side * (margin + (distance * 0.81 + i as f32 * 3.47) % width),
        h * if meadow { 0.37 } else { 0.75 },
    )
}

fn pool(m: &mut Mesh, light: Vec3, radius: f32, power: f32, shade: f32) {
    for row in 1..ROWS - 1 {
        let start = row * COLS;
        if (light.z - m.vertices[start].p[2]).abs() > radius {
            continue;
        }
        for v in &mut m.vertices[start..start + COLS] {
            if v.uv[0].abs() < road::RAIL {
                continue;
            }
            let delta = Vec3::from(v.p) - light;
            let fall = (1. - (delta.x * delta.x + delta.z * delta.z) / (radius * radius))
                .max(0.)
                .powi(2);
            let add = v.rgb[1] - v.rgb[0] + power * fall;
            v.rgb[0] *= 1. - shade * fall;
            v.rgb[1] = v.rgb[0] + add;
        }
    }
}

fn bulb(post: Vec3, side: f32) -> Vec3 {
    post + Vec3::Y * (5.25 - 0.56) - Vec3::X * side * 1.11
}
fn lantern_base(start: f32, side: f32) -> Vec3 {
    point(start + 11., side * 14.1)
}
/// Nearest possible lamp per verge. Its influence is zero at the tile seam.
pub fn roadside_bulb(station: f32, side: f32) -> Option<Vec3> {
    let id = ((station - 11.) / super::SIZE as f32).round() as i32;
    plot(id, side).then(|| bulb(lantern_base((id * super::SIZE) as f32, side), side))
}

fn lantern(m: &mut Mesh, p: Vec3, side: f32) {
    let y = Vec3::Y;
    let x = -side * Vec3::X;
    let z = Vec3::Z;
    let post = p + y * 5.25;
    beam(m, p - y * 0.38, post, 0.18, 0.18, DARK, 11.);
    beam(m, p - y * 0.35, p + y * 0.7, 0.29, 0.29, INK, 11.);
    beam(m, post - x * 0.29, post + x * 1.35, 0.15, 0.14, DARK, 11.);
    beam(m, post - y * 0.91, post + x * 0.84, 0.105, 0.105, INK, 11.);
    beam(
        m,
        post - x * 0.29 + y * 0.11,
        post + x * 1.35 + y * 0.11,
        0.16,
        0.09,
        SNOW,
        POWDER,
    );
    let lamp = bulb(p, side);
    beam(m, lamp, lamp + y * 0.55, 0.07, 0.07, INK, 11.);
    block(m, lamp, x * 0.165, z * 0.165, 0.4, [1., 0.46, 0.165], BULB);
    for sign in [-1., 1.] {
        block(
            m,
            lamp + y * (0.229 * sign),
            x * 0.231,
            z * 0.231,
            0.068,
            INK,
            11.,
        );
        for s in [-1., 1.] {
            let at = lamp + x * (sign * 0.165) + z * (s * 0.165);
            beam(m, at - y * 0.2, at + y * 0.2, 0.034, 0.034, INK, 11.);
        }
    }
    pool(m, p + x * 1.25, 8., 0.65, 0.);
}

pub(super) fn populate(m: &mut Mesh, id: i32, start: f32) -> [Option<Vec3>; 2] {
    let mut chimneys = [None; 2];
    for (index, side) in [-1., 1.].into_iter().enumerate() {
        if !plot(id, side) {
            continue;
        }
        let seed = (id as u32)
            .wrapping_mul(18791)
            .wrapping_add(if side > 0. { 334 } else { 739 });
        let variant = seed % 5;
        let s = start + 20. + (seed % 9) as f32;
        let side_dist = 22.2 + variant as f32 * 1.45;
        let mut origin = point(s, side * side_dist);
        origin.y = road::height(s, side * (side_dist - 4.)) + 0.29;
        let front = Vec3::new(
            -side,
            0.,
            if id % 4 == 0 {
                -0.21
            } else {
                0.32 + 0.12 * variant as f32
            },
        )
        .normalize();
        let width = 4.75 + 0.32 * variant as f32;
        let wall = 5.65 + 0.26 * (seed % 3) as f32;
        let chimney = Building {
            origin,
            front,
            across: Vec3::Y.cross(front),
            width,
            wall,
            depth: 4.34 + 0.21 * (seed % 4) as f32,
            top: wall + 2.55 + 0.28 * (seed % 5) as f32,
            tone: seed % 71,
            wood: [
                [0.24, 0.111, 0.051],
                [0.141, 0.06, 0.027],
                [0.32, 0.152, 0.061],
            ][seed as usize % 3],
        }
        .draw(m);
        chimneys[index] = Some(chimney);
        pool(m, origin, 11., 0., 0.67);
        pool(m, origin + front * 6., 8.3, 0.42, 0.1);
        let post = lantern_base(start, side);
        lantern(m, post, side);
        // Low split rail fence set back from the metal road barrier.
        for group in [0., 24.] {
            let mut last = None;
            for k in 0..=4 {
                let p = point(start + group + 2. + k as f32 * 4.45, side * 15.65);
                beam(
                    m,
                    p - Vec3::Y * 0.27,
                    p + Vec3::Y * 1.15,
                    0.154,
                    0.16,
                    DARK,
                    11.,
                );
                if let Some(q) = last {
                    for (height, h, mat, color) in [
                        (0.51, 0.13, 11., DARK),
                        (0.96, 0.13, 11., DARK),
                        (1.057, 0.076, POWDER, SNOW),
                    ] {
                        beam(
                            m,
                            q + Vec3::Y * height,
                            p + Vec3::Y * height,
                            0.105,
                            h,
                            color,
                            mat,
                        );
                    }
                }
                last = Some(p);
            }
        }
    }
    chimneys
}
