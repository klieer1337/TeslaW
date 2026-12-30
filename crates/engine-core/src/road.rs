use crate::Weather;
use glam::Vec3;
// Cross-section in metres from the road axis. See road.wgsl for the matching paint.
pub const LANE_WIDTH: f32 = 3.72;
pub const INNER: f32 = LANE_WIDTH * 0.5;
pub const OUTER: f32 = LANE_WIDTH + INNER;
pub const ASPHALT_EDGE: f32 = 7.8;
pub const RAIL: f32 = 10.8;
pub const RAIL_FACE: f32 = RAIL - 0.15;

pub fn nearest_lane(x: f32) -> f32 {
    let lane = if x.abs() < LANE_WIDTH { INNER } else { OUTER };
    lane.copysign(x)
}

// A highway alignment. Keep the centre line and its analytical tangent
// together so tyre contacts, the streamed mesh and the minimap agree.
// Each pair is (amplitude in metres, angular frequency per metre).
const BENDS: [(f32, f32); 3] = [(30., 0.0042), (10., 0.002), (4., 0.006)];
// Road station s increases towards world -Z.
pub fn center(s: f32) -> f32 {
    BENDS.iter().map(|(a, k)| a * (s * k).sin()).sum()
}
pub fn heading(s: f32) -> f32 {
    BENDS
        .iter()
        .map(|(a, k)| a * k * (s * k).cos())
        .sum::<f32>()
        .atan()
}
pub fn elevation(s: f32) -> f32 {
    1.6 * (s * 0.013).sin() + 0.32 * (s * 0.043).sin()
}
pub fn height(s: f32, x: f32) -> f32 {
    // Keep the ploughed shoulder flush. The snow bank starts behind the rail.
    let verge = (x.abs() - RAIL).max(0.0);
    elevation(s) - x.abs().min(RAIL) * 0.012
        + (s * 0.8 + x).sin() * 0.008
        + (s * 1.93 - x).sin() * 0.003
        + verge.min(1.0) * (0.35 + 0.07 * (s * 0.43 + x).cos())
        + verge * 0.14 * (1.0 + (s * 0.05 + x * 0.15).sin())
}
pub fn point(s: f32, x: f32) -> Vec3 {
    Vec3::new(center(s) + x, height(s, x), -s)
}
pub fn offset(p: Vec3) -> f32 {
    p.x - center(-p.z)
}
/// Accumulation on a tyre rather than the car centre. The lee side of
/// the shoulder and the bands between the two polished ruts hold snow.
pub fn powder(p: Vec3, w: &Weather, surface: Surface) -> f32 {
    let d = offset(p).abs();
    let rut = ((d - nearest_lane(d)).abs() - 0.79).abs();
    let wave =
        (0.5 + 0.29 * (p.z * 0.49 + d * 2.7).sin() + 0.21 * (p.z * 0.12 - d).cos()).clamp(0., 1.);
    match surface {
        Surface::Snow => 0.064 + 0.038 * wave,
        Surface::Packed if d > ASPHALT_EDGE => 0.018 + 0.027 * (d - ASPHALT_EDGE) + 0.012 * wave,
        Surface::Packed => {
            (w.cover - 0.16).max(0.) * (0.012 + 0.031 * wave + 0.022 * (rut * 2.9).min(1.))
        }
        _ => 0.,
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface {
    Asphalt,
    Wet,
    Snow,
    Packed,
    Ice,
}
impl Surface {
    pub fn at(p: Vec3, w: &Weather) -> Self {
        let d = offset(p).abs();
        if d > 9.6 {
            return Self::Snow;
        }
        if d > ASPHALT_EDGE {
            return Self::Packed;
        }
        if w.temp < 0. && (-p.z).rem_euclid(730.) > 697. {
            return Self::Ice;
        }
        if w.cover > 0.63 || (w.cover > 0.16 && ((d - nearest_lane(d)).abs() - 0.79).abs() > 0.34) {
            return Self::Packed;
        }
        if w.temp > 0. || w.cover > 0.06 {
            Self::Wet
        } else {
            Self::Asphalt
        }
    }
    pub fn grip(self) -> f32 {
        match self {
            Self::Asphalt => 0.99,
            Self::Wet => 0.74,
            Self::Packed => 0.42,
            Self::Snow => 0.31,
            Self::Ice => 0.15,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_lanes_have_ruts_ice_and_flush_shoulders() {
        let snow = Weather::new(2, 15., 1.);
        for side in [-1., 1.] {
            for lane in [INNER, OUTER] {
                for tire in [-0.79, 0.79] {
                    let x = lane * side + tire;
                    assert_eq!(Surface::at(point(100., x), &snow), Surface::Wet);
                    assert_eq!(Surface::at(point(705., x), &snow), Surface::Ice);
                }
            }
            for i in 1..=106 {
                let x = i as f32 * side * 0.1;
                assert!((height(13., x) - height(13., x - 0.1 * side)).abs() < 0.005);
            }
        }
    }
}
