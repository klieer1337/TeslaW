//! Model 3 LHD. The blade lengths and the driver's 5–10 mm park gap
//! come from Tesla's service literature. Pivot locations and crank shapes
//! are fitted to the supplied mesh. Dimensions in metres, angles in radians.
use super::{Mesh, Vec3};
use glam::Vec2;
use std::sync::LazyLock;

pub const SWEEPS: [[f32; 4]; 2] = [[-0.663, 0.086, 0., 1.55], [-0.163, -0.092, 0., 1.32]];
const LENGTH: [f32; 2] = [0.650, 0.475];
const N: usize = 24;
pub struct Tracks {
    pub radii: [f32; 4],
    pub rest: [[f32; 4]; N + 1],
    centers: [[Vec2; N + 1]; 2],
}
pub static TRACKS: LazyLock<Tracks> = LazyLock::new(Tracks::fit);

// Centreline height and transverse curvature at 10 cm steps on the Model 3.
// The glass is shallower where the roof begins.
pub const PROFILE: [[f32; 4]; 12] = [
    [0.9305, 0.136, 0., 0.],
    [0.9599, 0.137, 0., 0.],
    [1.0012, 0.172, 0., 0.],
    [1.0468, 0.183, 0., 0.],
    [1.0918, 0.177, 0., 0.],
    [1.1358, 0.164, 0., 0.],
    [1.1784, 0.151, 0., 0.],
    [1.2183, 0.141, 0., 0.],
    [1.2549, 0.13, 0., 0.],
    [1.2882, 0.125, 0., 0.],
    [1.3187, 0.116, 0., 0.],
    [1.3432, 0.103, 0., 0.],
];

// Flatten the windshield in its inclined plane, preserving its curved
// front edge. The passenger blade climbs towards the outer corner.
fn pivot(id: usize) -> Vec2 {
    Vec2::new(SWEEPS[id][0], SWEEPS[id][1])
}
fn sill(x: f32) -> f32 {
    1.08 * (-0.0134 + x * x * (0.300 + 0.14 * x * x))
}
fn near_edge(x: f32) -> f32 {
    sill(x) + 1.08 * 0.0075
}

fn contact(id: usize, end: f32, t: f32) -> Vec2 {
    let (x, h) = if id == 0 {
        let x = -0.385 + (end + 0.385) * t;
        (x, near_edge(x))
    } else {
        let x = 0.282 + (0.708 - 0.282) * t;
        (x, near_edge(0.282) * (1. - t) + end * t)
    };
    Vec2::new(x, h) - pivot(id)
}

// Keep this projection consistent with windshield.wgsl::pane_point.
fn surface(p: Vec2) -> Vec3 {
    let t = (p.y * (10. / 1.08)).clamp(0., 10.9999);
    let i = t as usize;
    let h = |j: usize| PROFILE[j][0] - PROFILE[j][1] * p.x * p.x;
    let y = h(i) + (h(i + 1) - h(i)) * t.fract() + p.y.min(0.) * 0.24;
    Vec3::new(p.x, y, p.y / 1.08 - 1.25)
}
fn arc_length(id: usize, points: &[Vec2]) -> f32 {
    points
        .windows(2)
        .map(|p| surface(pivot(id) + p[0]).distance(surface(pivot(id) + p[1])))
        .sum()
}
impl Tracks {
    fn fit() -> Self {
        let mut out = Self {
            radii: [0.; 4],
            rest: [[0.; 4]; N + 1],
            centers: [[Vec2::ZERO; N + 1]; 2],
        };
        for (id, length) in LENGTH.into_iter().enumerate() {
            // Solve for arc length on the curved glass, not projected width.
            let (mut lo, mut hi) = (0.16, 0.34);
            for _ in 0..22 {
                let end = (lo + hi) * 0.5;
                let start = contact(id, end, 0.).length();
                let stop = contact(id, end, 1.).length();
                // Resample by radius so the fragment shader can find the
                // exact same segment with one lookup and no root search.
                for j in 0..=N {
                    let r = start + (stop - start) * j as f32 / N as f32;
                    let (mut left, mut right) = (0., 1.);
                    for _ in 0..20 {
                        let mid = (left + right) * 0.5;
                        if contact(id, end, mid).length() < r {
                            left = mid;
                        } else {
                            right = mid;
                        }
                    }
                    let p = contact(id, end, (left + right) * 0.5);
                    out.centers[id][j] = p;
                }
                out.radii[2 * id..2 * id + 2].copy_from_slice(&[start, stop]);
                if arc_length(id, &out.centers[id]) < length {
                    lo = end;
                } else {
                    hi = end;
                }
            }
            // The compliant beam follows the sill when parked and relaxes
            // to a nearly straight chord in the upper, flatter glass.
            let pts = &out.centers[id];
            let line = (pts[N] - pts[0]).normalize();
            let offset = pts[0].dot(line.perp());
            for (j, p) in pts.iter().enumerate() {
                let along = (p.length_squared() - offset * offset).max(0.).sqrt();
                let top = line * along + line.perp() * offset;
                let start = p.to_angle();
                let span = SWEEPS[id][3] + top.to_angle() - start;
                out.rest[j][2 * id..2 * id + 2].copy_from_slice(&[start, span]);
            }
        }
        out
    }
}
const RUBBER: [f32; 3] = [0.007, 0.009, 0.011];
const SATIN: [f32; 3] = [0.019, 0.023, 0.029];
const EDGE: [f32; 3] = [0.046, 0.052, 0.059];
type Section = (Vec3, f32, f32);
fn at(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

// A loft with continuous cross-sections. All offsets are in the rest
// frame and rotate around the motor shaft, including the bent elbow.
fn loft(m: &mut Mesh, path: &[Section], tint: [f32; 3]) {
    let side = |j: usize| {
        let (p, w, h) = path[j];
        let d = path[(j + 1).min(path.len() - 1)].0 - path[j.saturating_sub(1)].0;
        let z = Vec3::new(-d.z, 0., d.x).normalize() * (w * 0.5);
        let y = Vec3::Y * (h * 0.5);
        [p - y - z, p + y - z, p + y + z, p - y + z]
    };
    let mut a = side(0);
    m.quad(a, tint, 23., [[0.; 2]; 4]);
    for j in 1..path.len() {
        let b = side(j);
        for k in 0..4 {
            let l = (k + 1) % 4;
            m.quad([a[k], b[k], b[l], a[l]], tint, 23., [[0.; 2]; 4]);
        }
        a = b;
    }
    a.reverse();
    m.quad(a, tint, 23., [[0.; 2]; 4]);
}
fn beam(m: &mut Mesh, id: usize) {
    let pts = &TRACKS.centers[id];
    let section = |t: f32, delta: f32, height: f32, w: f32, h: f32| {
        let s = t * N as f32;
        let j = (s as usize).min(N - 1);
        let tangent = (pts[j + 1] - pts[j]).normalize();
        let p = pts[j].lerp(pts[j + 1], s - j as f32) + tangent.perp() * delta;
        (at(p, height), w, h)
    };
    // Rubber lip, spring carrier and low aerodynamic spoiler with narrow caps.
    for (offset, level, width, height, color) in [
        (0., 0.0026, 0.0024, 0.006, RUBBER),
        (0., 0.0069, 0.0135, 0.0038, SATIN),
        (0.002, 0.0105, 0.006, 0.0045, RUBBER),
        (0.0034, 0.0126, 0.0022, 0.0015, EDGE),
    ] {
        let rows: [Section; N + 1] = std::array::from_fn(|j| {
            let t = j as f32 / N as f32;
            let scale = 1. - 0.17 * (2. * t - 1.).abs();
            section(t, offset, level, width * scale, height)
        });
        loft(m, &rows, color);
    }
    for (edge, sign) in [(0., 1.), (1., -1.)] {
        let end = |s: f32, w, h| section(edge + sign * s / LENGTH[id], 0., 0.0075, w, h);
        loft(
            m,
            &[
                end(0., 0.010, 0.007),
                end(0.003, 0.0145, 0.011),
                end(0.019, 0.0145, 0.011),
                end(0.021, 0.013, 0.009),
            ],
            SATIN,
        );
    }
    let adapter = |s: f32, d, y, w, h| section(0.5 + s / LENGTH[id], d, y, w, h);
    loft(
        m,
        &[
            adapter(-0.035, 0., 0.013, 0.014, 0.010),
            adapter(-0.026, 0., 0.016, 0.018, 0.017),
            adapter(0.021, 0., 0.016, 0.018, 0.017),
            adapter(0.031, 0., 0.014, 0.015, 0.012),
            adapter(0.037, 0., 0.011, 0.013, 0.006),
        ],
        RUBBER,
    );
    loft(
        m,
        &[
            adapter(-0.017, 0., 0.025, 0.007, 0.002),
            adapter(-0.010, 0., 0.025, 0.007, 0.002),
        ],
        EDGE,
    );
    // Washer nozzle beside the snap-on connector.
    loft(
        m,
        &[
            adapter(-0.018, 0.011, 0.016, 0.005, 0.007),
            adapter(0.024, 0.011, 0.016, 0.005, 0.007),
        ],
        SATIN,
    );
}

fn arm(m: &mut Mesh, id: usize) {
    // At rest the shafts and wide parts of the cranks are underneath
    // the bonnet. The passenger elbow rises steeply to its angled blade.
    let p = |x, h, y, w, d| (Vec3::new(x, y, h), w, d);
    let joint = if id == 0 {
        loft(
            m,
            &[
                p(0., 0., -0.012, 0.030, 0.018),
                p(0.042, -0.002, -0.005, 0.029, 0.015),
                p(0.123, -0.024, 0.006, 0.024, 0.011),
                p(0.163, -0.053, 0.012, 0.026, 0.013),
            ],
            SATIN,
        );
        (0.163, -0.053, 0.405, -0.107)
    } else {
        loft(
            m,
            &[
                p(0., 0., -0.012, 0.030, 0.018),
                p(0.043, 0.002, -0.005, 0.029, 0.015),
                p(0.138, 0.010, 0.006, 0.024, 0.012),
                p(0.192, 0.028, 0.012, 0.026, 0.013),
            ],
            SATIN,
        );
        (0.192, 0.028, 0.414, 0.052)
    };
    let (a, b, c, d) = joint;
    loft(
        m,
        &[
            p(a, b, 0.012, 0.027, 0.014),
            p(a + 0.009, b, 0.013, 0.026, 0.014),
            p(c - 0.048, d, 0.014, 0.014, 0.010),
            p(c, d, 0.014, 0.012, 0.009),
        ],
        SATIN,
    );
    let mount = TRACKS.centers[id][N / 2];
    let shoe = |x, z, y, w| (at(mount + Vec2::new(x, z), y), w, 0.006);
    let mut stalk = vec![p(c, d, 0.014, 0.011, 0.006)];
    if id == 1 {
        stalk.push(p(0.479, 0.085, 0.016, 0.010, 0.006));
        stalk.push(p(0.569, 0.151, 0.018, 0.010, 0.006));
    }
    stalk.extend([
        shoe(-0.079, -0.028, 0.018, 0.009),
        shoe(-0.046, -0.021, 0.019, 0.010),
        shoe(-0.032, -0.007, 0.020, 0.014),
        shoe(-0.023, 0., 0.020, 0.015),
    ]);
    loft(m, &stalk, SATIN);
    // Hose and two retaining clips on the longer return bend.
    if id == 1 {
        let hose: Vec<_> = stalk
            .iter()
            .map(|(v, _, _)| (*v + Vec3::new(0., -0.003, 0.005), 0.004, 0.004))
            .collect();
        loft(m, &hose, RUBBER);
        for i in [1, 2] {
            let u = stalk[i].0;
            let unit = (stalk[i + 1].0 - stalk[i - 1].0).normalize();
            loft(
                m,
                &[
                    (u - unit * 0.003, 0.014, 0.009),
                    (u + unit * 0.003, 0.014, 0.009),
                ],
                EDGE,
            );
        }
    }
}
pub fn wiper_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    for id in 0..2 {
        let start = mesh.vertices.len();
        beam(&mut mesh, id);
        arm(&mut mesh, id);
        for v in &mut mesh.vertices[start..] {
            v.props = [0.58, 0.14, 23., id as f32];
        }
    }
    mesh
}

// Recess below the rear edge of the bonnet. The GLB has no scuttle
// underneath the painted lip, so supply a seal and moulded return.
pub fn scuttle(m: &mut Mesh) {
    let pt = |i: usize, d: f32, h: f32| {
        let x = 0.709 * (i as f32 / 32. - 1.);
        Vec3::new(x, 0.9273 - 0.037 * x * x + h, -1.25 + sill(x) / 1.08 + d)
    };
    for (a, b, color) in [
        ((-0.073, -0.032), (-0.027, -0.026), RUBBER),
        ((-0.027, -0.026), (-0.006, -0.005), SATIN),
        ((-0.006, -0.005), (0.001, 0.002), RUBBER),
        ((0.001, 0.002), (0.004, -0.001), SATIN),
        ((0.004, -0.001), (0.026, -0.009), RUBBER),
    ] {
        for j in 0..64 {
            m.quad(
                [
                    pt(j, a.0, a.1),
                    pt(j, b.0, b.1),
                    pt(j + 1, b.0, b.1),
                    pt(j + 1, a.0, a.1),
                ],
                color,
                0.,
                [[0.; 2]; 4],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_lengths_and_park_line() {
        for (i, p) in TRACKS.centers.iter().enumerate() {
            assert!((arc_length(i, p) - LENGTH[i]).abs() < 0.00005);
            assert!(p.windows(2).all(|a| a[1].length() > a[0].length()));
        }
        for &p in &TRACKS.centers[0] {
            let q = p + pivot(0);
            let z = q.y / 1.08 - 1.25;
            // Measured front glass boundary of the source GLB at this x.
            let knots = [
                (0., -1.2634),
                (0.1249, -1.2590),
                (0.233, -1.2479),
                (0.313, -1.2333),
                (0.3761, -1.2172),
                (0.4362, -1.2001),
            ];
            let w = knots.windows(2).find(|a| q.x.abs() <= a[1].0).unwrap();
            let gap = z - (w[0].1 + (w[1].1 - w[0].1) * (q.x.abs() - w[0].0) / (w[1].0 - w[0].0));
            assert!((0.005..=0.010).contains(&gap), "clearance {gap} at {}", q.x);
        }
    }
    #[test]
    fn sweeps_fit_and_blades_do_not_cross() {
        let m = wiper_mesh();
        assert!(m.vertices.len() < 5000);
        assert!(m.vertices.iter().all(|v| Vec3::from(v.n).is_normalized()));
        for step in 0..=120 {
            let phase = step as f32 / 120.;
            let point = |id: usize, p: Vec2| {
                let [a, b] = [TRACKS.radii[2 * id], TRACKS.radii[2 * id + 1]];
                let k = (((p.length() - a) / (b - a) * N as f32).round() as usize).min(N);
                let angle = phase * TRACKS.rest[k][2 * id + 1];
                pivot(id) + Vec2::from_angle(angle).rotate(p)
            };
            for &p in &TRACKS.centers[0] {
                let p = point(0, p);
                assert!(p.x.abs() < 0.65 && p.y < 1.09);
                for pair in TRACKS.centers[1].windows(2) {
                    let a = point(1, pair[0]);
                    assert!(a.x.abs() < 0.72 && a.y < 1.08);
                    let d = point(1, pair[1]) - a;
                    let delta = p - a;
                    let dist =
                        (delta - d * (delta.dot(d) / d.length_squared()).clamp(0., 1.)).length();
                    assert!(dist > 0.015, "{step} {dist}");
                }
            }
        }
    }
}
