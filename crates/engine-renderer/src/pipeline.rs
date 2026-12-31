use super::{DEPTH, HDR, ui::Ink};
use engine_scene::{Tree, Vertex};
use std::mem::size_of;
use wgpu::*;
const MESH_ATTR: [VertexAttribute; 5] =
    vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x4,4=>Float32x2];
const TREE_ATTR: [VertexAttribute; 2] = vertex_attr_array![0=>Float32x4,1=>Float32x4];
const UI_ATTR: [VertexAttribute; 3] = vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4];
pub struct Layouts {
    pub scene: BindGroupLayout,
    pub shadows: BindGroupLayout,
    pub post: BindGroupLayout,
    pub ui: BindGroupLayout,
}
impl Layouts {
    pub fn new(device: &Device) -> Self {
        let uniform = BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let image = |sample_type| BindingType::Texture {
            sample_type,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let tex = image(TextureSampleType::Float { filterable: true });
        let depth = image(TextureSampleType::Depth);
        let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
        let make = |types: &[BindingType]| {
            device.create_bind_group_layout(&BindGroupLayoutDescriptor {
                label: None,
                entries: &types
                    .iter()
                    .enumerate()
                    .map(|(i, &ty)| BindGroupLayoutEntry {
                        binding: i as u32,
                        visibility: ShaderStages::VERTEX_FRAGMENT,
                        ty,
                        count: None,
                    })
                    .collect::<Vec<_>>(),
            })
        };
        Self {
            scene: make(&[
                uniform,
                tex,
                sampler,
                tex,
                BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::D2Array,
                    multisampled: false,
                },
                sampler,
                tex, // In-car display, rendered before the world pass.
                tex, // Existing HDR rear image, also used in reverse.
                BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension: TextureViewDimension::Cube,
                    multisampled: false,
                },
            ]),
            shadows: make(&[
                depth,
                depth,
                BindingType::Sampler(SamplerBindingType::Comparison),
                depth,
            ]),
            post: make(&[tex, sampler, uniform, tex, tex, tex]),
            ui: make(&[tex, sampler]),
        }
    }
}
pub fn group(device: &Device, layout: &BindGroupLayout, items: &[BindingResource]) -> BindGroup {
    device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout,
        entries: &items
            .iter()
            .enumerate()
            .map(|(i, item)| BindGroupEntry {
                binding: i as u32,
                resource: item.clone(),
            })
            .collect::<Vec<_>>(),
    })
}
const CLUSTER: &str = include_str!("../../../assets/shaders/cluster.wgsl");
pub struct Pipelines {
    pub solid: RenderPipeline,
    pub glass: RenderPipeline,
    pub pane: RenderPipeline,
    pub tree: RenderPipeline,
    pub conifer: RenderPipeline,
    pub conifer_depth: [RenderPipeline; 2],
    pub sky: RenderPipeline,
    pub summit: RenderPipeline,
    pub snow: RenderPipeline,
    pub trail: RenderPipeline,
    pub spray: RenderPipeline,
    pub smoke: RenderPipeline,
    pub debris: RenderPipeline,
    pub shadows: [RenderPipeline; 2],
    pub lamps: [RenderPipeline; 2],
    pub trees: [RenderPipeline; 2],
    pub post: RenderPipeline,
    pub bloom: [RenderPipeline; 2],
    pub hud: RenderPipeline,
    pub tablet: RenderPipeline,
    pub miniatures: RenderPipeline,
}
#[test]
fn validate_embedded_wgsl() {
    use wgpu::naga::{
        front::wgsl,
        valid::{Capabilities, ValidationFlags, Validator},
    };
    for (name, source) in ["scene", "post", "ui"]
        .into_iter()
        .zip(Pipelines::sources())
        .chain([("cluster", CLUSTER)])
    {
        let module = wgsl::parse_str(source)
            .unwrap_or_else(|e| panic!("{name} shader\n{}", e.emit_to_string(source)));
        Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name} shader\n{}", e.emit_to_string(source)));
    }
}
impl Pipelines {
    fn sources() -> [&'static str; 3] {
        let scene = concat!(
            include_str!("../../../assets/shaders/scene.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/road.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/mirrors.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/conifer.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/lighting.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/summit.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/windshield.wgsl"),
            "\n",
            include_str!("../../../assets/shaders/damage.wgsl")
        );
        let post = include_str!("../../../assets/shaders/post.wgsl");
        let ui = include_str!("../../../assets/shaders/ui.wgsl");
        [scene, post, ui]
    }

    pub fn new(d: &Device, l: &Layouts, format: TextureFormat) -> Self {
        Self::compile(d, l, format, Self::sources(), false, false)
    }

    pub(super) fn compile(
        d: &Device,
        l: &Layouts,
        format: TextureFormat,
        sources: [&str; 3],
        diagnostic: bool,
        wire: bool,
    ) -> Self {
        let module = |name, src: &str| {
            d.create_shader_module(ShaderModuleDescriptor {
                label: Some(name),
                source: ShaderSource::Wgsl(src.into()),
            })
        };
        let world = module("scene", sources[0]);
        let post = module("post", sources[1]);
        let ui = module("ui", sources[2]);
        let cluster = module("cluster", CLUSTER);
        let attributes = vertex_attr_array![5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4];
        let layout = |ls: &[&BindGroupLayout]| {
            d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: ls,
                push_constant_ranges: &[],
            })
        };
        let main = layout(&[&l.scene, &l.shadows]);
        let wet = layout(&[&l.scene, &l.shadows, &l.ui]);
        let shadow = layout(&[&l.scene]);
        let screen = layout(&[&l.post]);
        let overlay = layout(&[&l.ui]);
        let ids = vertex_attr_array![5=>Uint32];
        let mesh = [
            VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: &MESH_ATTR,
            },
            VertexBufferLayout {
                array_stride: 4,
                step_mode: VertexStepMode::Instance,
                attributes: &ids,
            },
        ];
        let roots = vertex_attr_array![5=>Float32x4,6=>Float32x4];
        let conifer = [
            mesh[0].clone(),
            VertexBufferLayout {
                array_stride: size_of::<Tree>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &roots,
            },
        ];
        let tree = [VertexBufferLayout {
            array_stride: size_of::<Tree>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &TREE_ATTR,
        }];
        let trail = [VertexBufferLayout {
            array_stride: size_of::<super::trails::Strip>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &TREE_ATTR,
        }];
        let hud = [VertexBufferLayout {
            array_stride: size_of::<Ink>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &UI_ATTR,
        }];
        let build = |module: &ShaderModule,
                     layout: &PipelineLayout,
                     vs: &str,
                     fs: Option<&str>,
                     buffers: &[VertexBufferLayout],
                     color: Option<TextureFormat>,
                     blend: bool,
                     depth: bool| {
            let fs = match (diagnostic, fs) {
                (true, Some("surface")) => Some("inspect_mesh"),
                (true, Some("branches")) => Some("inspect_tree"),
                (true, Some("needles")) => Some("inspect_conifer"),
                (true, Some("sky")) => Some("inspect_sky"),
                (true, Some("grade")) => Some("inspect_blit"),
                _ => fs,
            };
            let targets: Vec<_> = color
                .map(|format| {
                    Some(ColorTargetState {
                        format,
                        blend: blend.then_some(BlendState::ALPHA_BLENDING),
                        write_mask: ColorWrites::ALL,
                    })
                })
                .into_iter()
                .collect();
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(layout),
                vertex: VertexState {
                    module,
                    entry_point: Some(vs),
                    buffers,
                    compilation_options: Default::default(),
                },
                fragment: fs.map(|f| FragmentState {
                    module,
                    entry_point: Some(f),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                primitive: PrimitiveState {
                    polygon_mode: if wire && matches!(vs, "vs" | "conifer" | "summit") {
                        PolygonMode::Line
                    } else {
                        PolygonMode::Fill
                    },
                    ..Default::default()
                },
                depth_stencil: depth.then_some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: !blend && vs != "fullscreen",
                    // Camera passes use reversed Z. The light maps and
                    // their comparison sampler retain forward Z.
                    depth_compare: if vs == "hud" {
                        CompareFunction::Always
                    } else if color.is_some() {
                        CompareFunction::GreaterEqual
                    } else {
                        CompareFunction::LessEqual
                    },
                    stencil: StencilState::default(),
                    bias: if color.is_none() {
                        DepthBiasState {
                            constant: 2,
                            slope_scale: 1.55,
                            clamp: 0.,
                        }
                    } else {
                        Default::default()
                    },
                }),
                multisample: MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        Self {
            solid: build(
                &world,
                &main,
                "vs",
                Some("surface"),
                &mesh,
                Some(HDR),
                false,
                true,
            ),
            pane: build(
                &world,
                &wet,
                "vs",
                Some("pane_film"),
                &mesh,
                Some(HDR),
                true,
                true,
            ),
            glass: build(
                &world,
                &main,
                "vs",
                Some("surface"),
                &mesh,
                Some(HDR),
                true,
                true,
            ),
            conifer: build(
                &world,
                &main,
                "conifer",
                Some("needles"),
                &conifer,
                Some(HDR),
                false,
                true,
            ),
            conifer_depth: ["conifer0", "conifer1"].map(|v| {
                build(
                    &world,
                    &shadow,
                    v,
                    Some("branch_cut"),
                    &conifer,
                    None,
                    false,
                    true,
                )
            }),
            tree: build(
                &world,
                &main,
                "tree",
                Some("branches"),
                &tree,
                Some(HDR),
                false,
                true,
            ),
            summit: build(
                &world,
                &main,
                "summit",
                Some("granite"),
                &mesh,
                Some(HDR),
                false,
                true,
            ),
            sky: build(
                &world,
                &main,
                "fullscreen",
                Some("sky"),
                &[],
                Some(HDR),
                false,
                true,
            ),
            trail: build(
                &world,
                &main,
                "tracks",
                Some("tread"),
                &trail,
                Some(HDR),
                true,
                true,
            ),
            smoke: build(
                &world,
                &main,
                "chimney",
                Some("snow"),
                &[],
                Some(HDR),
                true,
                true,
            ),
            spray: build(
                &world,
                &main,
                "spray",
                Some("snow"),
                &[],
                Some(HDR),
                true,
                true,
            ),
            debris: build(
                &world,
                &main,
                "debris",
                Some("shard"),
                &[],
                Some(HDR),
                true,
                true,
            ),
            snow: build(
                &world,
                &main,
                "flake",
                Some("snow"),
                &[],
                Some(HDR),
                true,
                true,
            ),
            lamps: ["depth_left", "depth_right"]
                .map(|v| build(&world, &shadow, v, None, &mesh, None, false, true)),
            shadows: ["depth0", "depth1"]
                .map(|v| build(&world, &shadow, v, None, &mesh, None, false, true)),
            trees: ["tree0", "tree1"]
                .map(|v| build(&world, &shadow, v, Some("cutout"), &tree, None, false, true)),
            bloom: ["bright", "downsample"].map(|entry| {
                build(
                    &post,
                    &overlay,
                    "screen",
                    Some(entry),
                    &[],
                    Some(HDR),
                    false,
                    false,
                )
            }),
            post: build(
                &post,
                &screen,
                "screen",
                Some("grade"),
                &[],
                Some(format),
                false,
                false,
            ),
            tablet: build(
                &ui,
                &overlay,
                "hud",
                Some("ink"),
                &hud,
                Some(format),
                true,
                true,
            ),
            miniatures: build(
                &cluster,
                &overlay,
                "project_car",
                Some("shade_car"),
                &[
                    mesh[0].clone(),
                    VertexBufferLayout {
                        array_stride: size_of::<super::display::Instance>() as u64,
                        step_mode: VertexStepMode::Instance,
                        attributes: &attributes,
                    },
                ],
                Some(format),
                false,
                true,
            ),
            hud: build(
                &ui,
                &overlay,
                "hud",
                Some("ink"),
                &hud,
                Some(format),
                true,
                false,
            ),
        }
    }
}
