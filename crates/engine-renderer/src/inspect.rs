//! Optional diagnostics for the production renderer. Not built into the game.
use super::{Pipelines, Renderer, TRAFFIC_LOD};
use anyhow::{Context, Result, ensure};
use std::{
    cell::Cell,
    fs,
    ops::{Deref, DerefMut, Range},
    path::Path,
};
use wgpu::{ErrorFilter, Features, RenderPass};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Lit,
    Normals,
    Material,
    Shadows,
    Lod,
    Wireframe,
    Atlas(u8),
    Bough(u8),
    Surface(u8, u8),
    Albedo,
}

impl Renderer {
    /// Compare the exact same camera and weather with the mechanism removed.
    /// Keep the scuttle and interior meshes in both renders.
    pub fn inspect_wipers(&mut self, visible: bool) {
        let mut mesh = engine_scene::driver_details();
        if !visible {
            mesh.indices
                .retain(|&idx| mesh.vertices[idx as usize].props[2] != 23.);
        }
        self.details = super::gpu::Geometry::new(&self.d, &mesh);
    }
    /// Actual draw and draw_indexed commands, including zero-instance draws.
    /// A capture repeats the post-processing pass. Sample before screenshots.
    pub fn draws(&self) -> [u32; 5] {
        std::array::from_fn(|i| self.counts[i].get())
    }
    pub fn lamp_draws(&self) -> u32 {
        self.counts[5].get()
    }

    /// Keep the last working pipelines if a shader is missing or fails validation.
    pub fn reload_visual(&mut self, dir: &Path, mode: Mode) -> Result<()> {
        self.reload_visual_from(mode, |file| {
            fs::read_to_string(dir.join(file)).with_context(|| file.to_owned())
        })
    }

    /// Also accepts unsaved WGSL for validating edits without modifying assets.
    pub fn reload_visual_from(
        &mut self,
        mode: Mode,
        read: impl Fn(&str) -> Result<String>,
    ) -> Result<()> {
        let wire = mode == Mode::Wireframe;
        ensure!(
            !wire || self.d.features().contains(Features::POLYGON_MODE_LINE),
            "line mode unavailable on this adapter"
        );
        let mut scene = read("scene.wgsl")?
            + "\n"
            + &read("road.wgsl")?
            + "\n"
            + &read("mirrors.wgsl")?
            + "\n"
            + &read("conifer.wgsl")?
            + "\n"
            + &read("lighting.wgsl")?
            + "\n"
            + &read("summit.wgsl")?
            + "\n"
            + &read("windshield.wgsl")?
            + "\n"
            + &read("damage.wgsl")?;
        let mut post = read("post.wgsl")?;
        let ui = read("ui.wgsl")?;
        let id = match mode {
            Mode::Lit => 0,
            Mode::Normals => 1,
            Mode::Material => 2,
            Mode::Shadows => 3,
            Mode::Lod => 4,
            Mode::Wireframe => 5,
            Mode::Atlas(mip) => {
                ensure!(mip < 8, "invalid spruce mip");
                10 + mip
            }
            Mode::Bough(mip) => {
                ensure!(mip < 8, "invalid branch mip");
                20 + mip
            }
            Mode::Surface(layer, mip) => {
                ensure!(layer < 4 && mip < 10, "invalid surface layer or mip");
                30 + layer * 10 + mip
            }
            Mode::Albedo => 7,
        };
        if id > 0 {
            scene.push_str(&format!(
                "\nconst MODE = {id}u;\nconst LOD_METRES = {TRAFFIC_LOD:.6};\n"
            ));
            scene.push_str(&read("inspect.wgsl")?);
            // Show diagnostic values directly, without bloom, grading or AA.
            post.push_str("\n@fragment fn inspect_blit(i:Out)->@location(0) vec4f {return vec4f(sample_hdr(i.uv),1.);}");
        }
        self.d.push_error_scope(ErrorFilter::Validation);
        let next = Pipelines::compile(
            &self.d,
            &self.layouts,
            self.config.format,
            [&scene, &post, &ui],
            id > 0,
            wire,
        );
        if let Some(err) = pollster::block_on(self.d.pop_error_scope()) {
            anyhow::bail!("{err}");
        }
        self.pipes = next;
        self.reset_profile();
        Ok(())
    }
}

pub(super) struct DrawPass<'a> {
    pass: RenderPass<'a>,
    count: &'a Cell<u32>,
}
impl<'a> DrawPass<'a> {
    pub fn new(pass: RenderPass<'a>, count: &'a Cell<u32>) -> Self {
        Self { pass, count }
    }
    pub fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) {
        self.count.set(self.count.get() + 1);
        self.pass.draw(vertices, instances);
    }
    pub fn draw_indexed(&mut self, indices: Range<u32>, base: i32, instances: Range<u32>) {
        self.count.set(self.count.get() + 1);
        self.pass.draw_indexed(indices, base, instances);
    }
}
impl<'a> Deref for DrawPass<'a> {
    type Target = RenderPass<'a>;
    fn deref(&self) -> &Self::Target {
        &self.pass
    }
}
impl DerefMut for DrawPass<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pass
    }
}
