//! The cable crossing is part of one meadow tile. The vertex shader shares
//! the rope's sag curve with the grips in every pass, including the mirrors.
use super::{Mesh, UV, Vec3, beam, road};

const STEEL: [f32; 3] = [0.115, 0.154, 0.182];
const TRIM: [f32; 3] = [0.018, 0.023, 0.027];
const PAINT: [f32; 3] = [0.81, 0.042, 0.012];
const ICE: [f32; 3] = [0.77, 0.84, 0.95];
const FRAME: f32 = 19.;
const WINDOW: f32 = 20.;
const CABLE: f32 = 21.;

fn tower(m: &mut Mesh, origin: Vec3, x: f32, h: f32) {
    let up = Vec3::Y;
    let top = origin + Vec3::new(x, h, 0.);
    let base = road::point(-origin.z, x) - up * 1.6;
    beam(
        m,
        base,
        base + up * 2.35,
        1.95,
        1.84,
        [0.29, 0.31, 0.32],
        18.,
    );
    let shaft = top + up * 1.15;
    beam(m, base + up, shaft, 0.82, 0.82, STEEL, FRAME);
    beam(
        m,
        shaft - Vec3::Z * 3.1,
        shaft + Vec3::Z * 3.1,
        0.62,
        0.63,
        STEEL,
        FRAME,
    );
    beam(
        m,
        shaft - Vec3::Z * 3.1 + up * 0.39,
        shaft + Vec3::Z * 3.1 + up * 0.39,
        0.65,
        0.17,
        ICE,
        16.,
    );
    for sign in [-1., 1.] {
        let arm = Vec3::Z * sign * 2.65;
        let grip = top + arm;
        beam(
            m,
            shaft - up * 3.28,
            shaft + arm * 0.43,
            0.28,
            0.25,
            STEEL,
            FRAME,
        );
        beam(
            m,
            grip + up * 1.3,
            grip + up * 0.41,
            0.28,
            0.32,
            STEEL,
            FRAME,
        );
        beam(
            m,
            grip + up * 0.46 - Vec3::X * 1.8,
            grip + up * 0.46 + Vec3::X * 1.8,
            0.34,
            0.19,
            STEEL,
            FRAME,
        );
        for x in [-1.53, -0.51, 0.51, 1.53] {
            let at = grip + Vec3::X * x;
            beam(m, at + up * 0.54, at + up * 0.088, 0.44, 0.44, TRIM, FRAME);
        }
    }
}

fn cabin(m: &mut Mesh, grip: Vec3, route: f32) {
    let first = m.vertices.len();
    let up = Vec3::Y;
    let roof = grip - up * 1.35;
    let hinge = grip - Vec3::Z * 0.32 * route.signum() - up * 0.62;
    beam(
        m,
        grip + Vec3::X * 0.38,
        grip - Vec3::X * 0.38,
        0.20,
        0.16,
        STEEL,
        FRAME,
    );
    beam(m, grip, hinge, 0.125, 0.14, TRIM, FRAME);
    beam(m, hinge, roof, 0.14, 0.16, STEEL, FRAME);
    // Eight chamfered sides, a tapered sill and a snow lip over the panes.
    let rim = |h: f32, r: f32| {
        [
            [-0.88, 1.18],
            [0.88, 1.18],
            [1.23, 0.82],
            [1.23, -0.82],
            [0.88, -1.18],
            [-0.88, -1.18],
            [-1.23, -0.82],
            [-1.23, 0.82],
        ]
        .map(|[x, z]| roof + Vec3::new(x * r, h, z * r))
    };
    let mut ring = rim(0., 0.94);
    m.quad([ring[0], ring[1], ring[4], ring[5]], ICE, FRAME, UV);
    for (h, r, color, kind) in [
        (-0.12, 1.04, ICE, FRAME),
        (-0.25, 1.04, PAINT, FRAME),
        (-0.32, 0.98, TRIM, FRAME),
        (-1.48, 1., [0.045, 0.082, 0.108], WINDOW),
        (-1.61, 1., ICE, FRAME),
        (-2.28, 0.88, PAINT, FRAME),
        (-2.42, 0.81, TRIM, FRAME),
    ] {
        let next = rim(h, r);
        for j in 0..8 {
            let k = (j + 1) % 8;
            m.quad([ring[j], ring[k], next[k], next[j]], color, kind, UV);
        }
        ring = next;
    }
    for (r, color) in [(ring, TRIM), (rim(0., 0.94), ICE)] {
        for j in [1, 5] {
            m.quad([r[j], r[j + 1], r[j + 2], r[(j + 3) % 8]], color, FRAME, UV);
        }
    }
    m.quad([ring[0], ring[1], ring[4], ring[5]], TRIM, FRAME, UV);
    for vertex in &mut m.vertices[first..] {
        vertex.props[3] = route;
    }
}

pub(super) fn populate(m: &mut Mesh, start: f32) {
    let pivot = road::point(start + 24., 0.) + Vec3::Y * 17.;
    for sign in [-1., 1.] {
        tower(m, pivot, 32. * sign, 2.8 + 3.36 * sign);
        tower(
            m,
            pivot,
            96. * sign,
            2.8 + 3.36 * sign + 64. * (0.255 + 0.095 * sign),
        );
        let axis = pivot + Vec3::Z * sign * 2.65;
        for i in -57..57 {
            let p = axis + Vec3::X * (i as f32 * 4.);
            let first = m.vertices.len();
            // The curve is evaluated at 4 m intervals (at most 11 mm chord error).
            for offset in [Vec3::Z * 0.041, Vec3::Y * 0.041] {
                let q = p + 4. * Vec3::X;
                m.quad(
                    [p - offset, p + offset, q + offset, q - offset],
                    TRIM,
                    CABLE,
                    UV,
                );
            }
            for vertex in &mut m.vertices[first..] {
                vertex.uv[0] = vertex.p[0] - axis.x;
            }
        }
        for i in 1..=6 {
            cabin(m, axis, sign * i as f32);
        }
    }
}
