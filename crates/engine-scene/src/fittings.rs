//! Player controls and independently movable front and rear bumper shells.
use super::{Mesh, visors::pad};
use glam::{Vec3, vec3};
use std::f32::consts::TAU;

pub const STALK: Vec3 = vec3(-0.45, 0.78, -0.632);

// Use a single shared seam for the body and cover. Cutting across the
// triangles keeps the boundary smooth even when the LOD uses long edges.
pub fn segment_bumpers(mesh: &mut Mesh) {
    let source = std::mem::take(&mut mesh.indices);
    mesh.indices.reserve(source.len() + 4096);
    let mut copies = vec![u32::MAX; mesh.vertices.len()];
    let verts = &mut mesh.vertices;
    for &tri in source.as_chunks::<3>().0 {
        let v = verts[tri[0] as usize];
        if v.props[3] != 0. || !matches!(v.props[2], 0. | 1. | 4. | 5.) {
            mesh.indices.extend(tri);
            continue;
        }
        let rear = v.p[2] > 0.;
        let (height, edge, bone) = if rear {
            (0.636, 1.97, 21.)
        } else {
            (0.588, 1.94, 20.)
        };
        let depth = tri.map(|index| {
            let [x, y, z] = verts[index as usize].p;
            let longitudinal = if rear { z } else { -z };
            (height - y).min(longitudinal + 0.13 * x.abs() - edge)
        });
        if depth.iter().all(|d| *d <= 0.) {
            mesh.indices.extend(tri);
            continue;
        }
        let moved = |index: u32, verts: &mut Vec<super::Vertex>, copies: &mut [u32]| {
            let target = &mut copies[index as usize];
            if *target == u32::MAX {
                let mut copy = verts[index as usize];
                copy.props[3] = bone;
                *target = verts.len() as u32;
                verts.push(copy);
            }
            *target
        };
        if depth.iter().all(|d| *d >= 0.) {
            mesh.indices
                .extend(tri.map(|index| moved(index, verts, &mut copies)));
            continue;
        }
        let mut polygons = [[0u32; 4]; 2];
        let mut lengths = [0; 2];
        let mut push = |side: usize, index| {
            polygons[side][lengths[side]] = index;
            lengths[side] += 1;
        };
        for a in 0..3 {
            let b = (a + 1) % 3;
            if depth[a] <= 0. {
                push(0, tri[a]);
            }
            if depth[a] >= 0. {
                push(1, moved(tri[a], verts, &mut copies));
            }
            if depth[a] * depth[b] >= 0. {
                continue;
            }
            // Use identical interpolation on both sides of each shared edge.
            let (i, j) = if tri[a] < tri[b] { (a, b) } else { (b, a) };
            let t = depth[i] / (depth[i] - depth[j]);
            let mut seam = verts[tri[i] as usize];
            let end = verts[tri[j] as usize];
            let blend = |a: [f32; 3], b: [f32; 3]| Vec3::from(a).lerp(b.into(), t);
            seam.p = blend(seam.p, end.p).into();
            seam.n = blend(seam.n, end.n).normalize_or(Vec3::from(seam.n)).into();
            seam.rgb = blend(seam.rgb, end.rgb).into();
            for k in 0..2 {
                seam.uv[k] += (end.uv[k] - seam.uv[k]) * t;
            }
            push(0, verts.len() as u32);
            verts.push(seam);
            seam.props[3] = bone;
            push(1, verts.len() as u32);
            verts.push(seam);
        }
        for (poly, n) in polygons.into_iter().zip(lengths) {
            for j in 2..n {
                mesh.indices.extend([poly[0], poly[j - 1], poly[j]]);
            }
        }
    }
}

fn bar(m: &mut Mesh, p: Vec3, size: Vec3, tint: [f32; 3], mark: f32) {
    let a = size * 0.5;
    for (x, y, z) in [
        (Vec3::X, Vec3::Y, Vec3::Z),
        (Vec3::Y, Vec3::Z, Vec3::X),
        (Vec3::Z, Vec3::X, Vec3::Y),
    ] {
        for sign in [-1., 1.] {
            let at = p + sign * z * a;
            let u = x * a;
            let v = y * a * sign;
            m.quad(
                [at - u - v, at + u - v, at + u + v, at - u + v],
                tint,
                0.,
                [[mark, 0.]; 4],
            );
        }
    }
}

pub(super) fn add(m: &mut Mesh) {
    let dark = [0.018, 0.021, 0.025];
    let edge = [0.16, 0.17, 0.18];
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        let start = m.vertices.len();
        let profile = [
            (0.052, 0.011),
            (0.14, 0.009),
            (0.145, 0.015),
            (0.175, 0.016),
            (0.177, 0.014),
            (0.183, 0.014),
            (0.185, 0.016),
            (0.222, 0.017),
            (0.228, 0.014),
            (0.231, 0.01),
            (0.231, 0.),
        ];
        let point = |u: f32, r: f32, k: usize| {
            let (sin, cos) = (TAU * k as f32 / 16.).sin_cos();
            STALK + vec3(u * s, 0.23 * u + sin * r, 0.17 * u + cos * r * 0.87)
        };
        for (j, pair) in profile.windows(2).enumerate() {
            let [(a, r), (b, t)] = [pair[0], pair[1]];
            for k in 0..16 {
                m.quad(
                    [
                        point(a, r, k),
                        point(a, r, k + 1),
                        point(b, t, k + 1),
                        point(b, t, k),
                    ],
                    if j == 4 { edge } else { dark },
                    8.,
                    [[-4., 0.]; 4],
                );
            }
        }
        // Raised backlit ticks on the face of each thumb switch.
        for j in 0..3 {
            let u = 0.194 + j as f32 * 0.008;
            bar(
                m,
                STALK + vec3(s * u, 0.23 * u, 0.17 * u + 0.0145),
                vec3(0.002, 0.005 + 0.002 * j as f32, 0.001),
                edge,
                -5.,
            );
        }
        for v in &mut m.vertices[start..] {
            v.props[3] = (18 + i) as f32;
        }
        // Unpainted impact cross member and mounting points under each cover.
        let mark = -7. - i as f32;
        let z = if i == 0 { -1.93 } else { 1.97 };
        bar(m, vec3(0., 0.383, z), vec3(1.40, 0.138, 0.093), dark, mark);
        for side in [-1., 1.] {
            bar(
                m,
                vec3(side * 0.505, 0.382, z * 0.976),
                vec3(0.14, 0.19, 0.195),
                edge,
                mark,
            );
        }
        // A recessed liner prevents looking straight through the chassis.
        let dir = z.signum();
        bar(
            m,
            vec3(0., 0.412, z - dir * 0.112),
            vec3(1.37, 0.44, 0.053),
            [0.009, 0.011, 0.014],
            mark,
        );
        for col in -7..=7 {
            let x = col as f32 * 0.085;
            bar(
                m,
                vec3(x, 0.423, z - dir * 0.078),
                vec3(0.008, 0.33, 0.018),
                [0.056, 0.061, 0.07],
                mark,
            );
        }
        for x in [-0.56, -0.46, 0.46, 0.56] {
            for y in [0.341, 0.425] {
                bar(
                    m,
                    vec3(x, y, z + dir * 0.054),
                    vec3(0.018, 0.018, 0.014),
                    edge,
                    mark,
                );
            }
        }
        for n in 0..3 {
            bar(
                m,
                vec3(0., 0.34 + 0.042 * n as f32, z + dir * 0.053),
                vec3(1.32, 0.006, 0.012),
                [0.055, 0.062, 0.073],
                mark,
            );
        }
    }
    pad(
        m,
        vec3(0., 1.319, 0.034),
        vec3(0.247, 0.028, 0.129),
        0.025,
        dark,
    );
    for side in [-1., 1.] {
        let start = m.vertices.len();
        pad(
            m,
            vec3(side * 0.062, 1.303, 0.034),
            vec3(0.078, 0.006, 0.059),
            0.012,
            edge,
        );
        for v in &mut m.vertices[start..] {
            v.uv = [-6., 0.];
        }
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn loose_shell_touches_the_rendered_road_after_impacts() {
        use engine_core::{Car, Controls, Definition, LoosePanel, STEP, Weather, road};
        use glam::Vec3;
        let root = std::path::Path::new("../../assets");
        let d = Definition::read(&root.join("vehicles/model3.json")).unwrap();
        let (mut mesh, _) = crate::load_car(&root.join(&d.file), &d).unwrap();
        super::segment_bumpers(&mut mesh);
        let mut errors = Vec::new();
        for (angle, speed, slide) in [
            (90_f32, 17., 0.),
            (-90., 15., 0.),
            (80., 22., 3.),
            (-82., 21., 4.),
        ] {
            let station = 30.;
            let mut c = Car::spawn(station);
            c.vel = c.rot() * Vec3::new(speed, 0., -slide);
            c.yaw += angle.to_radians();
            c.pos = road::point(station, road::RAIL_FACE - 2.7);
            for w in &mut c.wheels {
                w.omega = slide / d.radius;
            }
            for _ in 0..360 {
                c.step(&d, Controls::default(), &Weather::new(0, 14., 1.), STEP);
                if c.hit.serial != 0 {
                    break;
                }
            }
            let index = usize::from(angle < 0.);
            let mut debris = c.loose[index].expect("impact should detach the cover");
            for (preset, x) in [(0, road::OUTER), (3, 8.4), (4, 9.3)] {
                let mut car = Car::spawn(station + 11.);
                let weather = Weather::new(preset, 23., 1.);
                debris.center = road::point(station, x) + Vec3::Y * 0.68;
                car.loose[index] = Some(debris);
                for _ in 0..1680 {
                    car.step(&d, Controls::default(), &weather, STEP);
                }
                let part = car.loose[index].unwrap();
                let (gap, point) = mesh
                    .vertices
                    .iter()
                    .filter(|v| v.props[3] == 20. + index as f32)
                    .map(|v| {
                        let p = part.center
                            + part.orientation * (Vec3::from(v.p) - LoosePanel::pivot(index));
                        (p.y - road::snow_height(p, weather.cover), v.p)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap();
                if !part.is_resting() || !(-0.005..=0.002).contains(&gap) {
                    errors.push((angle, x, part.is_resting(), gap, point));
                }
            }
        }
        assert!(errors.is_empty(), "{errors:?}");
    }
    #[test]
    fn both_covers_split_without_a_shared_triangle() {
        let root = std::path::Path::new("../../assets");
        let d = engine_core::Definition::read(&root.join("vehicles/model3.json")).unwrap();
        let (mut mesh, _) = crate::load_car(&root.join(&d.file), &d).unwrap();
        let area = |m: &super::Mesh| {
            m.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|tri| {
                    let [a, b, c] =
                        tri.map(|i| super::Vec3::from(m.vertices[i as usize].p).as_dvec3());
                    (b - a).cross(c - a).length() * 0.5
                })
                .sum::<f64>()
        };
        let before = area(&mesh);
        super::segment_bumpers(&mut mesh);
        assert!((area(&mesh) - before).abs() < 0.0001);
        assert!(
            mesh.vertices
                .iter()
                .all(|v| super::Vec3::from(v.n).is_finite())
        );
        for bone in [20., 21.] {
            let mut n = 0;
            for tri in mesh.indices.as_chunks::<3>().0 {
                let part = tri
                    .iter()
                    .filter(|&&i| mesh.vertices[i as usize].props[3] == bone)
                    .count();
                assert!(part == 0 || part == 3);
                n += part;
            }
            assert!(n > 100);
        }
    }
}
