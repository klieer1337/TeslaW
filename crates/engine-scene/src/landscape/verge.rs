use super::{Mesh, UV, Vec3, Vertex, point};

/// Pressed warning plate with clipped corners, plain steel back and a
/// rolled edge. The silhouette is real geometry in both sun cascades.
pub(super) fn warning(land: &mut Mesh, center: Vec3, side: f32) {
    let n = Vec3::Z * side;
    let profile = [
        (-0.423, -0.376),
        (0.423, -0.376),
        (0.438, -0.350),
        (0.015, 0.384),
        (-0.015, 0.384),
        (-0.438, -0.350),
    ];
    let face = profile.map(|(x, y)| center + Vec3::new(x * side, y, 0.));
    let back = face.map(|p| p - n * 0.018);
    let metal = [0.22, 0.24, 0.27];
    for (points, normal, kind) in [(face, n, 13.), (back, -n, 11.)] {
        let start = land.vertices.len() as u32;
        for (p, (x, y)) in points.into_iter().zip(profile) {
            land.vertices.push(Vertex {
                p: p.into(),
                n: normal.into(),
                rgb: metal,
                props: [0.47, if kind == 13. { 0. } else { 0.65 }, kind, 0.],
                uv: [x + 0.5, 0.5 - y],
            });
        }
        for j in 1..5 {
            let mut tri = [start, start + j, start + j + 1];
            if kind == 11. {
                tri.swap(1, 2);
            }
            land.indices.extend(tri);
        }
    }
    for i in 0..6 {
        let j = (i + 1) % 6;
        land.quad([face[i], back[i], back[j], face[j]], metal, 11., UV);
    }
}

/// A continuous corrugated sheet with two ridges, recessed web and a snow lip.
/// Use world X at both ends so consecutive segments join even on bends.
pub(super) fn guardrail(land: &mut Mesh, a: Vec3, b: Vec3, side: f32) {
    // Offset towards road, height above shoulder, diffuse reflectance scale.
    let profile = [
        (0.068, 0.372, 0.50),
        (0.144, 0.422, 0.88),
        (0.149, 0.476, 1.04),
        (0.078, 0.526, 0.53),
        (0.078, 0.554, 0.60),
        (0.149, 0.605, 0.98),
        (0.144, 0.659, 0.86),
        (0.062, 0.704, 1.00),
        (0.046, 0.738, 1.00),
        (0.121, 0.735, 1.00),
        (0.151, 0.701, 1.00),
        (0.144, 0.659, 1.00),
    ];
    for (i, pair) in profile.windows(2).enumerate() {
        let [lo, hi] = [0, 1].map(|j| Vec3::new(-side * pair[j].0, pair[j].1, 0.));
        let snow = i >= 7;
        let rgb = if snow {
            [0.71, 0.77, 0.83]
        } else {
            [0.32, 0.35, 0.37].map(|c| c * pair[0].2)
        };
        let base = land.vertices.len();
        land.quad([a + lo, b + lo, b + hi, a + hi], rgb, 11., UV);
        for v in &mut land.vertices[base..] {
            v.props = if snow {
                [0.90, 0., 11., 0.]
            } else {
                [0.56, 0.55, 11., if i == 3 { 1. } else { 0. }]
            };
        }
    }
}

// One shared terrain mesh, with a fixed primitive budget per cluster.
// Sample the ground where the asset is planted, not at the road centre.
fn stone(land: &mut Mesh, p: Vec3, radius: f32, random: &mut impl FnMut() -> f32) {
    const SIDES: u32 = 8;
    let base = land.vertices.len() as u32;
    let phase = random() * std::f32::consts::TAU;
    let h = 0.55 + 0.48 * random();
    let tilt = (random() - 0.5) * 0.44;
    for i in 0..SIDES {
        let angle = phase + i as f32 * std::f32::consts::TAU / SIDES as f32;
        let (z, x) = angle.sin_cos();
        let outward = Vec3::new(x, 0., z);
        let ring = Vec3::new(x, 0., z * 1.22) * (0.78 + random() * 0.32);
        let cap = h * (0.62 + random() * 0.18 + tilt * x);
        for (r, y, up, snow) in [
            (0.96, -0.65, 0.05, 0.),
            (1., cap * 0.68, 0.32, 0.04),
            (0.85, cap, 0.94, 0.81),
            (0.54, h * (0.94 + tilt * x), 2.1, 1.),
        ] {
            let shade = Vec3::new(0.10, 0.092, 0.084) * (0.74 + 0.38 * random());
            let rgb = shade.lerp(Vec3::new(0.67, 0.74, 0.81), snow);
            land.vertices.push(Vertex {
                p: (p + (ring * r + Vec3::Y * y) * radius).into(),
                n: (outward + Vec3::Y * up).normalize().into(),
                rgb: rgb.into(),
                props: [0.88, 0., 11., 2.],
                uv: [0.; 2],
            });
        }
        let a = base + 4 * i;
        let b = base + 4 * ((i + 1) % SIDES);
        for j in 0..3 {
            let (u, v) = (a + j, b + j);
            land.indices.extend([u, u + 1, v + 1, u, v + 1, v]);
        }
        if i > 0 && i + 1 < SIDES {
            land.indices.extend([base + 3, b + 3, a + 3]);
        }
    }
}

fn shrub(land: &mut Mesh, root: Vec3, random: &mut impl FnMut() -> f32) {
    // Three-sided stems branch at a shared triangular collar.
    let height = 0.45 + random() * 0.72;
    let root = root - Vec3::Y * 0.18;
    for j in 0..7 {
        let angle = j as f32 * 2.4 + random() * 0.55;
        let (x, z) = angle.sin_cos();
        let lean = Vec3::new(x, 0., z) * (0.22 + random() * 0.46);
        let tip = root + (lean + Vec3::Y * (0.69 + random() * 0.68)) * height;
        let elbow = root.lerp(tip, 0.49) + Vec3::Y * 0.095;
        let color = [0.085, 0.054, 0.036].map(|c| c * (0.78 + random() * 0.45));
        let axis = Vec3::new(z, 0., -x);
        let fork = elbow + (lean * 0.15 + axis * 0.22 + Vec3::Y * 0.31) * height;
        let base = land.vertices.len() as u32;
        let width = 0.0095 * height;
        let along = Vec3::Y.cross(axis);
        for d in [
            axis,
            along * 0.866 - axis * 0.5,
            -along * 0.866 - axis * 0.5,
        ] {
            land.vertices.push(Vertex {
                p: (elbow + d * width).into(),
                n: d.normalize().into(),
                rgb: color,
                props: [0.91, 0., 11., 0.],
                uv: [0.; 2],
            });
        }
        for (i, p) in [root - Vec3::Y * 0.33, tip, fork].into_iter().enumerate() {
            land.vertices.push(Vertex {
                p: p.into(),
                n: (p - elbow).normalize().into(),
                rgb: color,
                props: [0.91, 0., 11., 0.],
                uv: [0.; 2],
            });
            for j in 0..3 {
                land.indices
                    .extend([base + j, base + (j + 1) % 3, base + 3 + i as u32]);
            }
        }
    }
}

pub(super) fn populate(land: &mut Mesh, start: f32, random: &mut impl FnMut() -> f32) {
    for side in [-1., 1.] {
        for index in 0..3 {
            let s = start + (index as f32 + 0.17 + random() * 0.66) * 16.;
            let x = (super::road::RAIL + 1.7 + random() * 3.8) * side;
            let radius = 0.37 + random() * 0.65;
            stone(land, point(s, x), radius, random);
            stone(
                land,
                point(s + radius * 1.5, x + 0.25 * side),
                radius * 0.52,
                random,
            );
            shrub(land, point(s - radius * 1.2, x - 0.18 * side), random);
            shrub(land, point(s + 2.35, x + 0.8 * side), random);
        }
    }
}
