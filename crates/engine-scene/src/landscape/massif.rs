//! A closed, angularly sampled mountain range at the sky distance. Each
//! sample is a point on a height field, not a silhouette or sky texture.
use super::{Mesh, Vec3, Vertex};
use glam::Vec2;
use std::f32::consts::TAU;

const RAYS: usize = 1792;
const ROWS: usize = 54;

/// Consecutive columns project to consecutive azimuths. Enclose the
/// viewport in a cone, including the corners on ultrawide displays.
pub fn massif_ranges(view: Vec3, aspect: f32, fov: f32) -> [std::ops::Range<u32>; 2] {
    let cone = (0.5 * fov.to_radians()).tan() * aspect.hypot(1.);
    let sine = cone / cone.hypot(1.);
    let horizontal = view.x.hypot(view.z);
    let stride = 6 * (ROWS - 1) as u32;
    let end = RAYS as u32 * stride;
    if horizontal <= sine {
        return [0..end, 0..0];
    }
    let scale = RAYS as f32 / TAU;
    let center = (view.x.atan2(-view.z) * scale).floor() as i32;
    let radius = ((sine / horizontal).asin() * scale).ceil() as i32 + 2;
    let start = (center - radius).rem_euclid(RAYS as i32) as u32 * stride;
    let stop = start + 2 * radius as u32 * stride;
    [start..stop.min(end), 0..stop.saturating_sub(end)]
}

fn lattice(x: i32, z: i32) -> f32 {
    let v = (x as u32).wrapping_mul(0x9e3779b9) ^ (z as u32).wrapping_mul(0x85ebca6b);
    let v = (v ^ (v >> 16)).wrapping_mul(0x7feb352d);
    let v = (v ^ (v >> 15)).wrapping_mul(0x846ca68b);
    ((v ^ (v >> 16)) >> 8) as f32 * (2. / 16777216.) - 1.
}

fn noise(p: Vec2) -> f32 {
    let i = p.floor().as_ivec2();
    let f = p - p.floor();
    let t = f * f * (Vec2::splat(3.) - 2. * f);
    let line = |z| lattice(i.x, z) * (1. - t.x) + lattice(i.x + 1, z) * t.x;
    line(i.y) * (1. - t.y) + line(i.y + 1) * t.y
}

// Broad folds, sharp arêtes and smaller ribs sloping down the same face.
// Distance is in metres. The second, taller chain is visible in the saddles.
fn terrain(dir: Vec2, r: f32, theta: f32) -> f32 {
    let p = dir * r;
    let warp = noise(p * 0.0016) * 92. + noise(p * 0.0048) * 30.;
    let ridge = 3320. + 270. * (theta * 5.).sin() + 180. * (theta * 11.).cos();
    let flank = 1760. + 305. * (theta * 4. + 0.65).sin();
    let crest = 911.
        + 306. * (theta * 7. - 0.45).cos()
        + 190. * (theta * 13. + 1.2).sin()
        + 123. * (theta * 23. - 1.05).cos();
    let main = crest - (r - ridge + warp).abs() * 0.92;
    let lower = 302. + 102. * (theta * 6. - 1.9).cos() + 107. * (theta * 11. + 2.4).sin()
        - (r - flank + warp).abs() * 0.53;
    let height = main.max(lower);
    let mut q = p * 0.0026 + Vec2::new(warp, -warp) * 0.0011;
    let mut rock = 0.;
    let mut strength = 195.;
    for _ in 0..5 {
        let rib = 0.41 - noise(q).abs();
        rock += strength * rib;
        q = Vec2::new(q.x * 1.72 - q.y * 1.12, q.x * 1.12 + q.y * 1.72) + Vec2::new(4.7, 2.1);
        strength *= 0.49;
    }
    let h = height + rock * (0.39 + 0.001 * height).clamp(0.25, 1.3);
    h.min((r - 820.) * 0.92) * 0.67
}

pub fn massif() -> Mesh {
    let mut mesh = Mesh {
        vertices: Vec::with_capacity(RAYS * ROWS),
        indices: Vec::with_capacity(RAYS * (ROWS - 1) * 6),
    };
    for i in 0..RAYS {
        let theta = i as f32 * TAU / RAYS as f32;
        let dir = Vec2::new(theta.sin(), -theta.cos());
        for j in 0..ROWS {
            let r = 715. + j as f32 * 62.;
            let h = terrain(dir, r, theta);
            let p = Vec3::new(dir.x * r, h, dir.y * r);
            mesh.vertices.push(Vertex {
                p: p.into(),
                n: Vec3::Y.into(),
                rgb: [1.; 3],
                props: [0.; 4],
                uv: [r, h],
            });
        }
    }
    let index = |i: usize, j: usize| i % RAYS * ROWS + j;
    for i in 0..RAYS {
        for j in 0..ROWS {
            let here = index(i, j);
            let sample = |i, j| Vec3::from(mesh.vertices[index(i, j)].p);
            let l = sample(i + RAYS - 1, j);
            let r = sample(i + 1, j);
            let a = sample(i, j.saturating_sub(1));
            let b = sample(i, (j + 1).min(ROWS - 1));
            let n = (r - l).cross(b - a).normalize();
            let pocket = (0.5 * (l.y + r.y) - mesh.vertices[here].p[1]) / (r - l).length();
            mesh.vertices[here].n = n.into();
            mesh.vertices[here].rgb = [(1. - 0.82 * pocket).clamp(0.48, 1.12); 3];
            if j + 1 < ROWS {
                let (u, v) = (here as u32, index(i + 1, j) as u32);
                if (i + j) % 2 == 0 {
                    mesh.indices.extend([u, v, v + 1, u, v + 1, u + 1]);
                } else {
                    mesh.indices.extend([u, v, u + 1, v, v + 1, u + 1]);
                }
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summit_culling_handles_wrap_and_vertical_look() {
        let all = (RAYS * (ROWS - 1) * 6) as u32;
        let forward = massif_ranges(Vec3::NEG_Z, 16. / 9., 52.);
        assert_eq!(forward[0].end, all);
        assert!(forward[1].end > 0 && forward[1].end < forward[0].start);
        let rear = massif_ranges(Vec3::Z, 2., 41.);
        assert!(rear[0].contains(&(all / 2)) && rear[1].is_empty());
        assert_eq!(massif_ranges(Vec3::Y, 1., 50.), [0..all, 0..0]);
    }
    #[test]
    fn closed_range_has_valid_normals_and_no_holes() {
        let m = massif();
        assert_eq!(m.indices.len(), RAYS * (ROWS - 1) * 6);
        for col in m.vertices.as_chunks::<ROWS>().0 {
            assert!(col[0].p[1] < 0.);
            assert!(col.iter().any(|v| v.p[1] > 150.));
            assert!(
                col.iter()
                    .all(|v| Vec3::from(v.n).is_normalized() && v.n[1] > 0.)
            );
        }
        let seam = &m.indices[(RAYS - 1) * (ROWS - 1) * 6..];
        assert!(seam.contains(&0) && seam.contains(&(ROWS as u32 - 1)));
    }
}
