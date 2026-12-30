//! Conservative clipping of the detailed spruce instances. A tree outside
//! the camera can still project shadows into the driver's field of view.
use super::{Geometry, Tile, buffer};
use crate::DrawPass;
use engine_scene::{Mesh, NEAR_TREES, SIZE, Tree};
use glam::{Mat4, Vec3, Vec4};
use std::ops::Range;
use wgpu::{Buffer, BufferUsages, Device, Queue};

pub(super) const PER_TILE: usize = 2 * NEAR_TREES;
const TILE_RANGE: f32 = 106.;
const MAX_TILES: usize = 1 + (2 * TILE_RANGE as usize) / SIZE as usize;
const MAX_TREES: usize = 3 * MAX_TILES * PER_TILE;

// Local space bounds are derived from the actual mesh once at upload.
// Preserve a cylinder around the trunk for arbitrary rotations about Y.
struct Bounds {
    low: f32,
    high: f32,
    radius: f32,
}
impl Bounds {
    fn new(mesh: &Mesh) -> Self {
        let mut b = Self {
            low: 0.,
            high: 0.,
            radius: 0.,
        };
        for v in &mesh.vertices {
            let [x, y, z] = v.p;
            b.low = b.low.min(y);
            b.high = b.high.max(y);
            b.radius = b.radius.max(x.hypot(z));
        }
        b
    }
    fn half_width(&self, wind: f32) -> f32 {
        // conifer_vertex: girth <= 1.141, lean and wind scale as local Y².
        let lean = (0.021 + 0.0016 * wind.abs()).hypot(0.017);
        self.radius * 1.15 + lean * self.high.max(-self.low).powi(2)
    }
}

struct Clip {
    // Dot(root, plane) + maximum support of the scaled mesh along that normal.
    sides: [(Vec4, f32); 4],
}
impl Clip {
    fn new(matrix: &[f32; 16], b: &Bounds, wind: f32) -> Self {
        let m = Mat4::from_cols_array(matrix);
        let x = m.row(0);
        let y = m.row(1);
        let w = m.row(3);
        let r = b.half_width(wind);
        // Side planes alone suffice. Leave the near and far depth tests to
        // hardware, especially when depth clipping differs between passes.
        let sides = [w + x, w - x, w + y, w - y].map(|p| {
            let support = p.x.hypot(p.z) * r + (p.y * b.low).max(p.y * b.high);
            (p, support)
        });
        Self { sides }
    }
    fn sees(&self, tree: &Tree) -> bool {
        let root = Vec3::from(tree.pos).extend(1.);
        self.sides
            .iter()
            .all(|(p, reach)| p.dot(root) + tree.height * reach >= -0.01)
    }
}

pub(crate) struct Spruces {
    mesh: Geometry,
    bounds: Bounds,
    instances: Vec<Tree>,
    upload: Buffer,
    ranges: [Range<u32>; 3],
    #[cfg(feature = "visual-tools")]
    reference: bool,
}
impl Spruces {
    pub fn new(device: &Device, mesh: &Mesh) -> Self {
        Self {
            mesh: Geometry::new(device, mesh),
            bounds: Bounds::new(mesh),
            instances: Vec::with_capacity(MAX_TREES),
            upload: buffer(
                device,
                (MAX_TREES * size_of::<Tree>()) as u64,
                BufferUsages::VERTEX,
            ),
            ranges: Default::default(),
            #[cfg(feature = "visual-tools")]
            reference: false,
        }
    }

    /// Keep tile and tree ordering stable. No per-frame CPU allocation and
    /// just one contiguous upload for both cascades and the main view.
    pub fn prepare<'a>(
        &mut self,
        q: &Queue,
        tiles: impl Iterator<Item = &'a Tile> + Clone,
        frame: &crate::Frame<'_>,
        matrices: [&[f32; 16]; 3],
        aspect: f32,
        shadows: bool,
    ) {
        self.instances.clear();
        if !frame.textures {
            self.ranges = Default::default();
            return;
        }
        let eye = frame.camera.eye;
        let dir = (frame.camera.aim - eye).normalize();
        let car = frame.car.pos;
        let wind = frame.weather.wind;
        for (i, m) in matrices.into_iter().enumerate() {
            let start = self.instances.len() as u32;
            if i == 2 || shadows {
                let clip = Clip::new(m, &self.bounds, wind);
                for tile in tiles.clone() {
                    let offset = (tile.center + car.z).abs();
                    if offset > TILE_RANGE
                        || match i {
                            0 => offset >= 52.,
                            1 => offset >= 124.,
                            _ => !tile.visible(eye, dir, aspect, frame.camera.fov),
                        }
                    {
                        continue;
                    }
                    #[cfg(feature = "visual-tools")]
                    if self.reference {
                        self.instances.extend_from_slice(&tile.near);
                        continue;
                    }
                    for t in &tile.near {
                        // mesh_weight reaches zero by 79 m at every variation.
                        let dx = t.pos[0] - car.x;
                        let dz = t.pos[2] - car.z;
                        if dx * dx + dz * dz <= 80. * 80. && clip.sees(t) {
                            self.instances.push(*t);
                        }
                    }
                }
            }
            self.ranges[i] = start..self.instances.len() as u32;
        }
        if !self.instances.is_empty() {
            q.write_buffer(&self.upload, 0, bytemuck::cast_slice(&self.instances));
        }
    }

    pub fn draw(&self, pass: &mut DrawPass, view: usize) {
        let instances = self.ranges[view].clone();
        if !instances.is_empty() {
            pass.set_vertex_buffer(1, self.upload.slice(..));
            self.mesh.draw(pass, instances);
        }
    }
}

#[cfg(feature = "visual-tools")]
impl crate::Renderer {
    /// Submit every candidate for image comparisons in the same build.
    pub fn set_unclipped_spruces(&mut self, reference: bool) {
        self.spruce_mesh.reference = reference;
    }

    /// 3D conifer instances submitted in near shadow, far shadow and HDR.
    pub fn spruce_counts(&self) -> [usize; 3] {
        std::array::from_fn(|i| self.spruce_mesh.ranges[i].len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_scene::{Chunk, spruce_mesh};
    #[test]
    fn tile_prefix_matches_instancing_contract() {
        for i in -5..=5 {
            let tile = Chunk::generate(i);
            for (j, t) in tile.trees.iter().enumerate() {
                assert_eq!(j < PER_TILE, t.variation[3] < 0.);
            }
        }
        for i in -192..=192 {
            let station = i as f32 * 0.25;
            let count = (-5..=5)
                .filter(|&j| ((j as f32 + 0.5) * SIZE as f32 - station).abs() <= TILE_RANGE)
                .count();
            assert!(count <= MAX_TILES);
        }
    }

    #[test]
    fn mesh_envelope_contains_rotated_branches_in_wind() {
        let mesh = spruce_mesh();
        let bounds = Bounds::new(&mesh);
        for wind in [-6., 0., 6.] {
            let radius = bounds.half_width(wind);
            for v in &mesh.vertices {
                let [x, y, z] = v.p;
                for angle in [0_f32, 1.3, 3.8, 5.1] {
                    let (s, c) = angle.sin_cos();
                    let dx = (c * x - s * z) * 1.141 + (0.0205 + wind * 0.0016) * y * y;
                    let dz = (s * x + c * z) * 1.141 + 0.017 * y * y;
                    assert!(dx.hypot(dz) <= radius);
                }
            }
        }
    }

    #[test]
    fn projected_bounds_keep_edge_trees_and_reject_offscreen_roots() {
        let b = Bounds::new(&spruce_mesh());
        let camera = Mat4::perspective_rh(90_f32.to_radians(), 1., 0.05, 335.);
        let shadow = Mat4::orthographic_rh(-10., 10., -10., 10., 0.1, 300.);
        for projection in [camera, shadow] {
            let clip = Clip::new(&projection.to_cols_array(), &b, 6.);
            let tree = |x, y| Tree {
                pos: [x, y, -10.],
                height: 12.,
                variation: [0.; 4],
            };
            assert!(clip.sees(&tree(0., 0.)));
            assert!(clip.sees(&tree(11., 0.)));
            assert!(clip.sees(&tree(0., -21.)));
            assert!(!clip.sees(&tree(-24., 0.)));
            assert!(!clip.sees(&tree(0., 23.)));
        }
    }
}
