mod display;
mod frame;
mod gpu;
#[cfg(feature = "visual-tools")]
pub mod inspect;
mod mirrors;
mod pipeline;
mod probe;
mod profile;
mod trails;
use profile::GpuTime;
pub mod ui;
use anyhow::{Context, Result};
pub use display::{Console, ConsoleAction, ConsolePage};
pub use engine_core::Customization;
use engine_scene::Assets;
use frame::Globals;
pub use frame::{Frame, Optics, View};
use gpu::*;
use pipeline::*;
use std::{path::Path, sync::Arc};
use ui::Canvas;
use wgpu::*;
use winit::window::Window;
const HDR: TextureFormat = TextureFormat::Rgba16Float;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const TRAFFIC_LOD: f32 = 32.;
#[cfg(feature = "visual-tools")]
use inspect::DrawPass;
#[cfg(not(feature = "visual-tools"))]
type DrawPass<'a> = RenderPass<'a>;

/// Scale only the depth and HDR passes. Keep render targets within the
/// adapter limit and ~96 MiB at 4K. Never reduce native resolution.
fn scene_size(w: u32, h: u32, aa: u8, limit: u32) -> (u32, u32) {
    let desired: f64 = match aa {
        2 => 1.5,
        3 => 2.,
        _ => 1.,
    };
    let budget = (8_294_400. / (w as f64 * h as f64)).sqrt();
    let scale = desired
        .min(budget)
        .min(limit as f64 / w.max(h) as f64)
        .max(1.);
    (
        (w as f64 * scale).floor() as u32,
        (h as f64 * scale).floor() as u32,
    )
}
#[test]
fn supersampling_limits() {
    assert_eq!(scene_size(1280, 720, 2, 8192), (1920, 1080));
    assert_eq!(scene_size(1920, 1080, 3, 8192), (3840, 2160));
    assert_eq!(scene_size(2560, 1440, 3, 8192), (3840, 2160));
    assert_eq!(scene_size(5120, 2160, 3, 8192), (5120, 2160));
    assert_eq!(scene_size(3000, 600, 3, 4096).0, 4096);
}
struct Targets {
    size: (u32, u32),
    hdr: TextureView,
    hdr_src: Texture,
    wet: Option<(Texture, BindGroup)>,
    z: TextureView,
    post: BindGroup,
    bloom: [TextureView; 3],
    sources: [BindGroup; 3],
}
impl Targets {
    fn new(d: &Device, size: (u32, u32), l: &Layouts, s: &Sampler, opts: &Buffer) -> Self {
        let hdr_src = texture(
            d,
            size.0,
            size.1,
            HDR,
            TextureUsages::TEXTURE_BINDING
                | TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::COPY_SRC,
            1,
        );
        let hdr = hdr_src.create_view(&Default::default());
        let z = view(d, size.0, size.1, DEPTH);
        let bloom =
            [4, 8, 16].map(|step| view(d, size.0.div_ceil(step), size.1.div_ceil(step), HDR));
        let sources = [&hdr, &bloom[0], &bloom[1]].map(|input| {
            group(
                d,
                &l.ui,
                &[
                    BindingResource::TextureView(input),
                    BindingResource::Sampler(s),
                ],
            )
        });
        let post = group(
            d,
            &l.post,
            &[
                BindingResource::TextureView(&hdr),
                BindingResource::Sampler(s),
                opts.as_entire_binding(),
                BindingResource::TextureView(&bloom[0]),
                BindingResource::TextureView(&bloom[1]),
                BindingResource::TextureView(&bloom[2]),
            ],
        );
        Self {
            size,
            hdr,
            hdr_src,
            wet: None,
            z,
            post,
            bloom,
            sources,
        }
    }
}
/// Acquire the Win32 handle on the event-loop thread. Once the surface owns
/// the window, adapter and pipeline initialization can run on a worker.
pub struct RenderSurface {
    instance: Instance,
    surface: Surface<'static>,
    size: winit::dpi::PhysicalSize<u32>,
}

impl RenderSurface {
    pub fn new(window: Arc<Window>) -> Result<Self> {
        let instance = Instance::new(&InstanceDescriptor {
            backends: Backends::DX12,
            ..Default::default()
        });
        let size = window.inner_size();
        let surface = instance.create_surface(window)?;
        Ok(Self {
            instance,
            surface,
            size,
        })
    }
}

pub struct Renderer {
    d: Device,
    q: Queue,
    surface: Surface<'static>,
    has_presented: bool,
    config: SurfaceConfiguration,
    sampler: Sampler,
    layouts: Layouts,
    pipes: Pipelines,
    targets: Targets,
    shadows: Shadows,
    globals: Buffer,
    options: Buffer,
    scene: BindGroup,
    ink: Buffer,
    overlay: BindGroup,
    external_font: Option<BindGroup>,
    display: display::Display,
    body: Geometry,
    far: Geometry,
    ids: Buffer,
    glass: Geometry,
    details: Geometry,
    spruce_mesh: Spruces,
    mountains: Geometry,
    probe: probe::Probe,
    mirrors: Option<mirrors::Mirrors>,
    tiles: Scenery,
    pub imperial: bool,
    pub console: Console,
    pub inspect_body: bool,
    pub ui: Canvas,
    profile: Option<GpuTime>,
    trails: trails::Trails,
    #[cfg(feature = "visual-tools")]
    counts: [std::cell::Cell<u32>; 6],
}
impl Renderer {
    #[cfg(feature = "visual-tools")]
    pub fn record_tracks(&mut self, frame: &Frame<'_>) {
        self.trails.update(&self.q, frame);
    }
    pub fn new(window: Arc<Window>, assets: Assets) -> Result<Self> {
        Self::from_surface(RenderSurface::new(window)?, assets)
    }

    pub fn from_surface(target: RenderSurface, mut assets: Assets) -> Result<Self> {
        let RenderSurface {
            instance,
            surface,
            size,
        } = target;
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .context("DirectX 12 adapter required")?;
        let info = adapter.get_info();
        anyhow::ensure!(info.backend == Backend::Dx12, "Expected DX12");
        eprintln!("WINTER ENGINE | {:?} | {}", info.backend, info.name);
        let features = adapter.features() & Features::TIMESTAMP_QUERY;
        #[cfg(feature = "visual-tools")]
        let features = features | (adapter.features() & Features::POLYGON_MODE_LINE);
        let (d, q) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            required_features: features,
            ..Default::default()
        }))?;
        let profile = GpuTime::new(&d);
        let trails = trails::Trails::new(&d);
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .context("Surface unavailable")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm))
            .context("8 bit swap chain")?;
        config.present_mode = PresentMode::AutoVsync;
        surface.configure(&d, &config);
        let layouts = Layouts::new(&d);
        let pipes = Pipelines::new(&d, &layouts, config.format);
        let sampler = d.create_sampler(&SamplerDescriptor {
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            ..Default::default()
        });
        let globals = buffer(&d, size_of::<Globals>() as u64, BufferUsages::UNIFORM);
        let options = buffer(&d, 16, BufferUsages::UNIFORM);
        let targets = Targets::new(
            &d,
            scene_size(
                config.width,
                config.height,
                2,
                d.limits().max_texture_dimension_2d,
            ),
            &layouts,
            &sampler,
            &options,
        );
        let shadows = Shadows::new(&d, &layouts.shadows, 2);
        let materials = Materials::new(&d, &q, assets.tree, assets.bough, assets.surfaces);
        let spruce_mesh = Spruces::new(&d, &engine_scene::spruce_mesh());
        let mountains = Geometry::new(&d, &assets.mountains);
        let (ui, pixels) = Canvas::new()?;
        let display = display::Display::new(&d, config.format, &ui, &assets.body);
        let atlas = texture(
            &d,
            2048,
            1024,
            TextureFormat::R8Unorm,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            1,
        );
        q.write_texture(
            atlas.as_image_copy(),
            &pixels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2048),
                rows_per_image: None,
            },
            atlas.size(),
        );
        let overlay = group(
            &d,
            &layouts.ui,
            &[
                BindingResource::TextureView(&atlas.create_view(&Default::default())),
                BindingResource::Sampler(&sampler),
            ],
        );
        let ink = buffer(&d, 1024 * 1024, BufferUsages::VERTEX);
        engine_scene::segment_bumpers(&mut assets.body);
        engine_scene::segment_bumpers(&mut assets.far);
        let far = Geometry::new(&d, &assets.far);
        let ids = buffer(&d, 24, BufferUsages::VERTEX);
        q.write_buffer(&ids, 0, bytemuck::cast_slice(&[0u32, 1, 2, 3, 4, 5]));
        let glass = Geometry::new(&d, &assets.glass);
        let details = Geometry::new(&d, &engine_scene::driver_details());
        let mirrors = mirrors::Mirrors::new(
            &d,
            &layouts,
            &materials,
            &sampler,
            &mut assets.body,
            &display.view,
        );
        let body = Geometry::new(&d, &assets.body);
        let rear = mirrors.as_ref().map_or(&materials.spruce, |m| &m.color);
        let probe = probe::Probe::new(&d, &layouts, &materials, &sampler, &display.view);
        let scene = materials.bind(
            &d,
            &layouts.scene,
            &globals,
            &materials.spruce,
            &sampler,
            [&display.view, rear, &probe.color],
        );
        let mut tiles = Scenery::new()?;
        tiles.update(&d, &q, 0.);
        Ok(Self {
            has_presented: false,
            d,
            q,
            surface,
            config,
            sampler,
            layouts,
            pipes,
            targets,
            shadows,
            globals,
            options,
            scene,
            ink,
            overlay,
            external_font: None,
            display,
            body,
            far,
            ids,
            glass,
            details,
            spruce_mesh,
            mountains,
            probe,
            mirrors,
            tiles,
            imperial: false,
            console: Console::default(),
            inspect_body: false,
            ui,
            profile,
            trails,
            #[cfg(feature = "visual-tools")]
            counts: Default::default(),
        })
    }
    /// False while draw has only reconfigured a lost surface or timed out.
    pub fn has_presented(&self) -> bool {
        self.has_presented
    }

    pub fn profile(&self) -> &[[f32; 3]] {
        self.profile.as_ref().map_or(&[], |p| p.samples.as_slice())
    }
    /// Matched samples in milliseconds for Grade + HUD and the rear camera.
    /// Same indices as profile(). A skipped pass has a zero duration.
    pub fn profile_extra(&self) -> &[[f32; 2]] {
        self.profile.as_ref().map_or(&[], |p| p.extra.as_slice())
    }
    /// Matched samples for the optional two-lens depth atlas.
    pub fn profile_lamps(&self) -> &[f32] {
        self.profile.as_ref().map_or(&[], |p| p.lamps.as_slice())
    }
    pub fn reset_profile(&mut self) {
        if let Some(p) = &mut self.profile {
            p.reset();
        }
    }
    pub fn resize(&mut self, w: u32, h: u32, vsync: bool) {
        if w == 0 || h == 0 {
            return;
        }
        let mode = if vsync {
            PresentMode::AutoVsync
        } else {
            PresentMode::AutoNoVsync
        };
        let c = &mut self.config;
        if c.width == w && c.height == h && c.present_mode == mode {
            return;
        }
        c.width = w;
        c.height = h;
        c.present_mode = mode;
        self.surface.configure(&self.d, c);
        // Allocate at draw time, after simultaneous resolution and AA changes.
    }
    fn begin<'a>(
        &'a self,
        encoder: &'a mut CommandEncoder,
        desc: &RenderPassDescriptor<'_>,
        slot: usize,
    ) -> DrawPass<'a> {
        self.begin_part(encoder, desc, slot, true, true)
    }
    // Consecutive bloom passes and the final grade share a timestamp pair.
    fn begin_part<'a>(
        &'a self,
        encoder: &'a mut CommandEncoder,
        desc: &RenderPassDescriptor<'_>,
        slot: usize,
        first: bool,
        last: bool,
    ) -> DrawPass<'a> {
        let mut timed = desc.clone();
        timed.timestamp_writes = self
            .profile
            .as_ref()
            .filter(|_| first || last)
            .and_then(|time| time.pass(slot as u32))
            .map(|mut writes| {
                if !first {
                    writes.beginning_of_pass_write_index = None;
                }
                if !last {
                    writes.end_of_pass_write_index = None;
                }
                writes
            });
        let pass = encoder.begin_render_pass(&timed);
        #[cfg(feature = "visual-tools")]
        let pass = DrawPass::new(pass, &self.counts[slot]);
        pass
    }
    /// Cursor positions are measured in the logical window used by the game UI.
    pub fn console_action(&self, car: &engine_core::Car, mouse: [f32; 2]) -> Option<ConsoleAction> {
        let size = glam::Vec2::new(self.ui.width, self.ui.height);
        self.display
            .touch(car, size.x / size.y, glam::Vec2::from(mouse) / size)
    }
    /// Zero for samples which reused the previous cockpit texture.
    pub fn profile_display(&self) -> &[f32] {
        self.profile.as_ref().map_or(&[], |p| &p.display)
    }
    pub fn draw(&mut self, f: &Frame, capture: Option<&Path>) -> Result<()> {
        #[cfg(feature = "visual-tools")]
        for n in &self.counts {
            n.set(0);
        }
        anyhow::ensure!(
            f.drivers.len() <= 5,
            "Renderer supports up to five traffic vehicles"
        );
        use SurfaceError::*;
        let frame = match self.surface.get_current_texture() {
            Ok(a) => a,
            Err(Lost | Outdated) => {
                self.surface.configure(&self.d, &self.config);
                return Ok(());
            }
            Err(Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let (d, q) = (&self.d, &self.q);
        let (w, h) = (self.config.width, self.config.height);
        let aspect = w as f32 / h as f32;
        let s = -f.car.pos.z;
        self.tiles.update(d, q, s);
        self.trails.update(q, f);
        if self.shadows.quality != f.shadows {
            self.shadows = Shadows::new(d, &self.layouts.shadows, f.shadows);
        }
        let mut globals = f.globals(aspect, self.imperial);
        let mut flues = 0;
        if f.effects > 0 && f.weather.temp < 3. {
            let origins = self
                .tiles
                .values()
                .flat_map(|t| t.chimneys.into_iter().flatten())
                .filter(|p| p.distance_squared(f.camera.eye) < 152. * 152.);
            for (dst, origin) in globals.chimneys.iter_mut().zip(origins) {
                *dst = origin.extend(origin.z * 0.041).to_array();
                flues += 1;
            }
        }
        globals.instruments[2] = self.inspect_body as u8 as f32;
        let in_cabin = display::in_cabin(f);
        let mirrors = self.mirrors.as_ref().filter(|m| m.active(f));
        let backup = in_cabin && mirrors.is_some() && f.reflections && display::reversing(f);
        globals.instruments[3] = if backup { 2. } else { in_cabin as u8 as f32 };
        let face_mask = self.probe.prepare(f, &mut globals, capture.is_some());
        q.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        let size = scene_size(w, h, f.aa, d.limits().max_texture_dimension_2d);
        if self.targets.size != size {
            self.targets = Targets::new(d, size, &self.layouts, &self.sampler, &self.options);
        }
        // Keep the rear chase view off the refraction path. No second colour
        // target is allocated until the driver actually sees a wet windshield.
        let eye = f.car.body().conjugate() * (f.camera.eye - f.car.pos);
        let to_glass = f.car.body() * glam::Vec3::new(0., 1.16, -0.73) + f.car.pos - f.camera.eye;
        let wet_glass = f.car.winter.snow.glass_snow() > 0.003
            || (f.weather.temp > 0. && f.weather.precip > 0.01);
        let film = f.effects > 0
            && wet_glass
            && (in_cabin
                || (eye.length_squared() < 145.
                    && eye.y - 0.56 * eye.z > 1.33
                    && to_glass.dot(f.camera.aim - f.camera.eye) > 0.));
        if film {
            self.targets.wet.get_or_insert_with(|| {
                let t = texture(
                    d,
                    size.0,
                    size.1,
                    HDR,
                    TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
                    1,
                );
                let bg = group(
                    d,
                    &self.layouts.ui,
                    &[
                        BindingResource::TextureView(&t.create_view(&Default::default())),
                        BindingResource::Sampler(&self.sampler),
                    ],
                );
                (t, bg)
            });
        }
        let opts = [
            f.aa as f32,
            f.bloom as u8 as f32,
            1.08 + 0.29 * (1. - f.weather.day()),
            size.0 as f32 / w as f32,
        ];
        q.write_buffer(&self.options, 0, bytemuck::cast_slice(&opts));
        if !self.ui.vertices.is_empty() {
            q.write_buffer(&self.ink, 0, bytemuck::cast_slice(&self.ui.vertices));
        }
        let mut encoder = d.create_command_encoder(&Default::default());
        if let Some(time) = self.profile.as_mut() {
            time.start(d, q, capture.is_some());
        }
        let refresh = in_cabin
            && self
                .display
                .prepare(f, self.console, self.imperial, backup, capture.is_some());
        if refresh {
            self.display.render(
                &mut encoder,
                q,
                &self.pipes,
                self.external_font.as_ref().unwrap_or(&self.overlay),
                [&self.far, &self.glass],
                self.profile.as_ref().and_then(|t| t.pass(6)),
            );
        }
        let depth = |view, clear| {
            Some(RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations {
                    load: LoadOp::Clear(clear),
                    store: StoreOp::Store,
                }),
                stencil_ops: None,
            })
        };
        fn color(view: &TextureView) -> Option<RenderPassColorAttachment<'_>> {
            Some(RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })
        }
        let dir = (f.camera.aim - f.camera.eye).normalize();
        let lens = Frustum::new(&globals.relative_vp, f.car.pos);
        let visible = |t: &&Tile| t.visible(&lens);
        let cars = |pass: &mut DrawPass, model: &Geometry, range: f32, opaque: bool| {
            // From the cabin, every particle and every other car is
            // outside our glass. Composite the player's panes last.
            if opaque || !in_cabin {
                pass.set_vertex_buffer(1, self.ids.slice(..));
                model.draw(pass, 0..1);
            }
            for (i, c) in f.drivers.iter().enumerate() {
                let delta = c.pos() - f.camera.eye;
                if delta.length_squared() < range * range && lens.car(c.pos()) {
                    pass.set_vertex_buffer(1, self.ids.slice(4 * (i as u64 + 1)..));
                    let lod = if opaque && delta.length_squared() > TRAFFIC_LOD * TRAFFIC_LOD {
                        &self.far
                    } else {
                        model
                    };
                    lod.draw(pass, 0..1);
                }
            }
        };
        let p = &self.pipes;

        // Keep this in sync with the early return in scene.wgsl::shadow.
        let sun_shadows = globals.casts_shadows();
        self.spruce_mesh.prepare(
            q,
            self.tiles.values(),
            f,
            [&globals.near, &globals.far, &globals.vp],
            &lens,
            sun_shadows,
        );
        if sun_shadows {
            for j in 0..2 {
                let mut pass = self.begin(
                    &mut encoder,
                    &RenderPassDescriptor {
                        label: Some("Sun depth"),
                        color_attachments: &[],
                        depth_stencil_attachment: depth(&self.shadows.views[j], 1.),
                        ..Default::default()
                    },
                    j,
                );
                pass.set_bind_group(0, &self.scene, &[]);
                pass.set_pipeline(&p.shadows[j]);
                let range = if j == 0 { 52. } else { 124. };
                // At a 1.66 cm shadow texel the exterior LOD preserves the
                // outline. Include traffic behind the camera casting ahead.
                pass.set_vertex_buffer(1, self.ids.slice(..));
                self.far.draw(&mut pass, 0..1);
                for (i, c) in f.drivers.iter().enumerate() {
                    if c.pos().distance_squared(f.car.pos) < range * range {
                        pass.set_vertex_buffer(1, self.ids.slice(4 * (i as u64 + 1)..));
                        self.far.draw(&mut pass, 0..1);
                    }
                }
                let tiles = self.tiles.values().filter(|t| (t.center - s).abs() < range);
                for t in tiles.clone() {
                    t.land.draw(&mut pass, 0..1);
                }
                if f.textures {
                    pass.set_pipeline(&p.conifer_depth[j]);
                    self.spruce_mesh.draw(&mut pass, j);
                }
                pass.set_pipeline(&p.trees[j]);
                for t in tiles {
                    t.draw_trees(&mut pass);
                }
            }
        }
        if globals.casts_lamps() {
            let mut pass = self.begin(
                &mut encoder,
                &RenderPassDescriptor {
                    label: Some("Low beam depth atlas"),
                    color_attachments: &[],
                    depth_stencil_attachment: depth(&self.shadows.lamps, 1.),
                    ..Default::default()
                },
                5,
            );
            pass.set_bind_group(0, &self.scene, &[]);
            let (w, h) = self.shadows.lamp_size;
            for lens in 0..2 {
                if globals.lamp_state[lens] <= 0. {
                    continue;
                }
                pass.set_viewport(lens as f32 * w as f32, 0., w as f32, h as f32, 0., 1.);
                pass.set_pipeline(&p.lamps[lens]);
                pass.set_vertex_buffer(1, self.ids.slice(..));
                // Render just the roadway, rails, signs and traffic. No
                // self-shadow from the player's bumper or cockpit.
                let beam = Frustum::new(&globals.lamps[lens], f.car.pos);
                let reach = if f.optics.high > 0.001 { 176. } else { 126. };
                for t in self
                    .tiles
                    .values()
                    .filter(|t| (t.center - s).abs() < reach + 24. && t.visible(&beam))
                {
                    t.land.draw(&mut pass, 0..1);
                }
                for (i, c) in f.drivers.iter().enumerate() {
                    let delta = c.pos() - f.car.pos;
                    if delta.length_squared() < reach * reach && beam.car(c.pos()) {
                        pass.set_vertex_buffer(1, self.ids.slice(4 * (i as u64 + 1)..));
                        self.far.draw(&mut pass, 0..1);
                    }
                }
            }
        }
        if let Some(m) = mirrors {
            m.render(self, &mut encoder, f, &globals);
        }
        self.probe
            .render(self, &mut encoder, f, &globals, face_mask);
        {
            let mut pass = self.begin_part(
                &mut encoder,
                &RenderPassDescriptor {
                    label: Some("Linear HDR"),
                    color_attachments: &[color(&self.targets.hdr)],
                    depth_stencil_attachment: depth(&self.targets.z, 0.),
                    ..Default::default()
                },
                2,
                face_mask == 0,
                !film,
            );
            pass.set_bind_group(0, &self.scene, &[]);
            pass.set_bind_group(1, &self.shadows.binding, &[]);
            pass.set_pipeline(&p.solid);
            cars(&mut pass, &self.body, 145., true);
            pass.set_vertex_buffer(1, self.ids.slice(..));
            self.details.draw(&mut pass, 0..1);
            for t in self.tiles.values().filter(visible) {
                t.land.draw(&mut pass, 0..1);
            }
            if f.textures {
                pass.set_pipeline(&p.conifer);
                self.spruce_mesh.draw(&mut pass, 2);
            }
            pass.set_pipeline(&p.tree);
            for t in self.tiles.values().filter(visible) {
                t.draw_trees(&mut pass);
            }
            pass.set_pipeline(&p.summit);
            pass.set_vertex_buffer(1, self.ids.slice(..));
            self.mountains
                .draw_range(&mut pass, dir, aspect, f.camera.fov);
            pass.set_pipeline(&p.sky);
            pass.draw(0..3, 0..1);
            if flues > 0 {
                pass.set_pipeline(&p.smoke);
                pass.draw(0..6, 0..flues * 34);
            }
            pass.set_pipeline(&p.trail);
            self.trails.draw(&mut pass);
            pass.set_pipeline(&p.glass);
            cars(&mut pass, &self.glass, 145., false);
            if !self.inspect_body
                && (f.weather.cover > 0.08 || (f.weather.temp > 0. && f.weather.precip > 0.1))
                && !f.drivers.is_empty()
            {
                pass.set_pipeline(&p.spray);
                pass.draw(0..6, 0..9 * (48 + 44 * f.effects as u32));
            }
            if !self.inspect_body
                && ((f.car.hit.strength > 0. && f.car.hit.age < 1.65) || f.car.scrape > 0.)
            {
                pass.set_pipeline(&p.debris);
                pass.draw(0..6, 0..(84 + 54 * f.effects as u32));
            }
            pass.set_pipeline(&p.snow);
            pass.draw(
                0..6,
                0..(f.weather.precip * (4500. + 7500. * f.effects as f32)) as u32,
            );
            if in_cabin {
                pass.set_pipeline(&p.glass);
                pass.set_vertex_buffer(1, self.ids.slice(..));
                self.glass.draw(&mut pass, 0..1);
            }
        }
        if film && let Some((image, background)) = &self.targets.wet {
            encoder.copy_texture_to_texture(
                self.targets.hdr_src.as_image_copy(),
                image.as_image_copy(),
                image.size(),
            );
            let mut pass = self.begin_part(
                &mut encoder,
                &RenderPassDescriptor {
                    label: Some("Windshield refraction"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &self.targets.hdr,
                        resolve_target: None,
                        depth_slice: None,
                        ops: Operations {
                            load: LoadOp::Load,
                            store: StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                        view: &self.targets.z,
                        depth_ops: Some(Operations {
                            load: LoadOp::Load,
                            store: StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                },
                2,
                false,
                true,
            );
            pass.set_pipeline(&p.pane);
            pass.set_bind_group(0, &self.scene, &[]);
            pass.set_bind_group(1, &self.shadows.binding, &[]);
            pass.set_bind_group(2, background, &[]);
            pass.set_vertex_buffer(1, self.ids.slice(..));
            self.glass.draw(&mut pass, 0..1);
        }
        if f.bloom {
            for (i, dst) in self.targets.bloom.iter().enumerate() {
                let mut pass = self.begin_part(
                    &mut encoder,
                    &RenderPassDescriptor {
                        label: Some("HDR bloom"),
                        color_attachments: &[color(dst)],
                        ..Default::default()
                    },
                    3,
                    i == 0,
                    false,
                );
                pass.set_pipeline(&p.bloom[i.min(1)]);
                pass.set_bind_group(0, &self.targets.sources[i], &[]);
                pass.draw(0..3, 0..1);
            }
        }
        let present = |encoder: &mut CommandEncoder, view: &TextureView| {
            let mut pass = self.begin_part(
                encoder,
                &RenderPassDescriptor {
                    label: Some("Grade + HUD"),
                    color_attachments: &[color(view)],
                    ..Default::default()
                },
                3,
                !f.bloom,
                true,
            );
            pass.set_pipeline(&p.post);
            pass.set_bind_group(0, &self.targets.post, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&p.hud);
            pass.set_bind_group(0, self.external_font.as_ref().unwrap_or(&self.overlay), &[]);
            pass.set_vertex_buffer(0, self.ink.slice(..));
            pass.draw(0..self.ui.vertices.len() as u32, 0..1);
        };
        present(
            &mut encoder,
            &frame.texture.create_view(&Default::default()),
        );
        let stride = (4 * w).div_ceil(256) * 256;
        let readback = capture.map(|path| {
            let t = texture(
                d,
                w,
                h,
                self.config.format,
                TextureUsages::COPY_SRC | TextureUsages::RENDER_ATTACHMENT,
                1,
            );
            present(&mut encoder, &t.create_view(&Default::default()));
            let dst = buffer(d, u64::from(stride * h), BufferUsages::MAP_READ);
            encoder.copy_texture_to_buffer(
                t.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &dst,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(stride),
                        rows_per_image: None,
                    },
                },
                t.size(),
            );
            (dst, path)
        });
        if let Some(time) = &self.profile {
            time.resolve(
                &mut encoder,
                sun_shadows,
                mirrors.is_some(),
                globals.casts_lamps(),
                refresh,
            );
        }
        q.submit([encoder.finish()]);
        if let Some(time) = &mut self.profile {
            time.submit();
        }
        frame.present();
        self.has_presented = true;
        if let Some((b, path)) = readback {
            let (tx, rx) = std::sync::mpsc::channel();
            b.slice(..).map_async(MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            d.poll(PollType::wait_indefinitely())?;
            rx.recv()??;
            let data = b.slice(..).get_mapped_range();
            let mut rgba: Vec<_> = data
                .chunks_exact(stride as usize)
                .flat_map(|row| row[..4 * w as usize].iter().copied())
                .collect();
            if self.config.format == TextureFormat::Bgra8Unorm {
                for pixel in rgba.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            image::save_buffer(path, &rgba, w, h, image::ColorType::Rgba8)?;
            eprintln!("Capture: {}", path.display());
        }
        Ok(())
    }
}
