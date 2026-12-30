mod lift;
mod massif;
pub use massif::{massif, massif_ranges};
mod verge;
mod village;
use super::{Mesh, Vertex};
use bytemuck::{Pod, Zeroable};
use engine_core::road::{self, point};
use glam::Vec3;

pub const SIZE: i32 = 48;
const EDGES: [f32; 29] = [
    -90.,
    -60.,
    -42.,
    -30.,
    -20.,
    -16.,
    -13.,
    -11.8,
    -11.2,
    -road::RAIL,
    -9.6,
    -road::ASPHALT_EDGE,
    -5.58,
    -3.72,
    0.,
    3.72,
    5.58,
    road::ASPHALT_EDGE,
    9.6,
    road::RAIL,
    11.2,
    11.8,
    13.,
    16.,
    20.,
    30.,
    42.,
    60.,
    90.,
];
const ROWS: usize = SIZE as usize * 2 + 1;
const COLS: usize = EDGES.len();
/// Height of the rendered triangles. Suspension follows the continuous
/// road, but decals must interpolate the same three vertices as the GPU.
pub fn pavement_height(p: Vec3) -> f32 {
    let s = (-p.z * 2.).floor() * 0.5;
    let v = (-p.z - s) * 2.;
    let x = p.x - (road::center(s) * (1. - v) + road::center(s + 0.5) * v);
    let col = EDGES.partition_point(|edge| *edge < x).clamp(1, COLS - 1);
    let (a, b) = (EDGES[col - 1], EDGES[col]);
    let u = ((x - a) / (b - a)).clamp(0., 1.);
    let h0 = road::height(s, a);
    let h1 = road::height(s + 0.5, b);
    if u > v {
        (1. - u) * h0 + (u - v) * road::height(s, b) + v * h1
    } else {
        (1. - v) * h0 + (v - u) * road::height(s + 0.5, a) + u * h1
    }
}
const TREES_PER_SIDE: usize = 142;
pub const NEAR_TREES: usize = 32;

fn ground(start: f32) -> Mesh {
    // Reserve room for the rails and markers appended by Chunk::generate.
    let mut land = Mesh {
        vertices: Vec::with_capacity(ROWS * COLS + 4000),
        indices: Vec::with_capacity((ROWS - 1) * (COLS - 1) * 6 + 7400),
    };
    // One extra sample on either side keeps the normals identical at chunk seams.
    let row = |s| EDGES.map(|x| point(s, x));
    let mut prev = row(start - 0.5);
    let mut curr = row(start);
    for i in 0..ROWS {
        let s = start + i as f32 * 0.5;
        let next = row(s + 0.5);
        for (j, x) in EDGES.into_iter().enumerate() {
            let across = curr[(j + 1).min(COLS - 1)] - curr[j.saturating_sub(1)];
            let along = next[j] - prev[j];
            land.vertices.push(Vertex {
                p: curr[j].to_array(),
                n: across.cross(along).normalize().to_array(),
                rgb: [1.; 3],
                props: [0.6, 0.12, 10., 0.],
                uv: [x, s],
            });
            if i + 1 < ROWS && j + 1 < COLS {
                let a = (i * COLS + j) as u32;
                let b = a + COLS as u32;
                land.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
        prev = curr;
        curr = next;
    }
    land
}

// Bake a soft canopy footprint into unused terrain colour. Never write to the
// boundary rows, which must be identical across independently generated tiles.
fn canopy(land: &mut Mesh, start: f32, root: Vec3, height: f32) {
    let mid = ((-root.z - start) * 2.).round() as usize;
    let radius = (height * 0.18 + 0.9).min(3.2);
    let inv_sq = (radius * radius).recip();
    let strength = (height * 0.036).min(0.52);
    for row in mid.saturating_sub(6).max(1)..=(mid + 6).min(ROWS - 2) {
        let fade = (row.min(ROWS - 1 - row) as f32 * 0.4).min(1.);
        for v in &mut land.vertices[row * COLS..(row + 1) * COLS] {
            let dx = v.p[0] - root.x;
            if dx.abs() >= radius || v.uv[0].abs() < road::RAIL {
                continue;
            }
            let dz = v.p[2] - root.z;
            let weight = (1. - (dx * dx + dz * dz) * inv_sq).max(0.);
            let occlusion = 1. - strength * weight * weight * fade;
            v.rgb = [v.rgb[0].min(occlusion); 3];
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Tree {
    pub pos: [f32; 3],
    pub height: f32,
    pub variation: [f32; 4],
}
pub struct Chunk {
    pub land: Mesh,
    pub chimneys: [Option<Vec3>; 2],
    pub has_lift: bool,
    pub trees: Vec<Tree>,
}
const UV: [[f32; 2]; 4] = [[0., 1.], [1., 1.], [1., 0.], [0., 0.]];
fn beam(m: &mut Mesh, a: Vec3, b: Vec3, width: f32, height: f32, color: [f32; 3], kind: f32) {
    let axis = (b - a).normalize();
    let horizontal = axis
        .cross(if axis.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y })
        .normalize();
    let vertical = horizontal.cross(axis) * height * 0.5;
    let h = horizontal * width * 0.5;
    let q = [-h - vertical, h - vertical, h + vertical, -h + vertical];
    for i in 0..4 {
        let (u, v) = (q[i], q[(i + 1) % 4]);
        m.quad([a + u, a + v, b + v, b + u], color, kind, UV);
    }
    m.quad(q.map(|v| b + v), color, kind, UV);
}
impl Chunk {
    pub fn generate(id: i32) -> Self {
        let mut trees = Vec::with_capacity(2 * TREES_PER_SIDE);
        let mut seed = (id as u32).wrapping_mul(1234567) ^ 0xb774e1d5;
        let mut rand = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.
        };
        let start = (id * SIZE) as f32;
        let mut land = ground(start);
        let metal = [0.28, 0.31, 0.34];
        for side in [-1., 1.] {
            for i in 0..SIZE / 3 {
                let s = start + (i * 3) as f32;
                let x = road::RAIL * side;
                let p = point(s, x);
                let b = point(s + 3., x);
                verge::guardrail(&mut land, p, b, side);
                if i % 4 != 0 {
                    beam(&mut land, p, p + Vec3::Y * 0.68, 0.105, 0.13, metal, 11.);
                }
                if i % 4 == 0 {
                    beam(&mut land, p, p + Vec3::Y * 1.04, 0.11, 0.09, [0.85; 3], 11.);
                    beam(
                        &mut land,
                        p + Vec3::Y * 0.79,
                        p + Vec3::Y * 0.96,
                        0.117,
                        0.1,
                        [0.016; 3],
                        11.,
                    );
                    beam(
                        &mut land,
                        p + Vec3::Y * 0.83,
                        p + Vec3::Y * 0.92,
                        0.07,
                        0.109,
                        if side > 0. {
                            [1., 0.14, 0.018]
                        } else {
                            [0.9; 3]
                        },
                        12.,
                    );
                }
            }
            if (id + (side > 0.) as i32).rem_euclid(3) == 1 {
                let p = point(start + 19., side * (road::RAIL + 0.55));
                beam(&mut land, p, p + 2.25 * Vec3::Y, 0.063, 0.063, metal, 11.);
                let c = p + 2.12 * Vec3::Y + Vec3::Z * 0.05 * side;
                verge::warning(&mut land, c, side);
            }
            for i in 0..TREES_PER_SIDE {
                let near = i < NEAR_TREES;
                let x = side
                    * if near {
                        road::RAIL + 2.5 + rand() * 7.8
                    } else {
                        road::RAIL + 11.5 + rand() * 47.
                    };
                let s = start + rand() * SIZE as f32;
                let h = if near && rand() < 0.38 {
                    1. + rand() * 3.5
                } else {
                    6.8 + rand() * 15.
                };
                let (x, h) = village::trees(id, side, x, s, h, i);
                let mut root = point(s, x);
                // Match the drawn triangles. A continuous height function
                // alone can leave trunks floating on a wide distant slope.
                let j = EDGES.partition_point(|edge| *edge <= x).clamp(1, COLS - 1) - 1;
                let row = ((s - start) * 2.).clamp(0., (ROWS - 1) as f32);
                let k = (row as usize).min(ROWS - 2);
                let tx = (x - EDGES[j]) / (EDGES[j + 1] - EDGES[j]);
                let ty = row - k as f32;
                let sample = |i: usize| land.vertices[k * COLS + j + i].p[1];
                root.y = sample(0) * (1. - tx.max(ty))
                    + sample(COLS + 1) * tx.min(ty)
                    + sample(1) * (tx - ty).max(0.)
                    + sample(COLS) * (ty - tx).max(0.);
                if near {
                    canopy(&mut land, start, root, h);
                }
                trees.push(Tree {
                    pos: (root - Vec3::Y * (0.1 + h * 0.032)).into(),
                    height: h,
                    // Negative w tags a root eligible for the detailed mesh.
                    variation: [
                        rand(),
                        rand(),
                        rand(),
                        if near { -0.001 - rand() } else { rand() },
                    ],
                });
            }
        }
        verge::populate(&mut land, start, &mut rand);
        let chimneys = village::populate(&mut land, id, start);
        let has_lift = id.rem_euclid(31) == 11;
        if has_lift {
            lift::populate(&mut land, start);
        }
        // Contiguous prefix shared by the instanced mesh and the far-tree draw.
        trees[NEAR_TREES..TREES_PER_SIDE + NEAR_TREES].rotate_right(NEAR_TREES);
        Self {
            land,
            trees,
            chimneys,
            has_lift,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuity() {
        let a = Chunk::generate(-1);
        let b = Chunk::generate(0);
        let end = (ROWS - 1) * COLS;
        for i in 0..COLS {
            assert_eq!(
                bytemuck::bytes_of(&a.land.vertices[end + i]),
                bytemuck::bytes_of(&b.land.vertices[i])
            );
        }
        let ground = &b.land.vertices[..ROWS * COLS];
        assert!(ground.iter().any(|v| v.rgb[0] < 0.7));
        assert!(
            ground
                .iter()
                .all(|v| v.uv[0].abs() >= road::RAIL || v.rgb == [1.; 3])
        );
        assert_eq!(
            bytemuck::bytes_of(&a.trees[0]),
            bytemuck::bytes_of(&Chunk::generate(-1).trees[0])
        );
    }

    #[test]
    fn verge_is_deterministic_and_outside_the_road() {
        let a = Chunk::generate(3);
        let b = Chunk::generate(3);
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&a.land.vertices),
            bytemuck::cast_slice::<_, u8>(&b.land.vertices)
        );
        assert_eq!(a.land.indices, b.land.indices);
        // Cover a full village and lift cycle, including a negative seam.
        let mut plots = 0;
        for id in -2..29 {
            let tile = Chunk::generate(id);
            let m = tile.land;
            let houses = m.vertices.iter().any(|v| v.props[2] == 14.);
            let elevated = id.rem_euclid(31) == 11;
            let lamps = m.vertices.iter().filter(|v| v.props[2] == 17.).count() / 24;
            assert_eq!(tile.chimneys.iter().flatten().count(), lamps);
            plots += lamps;
            assert_eq!(houses, lamps > 0);
            let surface = &m.vertices[..ROWS * COLS];
            assert_eq!(houses, surface.iter().any(|v| v.rgb[1] - v.rgb[0] > 0.2));
            assert!(
                surface
                    .iter()
                    .all(|v| v.uv[0].abs() >= road::RAIL || v.rgb == [1.; 3])
            );
            if elevated {
                for lane in [-1., 1.] {
                    for i in 1..=6 {
                        assert!(
                            m.vertices
                                .iter()
                                .any(|v| v.props[2] == 20. && v.props[3] == lane * i as f32)
                        );
                    }
                }
            }
            let (vertices, indices) = if houses || elevated {
                (18000, 42000)
            } else {
                (7000, 24000)
            };
            assert!(
                m.vertices.len() <= vertices && m.indices.len() <= indices,
                "tile {id}: {} vertices, {} indices",
                m.vertices.len(),
                m.indices.len()
            );
            for v in &m.vertices[ROWS * COLS..] {
                assert!(Vec3::from(v.p).is_finite());
                let overpass =
                    elevated && v.props[2] >= 19. && v.p[1] > road::elevation(-v.p[2]) + 12.;
                assert!(overpass || road::offset(v.p.into()).abs() > road::RAIL_FACE - 0.05);
                assert!(Vec3::from(v.n).is_normalized());
            }
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        }
        assert_eq!(plots, 12);
    }

    #[test]
    fn ground_matches_road_and_preserves_winding() {
        for start in [-96., 0., 672.] {
            let land = ground(start);
            assert_eq!(land.vertices.len(), ROWS * COLS);
            assert_eq!(land.indices.len(), (ROWS - 1) * (COLS - 1) * 6);
            for v in &land.vertices {
                let [x, s] = v.uv;
                assert_eq!(v.p, point(s, x).to_array());
                assert!(Vec3::from(v.n).is_normalized() && v.n[1] > 0.);
            }
            for tri in land.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| Vec3::from(land.vertices[i as usize].p));
                assert!((b - a).cross(c - a).y > 0.);
            }
        }
    }
}
