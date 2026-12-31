//! Folded visors under the moulded headliner. Local units are metres.
use super::{Mesh, Vec3};

/// Bevelled, rounded rectangle following the arch across the roof.
pub(super) fn pad(mesh: &mut Mesh, center: Vec3, size: Vec3, radius: f32, tint: [f32; 3]) {
    let half = size * 0.5;
    let bevel = (radius * 0.4).min(half.y * 0.83);
    let point = |i: usize, level: f32, cut: f32| {
        let arc = (i / 5) as f32 + (i % 5) as f32 / 4.;
        let (s, c) = (arc * std::f32::consts::FRAC_PI_2).sin_cos();
        let sx = if i / 5 == 0 || i / 5 == 3 { 1. } else { -1. };
        let sz = if i / 5 <= 1 { 1. } else { -1. };
        let x = center.x + sx * (half.x - radius) + (radius - cut) * c;
        let z = center.z + sz * (half.z - radius) + (radius - cut) * s;
        Vec3::new(x, center.y + level - 0.058 * x * x + 0.035 * z, z)
    };
    let surface = [
        (-half.y, bevel),
        (-half.y + bevel, 0.),
        (half.y - bevel, 0.),
        (half.y, bevel),
    ];
    for j in 0..20 {
        let k = (j + 1) % 20;
        for pair in surface.windows(2) {
            let [(a, l), (b, h)] = [pair[0], pair[1]];
            mesh.quad(
                [
                    point(j, a, l),
                    point(j, b, h),
                    point(k, b, h),
                    point(k, a, l),
                ],
                tint,
                8.,
                [[0.; 2]; 4],
            );
        }
    }
    for j in 0..9 {
        let lo = |i| point(i, -half.y, bevel);
        mesh.quad(
            [lo(j), lo(j + 1), lo(18 - j), lo(19 - j)],
            tint,
            8.,
            [[0.; 2]; 4],
        );
    }
}

pub fn add(mesh: &mut Mesh) {
    let v = Vec3::new;
    let fabric = [0.166, 0.183, 0.20];
    let shadow = [0.031, 0.039, 0.049];
    let trim = [0.112, 0.129, 0.145];
    for s in [-1.0_f32, 1.] {
        let p = |x, y, z| v(s * x, y, z);
        pad(
            mesh,
            p(0.351, 1.304, -0.052),
            v(0.383, 0.014, 0.151),
            0.015,
            fabric,
        );
        pad(
            mesh,
            p(0.351, 1.296, -0.052),
            v(0.379, 0.005, 0.147),
            0.014,
            trim,
        );
        pad(
            mesh,
            p(0.356, 1.293, -0.052),
            v(0.225, 0.003, 0.095),
            0.008,
            shadow,
        );
        pad(
            mesh,
            p(0.356, 1.291, -0.052),
            v(0.218, 0.003, 0.089),
            0.006,
            fabric,
        );
        pad(
            mesh,
            p(0.356, 1.289, -0.089),
            v(0.054, 0.003, 0.006),
            0.002,
            shadow,
        );
        pad(
            mesh,
            p(0.184, 1.301, -0.13),
            v(0.026, 0.019, 0.029),
            0.005,
            shadow,
        );
        pad(
            mesh,
            p(0.184, 1.291, -0.13),
            v(0.018, 0.006, 0.025),
            0.004,
            fabric,
        );
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn details_clear_the_drivers_line_of_sight() {
        let mut mesh = super::Mesh::default();
        super::add(&mut mesh);
        for v in mesh.vertices {
            assert!(super::Vec3::from(v.n).is_normalized());
            let [x, y, z] = v.p;
            assert!(x.abs() < 0.56 && y > 1.26 && y < 1.32 && z > -0.15);
            assert!((y - 1.17) / (0.188 - z) > 0.30);
        }
    }
}
