//! Split ring, articulated clasp and double-sided enamel fob. All dimensions
//! below are local millimetres measured from the mirror attachment.
use super::{Mesh, Vertex};
use glam::{Quat, Vec3, vec3};
use std::f32::consts::TAU;

const CHROME: f32 = 1.;
const ENAMEL: f32 = 2.;
const INLAY: f32 = 3.;
const CENTER: f32 = -102.;

struct Fob<'a> {
    mesh: &'a mut Mesh,
    turn: Quat,
}

impl Fob<'_> {
    fn face(&mut self, points: [Vec3; 4], normals: [Vec3; 4], material: f32) {
        let first = self.mesh.vertices.len() as u32;
        let dark = material == ENAMEL;
        for (p, n) in points.into_iter().zip(normals) {
            self.mesh.vertices.push(Vertex {
                p: (engine_core::HANGER + self.turn * p * 0.001).to_array(),
                n: (self.turn * n.normalize()).to_array(),
                rgb: if dark {
                    [0.009, 0.009, 0.01]
                } else {
                    [0.86, 0.89, 0.94]
                },
                props: if dark {
                    [0.26, 0.1, 0., 17.]
                } else {
                    [0.17, 0.96, 0., 17.]
                },
                uv: [-1., material],
            });
        }
        self.mesh
            .indices
            .extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }

    fn flat(&mut self, p: [Vec3; 4], mat: f32) {
        let n = (p[1] - p[0]).cross(p[3] - p[0]);
        if n.length_squared() > 1e-10 {
            self.face(p, [n; 4], mat);
        }
    }

    // Revolve the polished cross section. Duplicate normals at hard edges
    // and interpolate the normals along the small rolled lips.
    fn lathe(&mut self, cy: f32, profile: &[[f32; 4]], mat: f32) {
        let radial = |i: f32| {
            let (s, c) = (i * TAU / 80.).sin_cos();
            vec3(c, s, 0.)
        };
        for section in profile.windows(2) {
            let [r0, z0, x0, y0] = section[0];
            let [r1, z1, x1, y1] = section[1];
            let o = Vec3::Y * cy;
            for i in 0..80 {
                let a = radial(i as f32);
                let b = radial((i + 1) as f32);
                let z = Vec3::Z;
                self.face(
                    [
                        o + a * r0 + z * z0,
                        o + b * r0 + z * z0,
                        o + b * r1 + z * z1,
                        o + a * r1 + z * z1,
                    ],
                    [
                        a * x0 + z * y0,
                        b * x0 + z * y0,
                        b * x1 + z * y1,
                        a * x1 + z * y1,
                    ],
                    mat,
                );
            }
        }
    }

    fn link(&mut self, x: f32, y: f32, z: f32, w: f32, h: f32, d: f32) {
        let center = vec3(x, y, z);
        let bevel = 0.46_f32.min(d * 0.23);
        let point = |i: usize, level: f32, cut: f32| {
            let a = i / 5;
            let (s, c) = ((a as f32 + (i % 5) as f32 / 4.) * TAU * 0.25).sin_cos();
            let sx = if a == 0 || a == 3 { 1. } else { -1. };
            let sy = if a < 2 { 1. } else { -1. };
            center
                + vec3(
                    sx * (w * 0.5 - 0.8) + (0.8 - cut) * c,
                    sy * (h * 0.5 - 0.8) + (0.8 - cut) * s,
                    level,
                )
        };
        let t = d * 0.5;
        let profile = [(-t, bevel), (-t + bevel, 0.), (t - bevel, 0.), (t, bevel)];
        for i in 0..20 {
            let j = (i + 1) % 20;
            for pair in profile.windows(2) {
                let (l, a) = pair[0];
                let (u, b) = pair[1];
                self.flat(
                    [
                        point(i, l, a),
                        point(j, l, a),
                        point(j, u, b),
                        point(i, u, b),
                    ],
                    CHROME,
                );
            }
            for sign in [-1., 1.] {
                let origin = center + Vec3::Z * (sign * t);
                self.face(
                    [
                        point(i, sign * t, bevel),
                        point(j, sign * t, bevel),
                        origin,
                        origin,
                    ],
                    [Vec3::Z * sign; 4],
                    CHROME,
                );
            }
        }
    }

    // Raised curved emblem, built in strips so the tip stays sharp.
    fn crest(&mut self, side: f32, marks: &[[f32; 3]]) {
        let at = |q: [f32; 3], row: usize, z: f32| vec3(q[0] * side, CENTER + q[row], z);
        for pair in marks.windows(2) {
            let a = pair[0];
            let b = pair[1];
            self.flat(
                [
                    at(a, 2, 2.95),
                    at(b, 2, 2.95),
                    at(b, 1, 2.95),
                    at(a, 1, 2.95),
                ],
                INLAY,
            );
            for k in [1, 2] {
                self.flat(
                    [
                        at(a, k, 2.42),
                        at(b, k, 2.42),
                        at(b, k, 2.95),
                        at(a, k, 2.95),
                    ],
                    CHROME,
                );
            }
        }
        if let Some(q) = marks.last() {
            self.flat(
                [
                    at(*q, 1, 2.42),
                    at(*q, 2, 2.42),
                    at(*q, 2, 2.95),
                    at(*q, 1, 2.95),
                ],
                CHROME,
            );
        }
    }
}

pub(super) fn keychain(mesh: &mut Mesh) {
    let mut f = Fob {
        mesh,
        turn: Quat::from_rotation_y(-0.74),
    };
    // Two turns of flat polished wire with a dark line at the split.
    f.link(0., -2., 0., 5.6, 8.2, 5.1);
    f.lathe(
        -23.,
        &[
            [18.5, -1.7, 0., -1.],
            [20.7, -1.7, 0., -1.],
            [21.4, -1.1, 1., -0.4],
            [21.4, -0.23, 1., 0.],
            [21.1, 0., 1., 0.],
            [21.4, 0.25, 1., 0.],
            [21.4, 1.1, 1., 0.],
            [20.7, 1.8, 0., 1.],
            [18.2, 1.8, 0., 1.],
            [17.6, 1.2, -1., 0.],
            [17.6, -1.2, -1., 0.],
            [18.5, -1.7, 0., -1.],
        ],
        CHROME,
    );
    // Folded strap passes through the ring. H-link has real openings.
    f.link(0., -46.9, 0., 10.4, 15.4, 5.1);
    for side in [-1., 1.] {
        f.link(8.05 * side, -60.6, 0., 3.15, 23.2, 5.2);
    }
    for y in [-53., -69.] {
        f.link(0., y, 0., 16.8, 3., 3.45);
    }
    f.link(0., -60.6, 0., 15., 6.3, 5.2);
    f.link(0., -74.4, 0., 10.8, 14.4, 4.65);

    f.lathe(
        CENTER,
        &[
            [23.65, -2.62, 0., -1.],
            [24.82, -2.62, 0., -1.],
            [25.5, -1.92, 1., 0.],
            [25.5, 1.92, 1., 0.],
            [25.2, 2.45, 0.65, 0.85],
            [24.82, 2.7, 0., 1.],
            [23.75, 2.7, 0., 1.],
            [23.43, 2.3, -1., 0.],
            [23.43, -2.3, -1., 0.],
            [23.65, -2.62, 0., -1.],
        ],
        CHROME,
    );
    f.lathe(
        CENTER,
        &[
            [0., -2.45, 0., -1.],
            [23.6, -2.45, 0., -1.],
            [23.6, 2.45, 0., 1.],
            [18., 2.52, 0.064, 1.],
            [0., 2.58, 0., 1.],
        ],
        ENAMEL,
    );
    for side in [-1., 1.] {
        let arc: [_; 17] = std::array::from_fn(|i| {
            let x = i as f32 * 1.075;
            let y = 16.95 - 0.0118 * x * x;
            [x, y, y - 1.95]
        });
        f.crest(side, &arc);
        f.crest(
            side,
            &[
                [0., 8.55, -18.5],
                [0.35, 8.95, -18.35],
                [3.75, 13.55, 7.45],
                [5.2, 13.42, 7.62],
                [8., 13.02, 7.51],
                [10.45, 12.55, 7.08],
                [11.4, 12.36, 6.42],
                [11.74, 12.29, 5.32],
                [13.2, 11.89, 6.19],
                [15.1, 11.27, 8.25],
                [16.65, 10.58, 10.39],
            ],
        );
    }
}
