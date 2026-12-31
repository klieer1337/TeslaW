pub mod blades;
mod cabin;
mod fittings;
mod visors;
pub use fittings::{STALK, segment_bumpers};
/// Local accessories share one player-only draw, with the original GLB kept intact.
pub fn driver_details() -> Mesh {
    let mut m = blades::wiper_mesh();
    blades::scuttle(&mut m);
    visors::add(&mut m);
    cabin::keychain(&mut m);
    fittings::add(&mut m);
    m
}
mod car;
mod landscape;
mod lod;
mod spruce;
use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
pub use car::load_car;
use engine_core::Definition;
use glam::Vec3;
pub use landscape::*;
pub use spruce::spruce_mesh;
use std::path::Path;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub p: [f32; 3],
    pub n: [f32; 3],
    pub rgb: [f32; 3],
    pub props: [f32; 4],
    pub uv: [f32; 2],
}
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
impl Mesh {
    pub fn quad(&mut self, pts: [Vec3; 4], rgb: [f32; 3], kind: f32, uv: [[f32; 2]; 4]) {
        let base = self.vertices.len() as u32;
        let n = (pts[1] - pts[0])
            .cross(pts[3] - pts[0])
            .normalize_or_zero()
            .to_array();
        self.vertices
            .extend(pts.into_iter().zip(uv).map(|(p, uv)| Vertex {
                p: p.into(),
                n,
                rgb,
                props: [0.6, 0.12, kind, 0.],
                uv,
            }));
        self.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}
pub struct Assets {
    pub mountains: Mesh,
    pub body: Mesh,
    pub far: Mesh,
    pub glass: Mesh,
    pub tree: image::RgbaImage,
    pub bough: image::RgbaImage,
    pub surfaces: Vec<image::RgbaImage>,
}
impl Assets {
    pub fn load(root: &Path, def: &Definition) -> Result<Self> {
        use rayon::prelude::*;
        let load = |name: &str| -> Result<image::RgbaImage> {
            let path = root.join("textures").join(format!("{name}.png"));
            let image = image::open(&path)
                .with_context(|| path.display().to_string())?
                .into_rgba8();
            anyhow::ensure!(
                image.width().max(image.height()) >= 128,
                "Invalid texture size for {name}"
            );
            Ok(image)
        };
        let ((car, mountains), ((tree, bough), surfaces)) = rayon::join(
            || rayon::join(|| load_car(&root.join(&def.file), def), massif),
            || {
                rayon::join(
                    || rayon::join(|| load("spruce"), || load("bough")),
                    || {
                        ["aggregate", "powder", "bark", "leather"]
                            .par_iter()
                            .map(|name| load(name))
                            .collect::<Result<Vec<_>>>()
                    },
                )
            },
        );
        let surfaces = surfaces?;
        anyhow::ensure!(
            surfaces.iter().all(|s| s.dimensions() == (512, 512)),
            "Surface maps must be 512x512"
        );
        let (body, glass) = car.context("Vehicle GLB")?;
        let far = lod::cluster(&body);
        eprintln!(
            "LOD | {} -> {} opaque triangles",
            body.indices.len() / 3,
            far.indices.len() / 3
        );
        Ok(Self {
            mountains,
            body,
            far,
            glass,
            tree: tree?,
            bough: bough?,
            surfaces,
        })
    }
}
