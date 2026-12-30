//! Shared local-space geometry. One unit in Y is one full tree height.
//! Instance height, girth, orientation, bend, and snow tint are applied on the GPU.
use crate::{Mesh, Vertex};
use glam::Vec3;
use std::f32::consts::TAU;

const BARK: f32 = 14.;
const BOUGH: f32 = 15.;

fn vertex(p: Vec3, n: Vec3, uv: [f32; 2], kind: f32, light: f32) -> Vertex {
    Vertex {
        p: p.into(),
        n: n.normalize().into(),
        uv,
        rgb: [light; 3],
        props: [0.78, 0., kind, 0.],
    }
}

fn span(mesh: &mut Mesh, base: u32, width: u32) {
    let b = base + width;
    mesh.indices.extend([base, b, b + 1, base, b + 1, base + 1]);
}

/// A tapered, leaning trunk with a wider foot and fluted bark.
fn trunk(mesh: &mut Mesh) {
    const SIDES: u32 = 11;
    for (j, (height, radius)) in [
        (0., 0.018),
        (0.08, 0.011),
        (0.28, 0.008),
        (0.62, 0.005),
        (0.88, 0.0025),
        (1., 0.0007),
    ]
    .into_iter()
    .enumerate()
    {
        for k in 0..=SIDES {
            let u = k as f32 / SIDES as f32;
            let (s, c) = (u * TAU).sin_cos();
            let n = Vec3::new(c, 0., s);
            let p = Vec3::Y * height + n * radius * (1. + 0.10 * (u * TAU * 4.).sin());
            let idx = mesh.vertices.len() as u32;
            mesh.vertices
                .push(vertex(p, n, [u, height * 7.], BARK, 0.5 + height * 0.5));
            if j > 0 && k < SIDES {
                span(mesh, idx - SIDES - 1, SIDES + 1);
            }
        }
    }
}

/// Fold each lateral shoot along its spine. The tip curls up and the sides
/// droop, so branches keep their volume from above, below, and edge-on.
fn bough(
    mesh: &mut Mesh,
    origin: Vec3,
    out: Vec3,
    length: f32,
    breadth: f32,
    droop: f32,
    style: (f32, f32),
) {
    let (torsion, tint) = style;
    let side = out.cross(Vec3::Y);
    let start = mesh.vertices.len() as u32;
    for (row, (u, bend)) in [(0., 0.), (0.39, -0.22), (0.76, -0.38), (1., -0.31)]
        .into_iter()
        .enumerate()
    {
        let center = origin
            + length
                * (out * u + Vec3::Y * (bend * droop + u * 0.10) + side * (u * u * torsion * 0.38));
        for (k, v) in [-1_f32, 0., 1.].into_iter().enumerate() {
            let sag = 0.56 + 0.12 * (u * 4_f32).sin();
            let p = center + breadth * (v * side + Vec3::Y * (v * torsion - v.abs() * sag));
            let n = (Vec3::Y + side * (v * sag - torsion) + out * (0.5 * droop - 0.6 * u * u))
                .normalize();
            mesh.vertices.push(vertex(
                p,
                n,
                [u, 0.5 + 0.5 * v],
                BOUGH,
                tint * (0.50 + u * 0.5) * (1. - v.abs() * 0.16),
            ));
            if k < 2 && row < 3 {
                span(mesh, start + row as u32 * 3 + k as u32, 3);
            }
        }
    }
}

pub fn spruce_mesh() -> Mesh {
    let mut mesh = Mesh::default();
    trunk(&mut mesh);
    let mut seed = 0x9aca_1c32u32;
    let mut rand = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 8) as f32 / 16777216.
    };
    for ring in 0..21 {
        let t = ring as f32 / 21.;
        let root = 0.167 + t * 0.845;
        let size = (1. - t).powf(0.70) * (0.73 + 0.27 * (t * 12.).min(1.));
        let arms = if ring < 15 { 8 } else { 6 };
        for j in 0..arms {
            let angle = ring as f32 * 2.39996 + TAU * (j as f32 + 0.35 * rand()) / arms as f32;
            let out = Vec3::new(angle.cos(), 0., angle.sin());
            let length = size * (0.164 + rand() * 0.064);
            let h = root + (rand() - 0.5) * 0.043;
            let tint = (0.80 + 0.22 * rand()) * (0.68 + 0.35 * h);
            let droop = 0.87 + rand() * 0.57 - t * 0.67;
            bough(
                &mut mesh,
                Vec3::Y * h,
                out,
                length,
                length * (0.30 + rand() * 0.13),
                droop,
                ((rand() - 0.5) * 0.68, tint),
            );
            if ring < 16 {
                // Smaller upright lateral shoots break up the gaps between whorls.
                let side = out.cross(Vec3::Y) * if j % 2 == 0 { 1. } else { -1. };
                let start = Vec3::Y * h + (out * 0.33 - Vec3::Y * (0.18 * droop - 0.045)) * length;
                bough(
                    &mut mesh,
                    start,
                    (out + side * 0.64).normalize(),
                    length * 0.63,
                    length * 0.205,
                    droop * 0.51 - 0.19,
                    (rand() - 0.5, tint * 1.08),
                );
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canopy_has_real_depth_and_finite_faces() {
        let m = spruce_mesh();
        assert!((2500..4200).contains(&(m.indices.len() / 3)));
        for tri in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| Vec3::from(m.vertices[i as usize].p));
            assert!((b - a).cross(c - a).length() > 1e-10);
        }
        for axis in [Vec3::X, Vec3::Z, -Vec3::X, -Vec3::Z] {
            assert!(m.vertices.iter().any(|v| Vec3::from(v.p).dot(axis) > 0.144));
        }
        assert!(
            m.vertices
                .iter()
                .all(|v| Vec3::from(v.n).is_normalized() && v.uv.iter().all(|x| x.is_finite()))
        );
    }
}
