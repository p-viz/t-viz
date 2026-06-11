use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline;
use crate::renderer::{RenderConfig, ShaderUniforms, RenderGraph, RenderGraphNode, NodeInput, PassLoadOp, FullscreenQuadDraw, CompositeGridDraw, RenderGraphDraw};
use crate::shaders::isf::IsfMetadata;
use crate::shaders::ShaderToyMetadata;
use crate::shaders::math_engine::{MathEngine, WarpVertex, GeometryVertex, DynamicDrawCall};
use super::VisualEffect;
use crate::vis::{isf_uniform, bind_group, GeometryPipelines, MilkDropPipelines};
use bytemuck::cast_slice;
use bytemuck::Zeroable;
use std::borrow::Cow;
use std::sync::{Arc, Mutex};
use wgpu::util::DeviceExt;

/// Holds MilkDrop noise texture resources.
/// vol_hq is a 2D atlas (1024x32) with 32 tiles of 32x32 in a single row,
/// each tile representing one z-slice of the 3D noise volume.
struct NoiseTextures {
    lq: (wgpu::Texture, wgpu::TextureView),
    mq: (wgpu::Texture, wgpu::TextureView),
    hq: (wgpu::Texture, wgpu::TextureView),
    vol_hq: (wgpu::Texture, wgpu::TextureView),
}

pub struct MilkDropDecayDraw {
    pub decay_factor: Arc<std::sync::atomic::AtomicU32>,
}

impl RenderGraphDraw for MilkDropDecayDraw {
    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, _features: &AudioFeatures) {
        let decay = f32::from_bits(self.decay_factor.load(std::sync::atomic::Ordering::Relaxed));
        pass.set_blend_constant(wgpu::Color {
            r: decay as f64,
            g: decay as f64,
            b: decay as f64,
            a: decay as f64,
        });
        pass.draw(0..3, 0..1);
    }
}

pub struct MilkDropVideoEchoDraw;

impl RenderGraphDraw for MilkDropVideoEchoDraw {
    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, _features: &AudioFeatures) {
        pass.draw(0..3, 0..1);
    }
}

pub struct MilkDropGeometryDraw {
    pub geom_draw_calls: Arc<Mutex<Vec<DynamicDrawCall>>>,
    pub geom_pipelines: Arc<GeometryPipelines>,
    pub geom_vertex_buffer: Arc<wgpu::Buffer>,
}

impl RenderGraphDraw for MilkDropGeometryDraw {
    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, _features: &AudioFeatures) {
        let draw_calls = self.geom_draw_calls.lock().unwrap_or_else(|e| e.into_inner());
        if draw_calls.is_empty() { return; }
        
        pass.set_vertex_buffer(0, self.geom_vertex_buffer.slice(..));
        
        for draw in &*draw_calls {
            if draw.vertex_count == 0 { continue; }
            let pipeline = match draw.pipeline_type.as_str() {
                "shape_fill" => Some(&self.geom_pipelines.shape_fill_pipeline),
                "shape_fill_additive" => Some(&self.geom_pipelines.shape_fill_additive_pipeline),
                "line" => Some(&self.geom_pipelines.line_pipeline),
                "line_additive" => Some(&self.geom_pipelines.line_additive_pipeline),
                "point" => Some(&self.geom_pipelines.point_pipeline),
                "point_additive" => Some(&self.geom_pipelines.point_additive_pipeline),
                "border" => Some(&self.geom_pipelines.border_pipeline),
                "border_additive" => Some(&self.geom_pipelines.border_additive_pipeline),
                _ => None,
            };
            if let Some(pipe) = pipeline {
                pass.set_pipeline(pipe);
                pass.draw(draw.vertex_offset..(draw.vertex_offset + draw.vertex_count), 0..1);
            }
        }
    }
}

pub struct MilkDropWarpDraw {
    pub vertex_buffer: Arc<wgpu::Buffer>,
    pub vertex_count: Arc<std::sync::atomic::AtomicU32>,
}

impl RenderGraphDraw for MilkDropWarpDraw {
    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, _features: &AudioFeatures) {
        let count = self.vertex_count.load(std::sync::atomic::Ordering::Relaxed);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.draw(0..count, 0..1);
    }
}

pub struct MilkDropBorderDraw {
    pub vertex_buffer: Arc<wgpu::Buffer>,
}

impl RenderGraphDraw for MilkDropBorderDraw {
    fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>, _features: &AudioFeatures) {
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.draw(0..24, 0..1);
    }
}

pub struct DynamicEffect {
    name: String,
    pipeline: Option<wgpu::RenderPipeline>,
    bind_group: Option<wgpu::BindGroup>,
    bind_group_layout: Option<wgpu::BindGroupLayout>,
    uniform_buffer: Option<wgpu::Buffer>,
    storage_buffer: Option<wgpu::Buffer>,
    uniforms: ShaderUniforms,
    wgsl_source: String,
    dummy_texture: Option<wgpu::Texture>,
    sampler: Option<wgpu::Sampler>,
    isf_metadata: Option<IsfMetadata>,
    #[allow(dead_code)]
    shadertoy_metadata: Option<ShaderToyMetadata>,
    isf_uniform_buffer: Option<wgpu::Buffer>,
    isf_uniform_data: Vec<u8>,
    render_graph: RenderGraph,

    // Math Engine & MilkDrop fields
    math_engine: Option<MathEngine>,
    milkdrop_uniform_buffer: Option<wgpu::Buffer>,
    vertex_buffer: Option<Arc<wgpu::Buffer>>,
    mesh_vertex_count: u32,

    // Custom shape and wave rendering fields (pipeline groups)
    geom_vertex_buffer: Option<Arc<wgpu::Buffer>>,
    geom_draw_calls: Vec<DynamicDrawCall>,
    geom_pipelines: Option<Arc<GeometryPipelines>>,

    // Decay factor
    decay_factor: f32,

    // Border vertex buffer (outer + inner border ring, 16 vertices updated per frame)
    border_vertex_buffer: Option<Arc<wgpu::Buffer>>,

    // MilkDrop multi-pass pipelines (grouped)
    milkdrop_pipelines: Option<MilkDropPipelines>,

    // Warp & Composite bind groups (recreated at runtime)
    warp_bind_group: Option<wgpu::BindGroup>,
    composite_bind_group: Option<wgpu::BindGroup>,

    // Warp & Composite shader sources (multi-pass)
    warp_wgsl_source: Option<String>,
    composite_wgsl_source: Option<String>,
    /// D-02: per_pixel fragment shader source (WGSL). None for presets
    /// that don't declare per_pixel_* equations.
    per_pixel_wgsl_source: Option<String>,

    // Shared state for MilkDrop RenderGraph nodes
    milkdrop_decay_factor: Arc<std::sync::atomic::AtomicU32>,
    milkdrop_geom_draw_calls: Arc<Mutex<Vec<DynamicDrawCall>>>,
    milkdrop_warp_vertex_count: Arc<std::sync::atomic::AtomicU32>,

    // Noise textures for MilkDrop presets (spectrum-driven, updated per-frame)
    noise_textures: Option<NoiseTextures>,
    noise_initialized: bool,

    // Composite pass 32x24 grid mesh
    composite_vertex_buffer: Option<Arc<wgpu::Buffer>>,
    composite_index_buffer: Option<Arc<wgpu::Buffer>>,
    composite_index_count: u32,

    // Blur textures (blur1/blur2/blur3 at 1/2, 1/4, 1/8 resolution)
    blur_textures: Vec<Option<(wgpu::Texture, wgpu::TextureView)>>,
    blur_pipeline: Option<wgpu::RenderPipeline>,

    // Random textures (rand00-rand15, 16 × 64x64 noise tiles)
    rand_textures: Vec<Option<(wgpu::Texture, wgpu::TextureView)>>,

    // CPU copy of composite vertices to update per-frame color without corrupting geometry
    composite_vertices: Vec<[f32; 10]>,
    has_custom_warp: bool,
}

impl DynamicEffect {
    pub fn new(
        name: impl Into<String>,
        wgsl_source: String,
        isf_metadata: Option<IsfMetadata>,
        shadertoy_metadata: Option<ShaderToyMetadata>,
        math_engine: Option<MathEngine>,
        warp_wgsl_source: Option<String>,
        composite_wgsl_source: Option<String>,
        per_pixel_wgsl_source: Option<String>,
        has_custom_warp: bool,
    ) -> Self {
        Self {
            name: name.into(),
            pipeline: None,
            bind_group: None,
            bind_group_layout: None,
            uniform_buffer: None,
            storage_buffer: None,
            uniforms: ShaderUniforms::zeroed(),
            wgsl_source,
            dummy_texture: None,
            sampler: None,
            isf_metadata,
            shadertoy_metadata,
            isf_uniform_buffer: None,
            isf_uniform_data: Vec::new(),
            render_graph: RenderGraph::new(),
            math_engine,
            milkdrop_uniform_buffer: None,
            vertex_buffer: None,
            mesh_vertex_count: 0,
            geom_vertex_buffer: None,
            geom_draw_calls: Vec::new(),
            geom_pipelines: None,
            decay_factor: 1.0,
            border_vertex_buffer: None,
            milkdrop_pipelines: None,
            warp_bind_group: None,
            composite_bind_group: None,
            warp_wgsl_source,
            composite_wgsl_source,
            per_pixel_wgsl_source,
            milkdrop_decay_factor: Arc::new(std::sync::atomic::AtomicU32::new(1.0f32.to_bits())),
            milkdrop_geom_draw_calls: Arc::new(Mutex::new(Vec::new())),
            milkdrop_warp_vertex_count: Arc::new(std::sync::atomic::AtomicU32::new(0)),
            noise_textures: None,
            noise_initialized: false,
            composite_vertex_buffer: None,
            composite_index_buffer: None,
            composite_index_count: 0,
            blur_textures: vec![None, None, None],
            blur_pipeline: None,
            rand_textures: (0..16).map(|_| None).collect(),
            composite_vertices: Vec::new(),
            has_custom_warp,
        }
    }
}

impl VisualEffect for DynamicEffect {
    fn name(&self) -> &str {
        &self.name
    }

    fn init(&mut self, device: &wgpu::Device, config: &RenderConfig) {
        let mut layout_entries = vec![
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    // read_write so naga's GLSL `buffer` → WGSL
                    // `var<storage, read_write>` matches the layout.
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ];

        // ISF uniform buffer at binding 2
        if let Some(ref metadata) = self.isf_metadata {
            let isf_buffer_size = isf_uniform::calculate_isf_buffer_size(&metadata.inputs);
            if isf_buffer_size > 0 {
                let isf_min_size = wgpu::BufferAddress::from(isf_buffer_size as u32);
                
                layout_entries.push(wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(isf_min_size),
                    },
                    count: None,
                });
                
                // Create ISF uniform buffer
                self.isf_uniform_data = isf_uniform::create_isf_uniform_data(&metadata.inputs);
                self.isf_uniform_buffer = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(&format!("{} ISF Uniforms", self.name)),
                    contents: &self.isf_uniform_data,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                }));
            }
        }

        // Feedback texture binding 3 and sampler binding 24
        layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        layout_entries.push(wgpu::BindGroupLayoutEntry {
            binding: 24,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });

        // MilkDrop q1..q32 storage at binding 25
        // D-03 q-var refactor: declared as a read_write storage buffer
        // (WGSL `var<storage, read_write>`) so the warp shader can assign
        // to `q_vars.qN` directly. A uniform buffer would be read-only
        // and naga would reject `q_vars.q1 = expr` with InvalidStorePointer.
        if self.math_engine.is_some() {
            layout_entries.push(wgpu::BindGroupLayoutEntry {
                binding: 25,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    // D-02: 44 floats = 176 bytes (q1..q32 + dx/dy/cx/cy/sx/sy/warp/zoom/rot + echo_zoom/echo_alpha/echo_orient).
                    // Matches the WGSL struct layout in milkdrop_template.wgsl.in and the
                    // GLSL `buffer MilkDropUniforms` block in the preamble.
                    min_binding_size: wgpu::BufferSize::new(176),
                },
                count: None,
            });

            // D-02: Initialize MilkDrop q1..q32 + per_pixel system var storage
            // buffer. Total size 44 floats = 176 bytes. The CPU per_frame
            // writes to this buffer once per frame; the GPU per_pixel pass
            // overwrites dx/dy/cx/cy/sx/sy/warp/zoom/rot, and the GPU warp
            // pass reads them — single source of truth, no stack-local copies.
            let mut q_data = [0.0f32; 44];
            // Default values for per_pixel system vars (match project-m semantics)
            q_data[32] = crate::config::get_milkdrop_default("dx") as f32;
            q_data[33] = crate::config::get_milkdrop_default("dy") as f32;
            q_data[34] = crate::config::get_milkdrop_default("cx") as f32;
            q_data[35] = crate::config::get_milkdrop_default("cy") as f32;
            q_data[36] = crate::config::get_milkdrop_default("sx") as f32;
            q_data[37] = crate::config::get_milkdrop_default("sy") as f32;
            q_data[38] = crate::config::get_milkdrop_default("warp") as f32;
            q_data[39] = crate::config::get_milkdrop_default("zoom") as f32;
            q_data[40] = crate::config::get_milkdrop_default("rot") as f32;
            q_data[41] = crate::config::get_milkdrop_default("fvideoechozoom") as f32;
            q_data[42] = crate::config::get_milkdrop_default("fvideoechoalpha") as f32;
            q_data[43] = crate::config::get_milkdrop_default("nvideoechoorientation") as f32;
            self.milkdrop_uniform_buffer = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} MilkDrop QVars Storage", self.name)),
                contents: bytemuck::cast_slice(&q_data),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            }));

            // D-02: Allocate vertex buffer for a fullscreen quad (6 vertices).
            // The warp pass now uses a fullscreen quad instead of a 32x24
            // grid mesh — per_pixel runs as a true fragment-shader pass and
            // the warp fragment shader reads per_pixel writes from q_vars
            // to displace the UV per pixel.
            let dummy_mesh = vec![WarpVertex { position: [0.0, 0.0], uv: [0.0, 0.0] }; 6];
            self.vertex_buffer = Some(Arc::new(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} Mesh Vertex Buffer", self.name)),
                contents: bytemuck::cast_slice(&dummy_mesh),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            })));
            self.mesh_vertex_count = 6;

            // Allocate a large vertex buffer for custom geometry (e.g. 65536 vertices)
            let dummy_geom = vec![GeometryVertex { position: [0.0, 0.0], color: [0.0, 0.0, 0.0, 0.0] }; 65536];
            self.geom_vertex_buffer = Some(Arc::new(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} Geometry Vertex Buffer", self.name)),
                contents: bytemuck::cast_slice(&dummy_geom),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            })));

            // Create geometry pipelines (shape_fill, line, point with standard + additive blend)
            self.geom_pipelines = Some(Arc::new(GeometryPipelines::new(device, config.texture_format)));

            // Create border vertex buffer (48 vertices × 6 floats = 288 floats)
            let dummy_border = vec![0.0f32; 288]; // 48 vertices × 6 floats
            self.border_vertex_buffer = Some(Arc::new(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} Border Vertex Buffer", self.name)),
                contents: bytemuck::cast_slice(&dummy_border),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            })));

            // Create noise textures for MilkDrop presets
            let lq_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Noise LQ Texture"),
                size: wgpu::Extent3d { width: 256, height: 256, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let mq_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Noise MQ Texture"),
                size: wgpu::Extent3d { width: 256, height: 256, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let hq_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Noise HQ Texture"),
                size: wgpu::Extent3d { width: 256, height: 256, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let vol_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Noise Vol Atlas Texture"),
                // 1024x32 atlas: 32 tiles of 32x32 in a single row,
                // each tile is one z-slice of the 3D noise volume.
                size: wgpu::Extent3d { width: 1024, height: 32, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let lq_view = lq_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let mq_view = mq_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let hq_view = hq_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let vol_view = vol_tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.noise_textures = Some(NoiseTextures {
                lq: (lq_tex, lq_view),
                mq: (mq_tex, mq_view),
                hq: (hq_tex, hq_view),
                vol_hq: (vol_tex, vol_view),
            });
        }

        // iChannel bindings: textures at 4+2N, samplers at 5+2N for N=0..9
        for n in 0..10 {
            let tex_binding = 4 + n * 2;
            let samp_binding = 4 + n * 2 + 1;
            layout_entries.push(wgpu::BindGroupLayoutEntry {
                binding: tex_binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            });
            layout_entries.push(wgpu::BindGroupLayoutEntry {
                binding: samp_binding,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            });
}

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(&format!("{} BGL", self.name)),
                entries: &layout_entries,
            });
        self.bind_group_layout = Some(bind_group_layout);

        self.uniform_buffer = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} Uniforms", self.name)),
                contents: cast_slice(&[self.uniforms]),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }),
        );

        self.storage_buffer = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} FFT Storage", self.name)),
                contents: bytemuck::cast_slice(&[0.0f32; 512]),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            }),
        );

        // Create dummy texture for unused iChannel slots
        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Dummy iChannel Texture"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = pipeline::create_linear_sampler(device);
        self.dummy_texture = Some(dummy_tex);
        self.sampler = Some(sampler);

        // Recreate default bind groups
        let dummy_view = bind_group::dummy_view_helper(&self.dummy_texture);
        if self.math_engine.is_some() {
            let (warp_bg, comp_bg) = bind_group::recreate_bind_groups_milkdrop(
                device,
                self.bind_group_layout.as_ref().expect("bind_group_layout: set in init()"),
                self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
                self.storage_buffer.as_ref().expect("storage_buffer: set in init()"),
                self.isf_uniform_buffer.as_ref(),
                self.milkdrop_uniform_buffer.as_ref(),
                self.sampler.as_ref().expect("sampler: set in init()"),
                &self.dummy_texture,
                &self.blur_textures,
                &self.rand_textures,
                &dummy_view,
                &dummy_view,
                &dummy_view,
                &self.name,
            );
            self.warp_bind_group = Some(warp_bg);
            self.composite_bind_group = Some(comp_bg);
        } else {
            self.bind_group = Some(bind_group::recreate_bind_group(
                device,
                self.bind_group_layout.as_ref().expect("bind_group_layout: set in init()"),
                self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
                self.storage_buffer.as_ref().expect("storage_buffer: set in init()"),
                self.isf_uniform_buffer.as_ref(),
                self.milkdrop_uniform_buffer.as_ref(),
                self.sampler.as_ref().expect("sampler: set in init()"),
                &self.dummy_texture,
                &dummy_view,
                &dummy_view,
                &self.name,
            ));
        }

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(&format!("{} Pipeline Layout", self.name)),
            bind_group_layouts: &[self.bind_group_layout.as_ref().expect("bind_group_layout: set in init()")],
            push_constant_ranges: &[],
        });

        if self.math_engine.is_some() && self.warp_wgsl_source.is_some() {
            self.milkdrop_pipelines = Some(MilkDropPipelines::new(
                device,
                config.texture_format,
                &pipeline_layout,
                self.warp_wgsl_source.as_ref().expect("warp_wgsl_source: set in init() for MilkDrop"),
                self.composite_wgsl_source.as_ref().expect("composite_wgsl_source: set in init() for MilkDrop"),
                self.per_pixel_wgsl_source.as_deref(),
            ));

            // Generate the 32x24 composite grid mesh matching projectM's layout.
            // Each vertex has position, UV, and polar coords (rad, ang).
            self.generate_composite_grid_mesh(device, config);

            // Create blur pipeline and textures (blur1/blur2/blur3).
            // Gracefully skip if GPU doesn't support the pipeline.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.init_blur(device, config, &pipeline_layout);
            }));

            // Create random noise texture atlas (256x256 with 4x4 tiles).
            // Gracefully skip if GPU doesn't support 28+ binding layout entries.
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                self.init_rand_textures(device);
            }));
        } else {
            let vs_module = device.create_shader_module(wgpu::include_wgsl!("shaders/fullscreen_quad.wgsl"));
            let fs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("{} Shader", self.name)),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(self.wgsl_source.clone())),
            });

            self.pipeline = Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("{} Pipeline", self.name)),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &vs_module,
                    entry_point: "vs_main",
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &fs_module,
                    entry_point: "fs_main",
                    targets: &[Some(wgpu::ColorTargetState {
                        format: config.texture_format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            }));
        }

        let mut graph = RenderGraph::new();
        if self.math_engine.is_none() {
            if let Some(ref st_meta) = self.shadertoy_metadata {
                for pass in &st_meta.passes {
                    if pass.type_ == "common" || pass.type_ == "sound" {
                        continue;
                    }
                    let is_image = pass.type_ == "image";
                    let output = if is_image { None } else { Some(pass.name.clone()) };

                    let mut inputs = Vec::new();
                    for input in &pass.inputs {
                        if input.type_ == "music" || input.type_ == "musicstream" || input.type_ == "mic" {
                            inputs.push(NodeInput::External("audio".to_string()));
                        } else if input.type_ == "buffer" {
                            let fp = input.filepath.as_deref().unwrap_or("");
                            let dest_name = if fp.contains("buffer00") {
                                Some("Buffer A")
                            } else if fp.contains("buffer01") {
                                Some("Buffer B")
                            } else if fp.contains("buffer02") {
                                Some("Buffer C")
                            } else if fp.contains("buffer03") {
                                Some("Buffer D")
                            } else {
                                None
                            };
                            if let Some(dest_name) = dest_name {
                                let src_idx = match pass.name.as_str() {
                                    "Buffer A" => 0,
                                    "Buffer B" => 1,
                                    "Buffer C" => 2,
                                    "Buffer D" => 3,
                                    _ => 4,
                                };
                                let dest_idx = match dest_name {
                                    "Buffer A" => 0,
                                    "Buffer B" => 1,
                                    "Buffer C" => 2,
                                    "Buffer D" => 3,
                                    _ => 4,
                                };
                                if dest_idx >= src_idx {
                                    inputs.push(NodeInput::Feedback(dest_name.to_string()));
                                } else {
                                    inputs.push(NodeInput::Texture(dest_name.to_string()));
                                }
                            }
                        }
                    }

                    let vs_module = device.create_shader_module(wgpu::include_wgsl!("shaders/fullscreen_quad.wgsl"));
                    let fs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some(&format!("{} Pass Shader: {}", self.name, pass.name)),
                        source: wgpu::ShaderSource::Wgsl(Cow::Owned(pass.wgsl.as_ref().unwrap().clone())),
                    });

                    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: Some(&format!("{} Pass Pipeline: {}", self.name, pass.name)),
                        layout: Some(&pipeline_layout),
                        vertex: wgpu::VertexState {
                            module: &vs_module,
                            entry_point: "vs_main",
                            buffers: &[],
                            compilation_options: wgpu::PipelineCompilationOptions::default(),
                        },
                        fragment: Some(wgpu::FragmentState {
                            module: &fs_module,
                            entry_point: "fs_main",
                            targets: &[Some(wgpu::ColorTargetState {
                                format: config.texture_format,
                                blend: Some(wgpu::BlendState::REPLACE),
                                write_mask: wgpu::ColorWrites::ALL,
                            })],
                            compilation_options: wgpu::PipelineCompilationOptions::default(),
                        }),
                        primitive: wgpu::PrimitiveState {
                            topology: wgpu::PrimitiveTopology::TriangleList,
                            front_face: wgpu::FrontFace::Ccw,
                            cull_mode: None,
                            ..Default::default()
                        },
                        depth_stencil: None,
                        multisample: wgpu::MultisampleState::default(),
                        multiview: None,
                        cache: None,
                    });

                    graph.add_node(RenderGraphNode {
                        name: pass.name.clone(),
                        pipeline: Some(pipeline),
                        bind_group: None,
                        output,
                        inputs,
                        load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                        draw_call: Box::new(FullscreenQuadDraw),
                    });
                }
            } else if let Some(ref metadata) = self.isf_metadata {
                if !metadata.passes.is_empty() {
                    for (pass_idx, pass) in metadata.passes.iter().enumerate() {
                        let is_last = pass_idx == metadata.passes.len() - 1;
                        let output = if is_last {
                            if let Some(ref target) = pass.target {
                                Some(target.clone())
                            } else {
                                None
                            }
                        } else {
                            if let Some(ref target) = pass.target {
                                Some(target.clone())
                            } else {
                                Some(format!("_isf_pass_{}", pass_idx))
                            }
                        };

                                                let mut node_inputs = Vec::new();

                        for param in &metadata.inputs {
                            match param.type_.as_str() {
                                "image" | "audio" | "audioFFT" | "texture" => {
                                    node_inputs.push(NodeInput::External("audio".to_string()));
                                }
                                _ => {}
                            }
                        }

                        for (other_pass_idx, other_pass) in metadata.passes.iter().enumerate() {
                            if let Some(ref target) = other_pass.target {
                                let node_input = if other_pass_idx >= pass_idx {
                                    NodeInput::Feedback(target.clone())
                                } else {
                                    NodeInput::Texture(target.clone())
                                };
                                node_inputs.push(node_input);
                            }
                        }

                        let vs_module = device.create_shader_module(wgpu::include_wgsl!("shaders/fullscreen_quad.wgsl"));
                        let fs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                            label: Some(&format!("{} ISF Pass Shader: Pass {}", self.name, pass_idx)),
                            source: wgpu::ShaderSource::Wgsl(Cow::Owned(pass.wgsl.as_ref().unwrap().clone())),
                        });

                        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                            label: Some(&format!("{} ISF Pass Pipeline: Pass {}", self.name, pass_idx)),
                            layout: Some(&pipeline_layout),
                            vertex: wgpu::VertexState {
                                module: &vs_module,
                                entry_point: "vs_main",
                                buffers: &[],
                                compilation_options: wgpu::PipelineCompilationOptions::default(),
                            },
                            fragment: Some(wgpu::FragmentState {
                                module: &fs_module,
                                entry_point: "fs_main",
                                targets: &[Some(wgpu::ColorTargetState {
                                    format: config.texture_format,
                                    blend: Some(wgpu::BlendState::REPLACE),
                                    write_mask: wgpu::ColorWrites::ALL,
                                })],
                                compilation_options: wgpu::PipelineCompilationOptions::default(),
                            }),
                            primitive: wgpu::PrimitiveState {
                                topology: wgpu::PrimitiveTopology::TriangleList,
                                front_face: wgpu::FrontFace::Ccw,
                                cull_mode: None,
                                ..Default::default()
                            },
                            depth_stencil: None,
                            multisample: wgpu::MultisampleState::default(),
                            multiview: None,
                            cache: None,
                        });

                        graph.add_node(RenderGraphNode {
                            name: format!("Pass {}", pass_idx),
                            pipeline: Some(pipeline),
                            bind_group: None,
                            output,
                            inputs: node_inputs,
                            load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                            draw_call: Box::new(FullscreenQuadDraw),
                        });
                    }

                    if let Some(ref last_target) = metadata.passes.last().unwrap().target {
                        let blit_pipeline = {
                            let vs_module = device.create_shader_module(wgpu::include_wgsl!("shaders/fullscreen_quad.wgsl"));
                            let blit_wgsl = r#"
                                @group(0) @binding(0) var<uniform> uniforms: vec4<f32>;
                                @group(0) @binding(4) var t_diffuse: texture_2d<f32>;
                                @group(0) @binding(5) var s_diffuse: sampler;

                                @fragment
                                fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
                                    return textureSample(t_diffuse, s_diffuse, uv);
                                }
                            "#;
                            let fs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                                label: Some("ISF Blit Shader"),
                                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(blit_wgsl)),
                            });
                            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                                label: Some("ISF Blit Pipeline"),
                                layout: Some(&pipeline_layout),
                                vertex: wgpu::VertexState {
                                    module: &vs_module,
                                    entry_point: "vs_main",
                                    buffers: &[],
                                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                                },
                                fragment: Some(wgpu::FragmentState {
                                    module: &fs_module,
                                    entry_point: "fs_main",
                                    targets: &[Some(wgpu::ColorTargetState {
                                        format: config.texture_format,
                                        blend: Some(wgpu::BlendState::REPLACE),
                                        write_mask: wgpu::ColorWrites::ALL,
                                    })],
                                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                                }),
                                primitive: wgpu::PrimitiveState {
                                    topology: wgpu::PrimitiveTopology::TriangleList,
                                    front_face: wgpu::FrontFace::Ccw,
                                    cull_mode: None,
                                    ..Default::default()
                                },
                                depth_stencil: None,
                                multisample: wgpu::MultisampleState::default(),
                                multiview: None,
                                cache: None,
                            })
                        };

                        graph.add_node(RenderGraphNode {
                            name: "__screen_blit".to_string(),
                            pipeline: Some(blit_pipeline),
                            bind_group: None,
                            output: None,
                            inputs: vec![NodeInput::Texture(last_target.clone())],
                            load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                            draw_call: Box::new(FullscreenQuadDraw),
                        });
                    }
                } else {
                    graph.add_node(RenderGraphNode {
                        name: self.name.clone(),
                        pipeline: self.pipeline.take(),
                        bind_group: self.bind_group.take(),
                        output: None,
                        inputs: vec![],
                        load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                        draw_call: Box::new(FullscreenQuadDraw),
                    });
                }
            } else {
                graph.add_node(RenderGraphNode {
                    name: self.name.clone(),
                    pipeline: self.pipeline.take(),
                    bind_group: self.bind_group.take(),
                    output: None,
                    inputs: vec![],
                    load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                    draw_call: Box::new(FullscreenQuadDraw),
                });
            }

            let _ = graph.compile(device, config);
        } else {
            if let Some(mp) = self.milkdrop_pipelines.take() {
                // D-02: Per-Pixel Pass Node (optional). Runs FIRST so the
                // GPU warp pass can read the per_pixel system vars (dx, dy,
                // cx, cy, sx, sy, warp, zoom, rot) from q_vars. Output color
                // is discarded — this is a write-only side-effect pass.
                // Renders to the same feedback texture the warp pass will
                // immediately overwrite.
                if let Some(per_pixel_pipeline) = mp.per_pixel_pipeline {
                    let per_pixel_node = RenderGraphNode {
                        name: "Per-Pixel Pass".to_string(),
                        pipeline: Some(per_pixel_pipeline),
                        bind_group: None,
                        output: Some("feedback".to_string()),
                        inputs: vec![],
                        load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                        draw_call: Box::new(FullscreenQuadDraw),
                    };
                    graph.add_node(per_pixel_node);
                }

                // Warp Pass Node
                let warp_node = RenderGraphNode {
                    name: "Warp Pass".to_string(),
                    pipeline: Some(mp.warp_pipeline),
                    bind_group: None,
                    output: Some("feedback".to_string()),
                    inputs: vec![NodeInput::Feedback("feedback".to_string())],
                    load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                    draw_call: Box::new(MilkDropWarpDraw {
                        vertex_buffer: self.vertex_buffer.as_ref().unwrap().clone(),
                        vertex_count: Arc::clone(&self.milkdrop_warp_vertex_count),
                    }),
                };

                // Decay Pass Node
                let decay_node = RenderGraphNode {
                    name: "Decay Pass".to_string(),
                    pipeline: Some(mp.decay_pipeline),
                    bind_group: None,
                    output: Some("feedback".to_string()),
                    inputs: vec![NodeInput::Texture("feedback".to_string())],
                    load_op: PassLoadOp::Load,
                    draw_call: Box::new(MilkDropDecayDraw {
                        decay_factor: Arc::clone(&self.milkdrop_decay_factor),
                    }),
                };

                // Video Echo Pass Node
                let echo_node = RenderGraphNode {
                    name: "Video Echo Pass".to_string(),
                    pipeline: Some(mp.video_echo_pipeline),
                    bind_group: None,
                    output: Some("feedback".to_string()),
                    inputs: vec![NodeInput::Feedback("feedback".to_string())],
                    load_op: PassLoadOp::Load,
                    draw_call: Box::new(MilkDropVideoEchoDraw),
                };

                // Geometry Pass Node
                let geom_node = RenderGraphNode {
                    name: "Geometry Pass".to_string(),
                    pipeline: None,
                    bind_group: None,
                    output: Some("feedback".to_string()),
                    inputs: vec![NodeInput::Texture("feedback".to_string())],
                    load_op: PassLoadOp::Load,
                    draw_call: Box::new(MilkDropGeometryDraw {
                        geom_draw_calls: Arc::clone(&self.milkdrop_geom_draw_calls),
                        geom_pipelines: self.geom_pipelines.as_ref().unwrap().clone(),
                        geom_vertex_buffer: self.geom_vertex_buffer.as_ref().unwrap().clone(),
                    }),
                };

                // Border Pass Node (outer + inner border rectangles)
                let border_node = RenderGraphNode {
                    name: "Border Pass".to_string(),
                    pipeline: Some(mp.border_pipeline),
                    bind_group: None,
                    output: Some("feedback".to_string()),
                    inputs: vec![],
                    load_op: PassLoadOp::Load,
                    draw_call: Box::new(MilkDropBorderDraw {
                        vertex_buffer: self.border_vertex_buffer.as_ref().unwrap().clone(),
                    }),
                };

                // Composite Pass Node
                let comp_node = RenderGraphNode {
                    name: "Composite Pass".to_string(),
                    pipeline: Some(mp.composite_pipeline),
                    bind_group: None,
                    output: None,
                    inputs: vec![NodeInput::Texture("feedback".to_string())],
                    load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
                    draw_call: Box::new(CompositeGridDraw {
                        vertex_buffer: self.composite_vertex_buffer.as_ref().unwrap().clone(),
                        index_buffer: self.composite_index_buffer.as_ref().unwrap().clone(),
                        index_count: self.composite_index_count,
                    }),
                };

                graph.add_node(warp_node);
                graph.add_node(decay_node);
                if !self.has_custom_warp {
                    graph.add_node(echo_node);
                }
                graph.add_node(geom_node);
                graph.add_node(border_node);
                graph.add_node(comp_node);

                let _ = graph.compile(device, config);
            }
        }
        self.render_graph = graph;
    }

    fn update(
        &mut self,
        queue: &wgpu::Queue,
        features: &AudioFeatures,
        time: f32,
        dt: f32,
        resolution: (u32, u32),
    ) {
        // Swap feedback buffers for all feedback textures
        for swapped in self.render_graph.feedback_swapped.borrow_mut().values_mut() {
            *swapped = !*swapped;
        }

        // Initialize noise textures and dummy texture on first update call
        if !self.noise_initialized {
            self.noise_initialized = true;
            // Initialize the dummy texture to black (zeros)
            let zero_data = vec![0u8; 4 * 2]; // Rgba16Float = 8 bytes per pixel
            let dummy_tex = self.dummy_texture.as_ref();
            if let Some(ref tex) = dummy_tex {
                queue.write_texture(
                    wgpu::ImageCopyTexture {
                        texture: tex,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &zero_data,
                    wgpu::ImageDataLayout {
                        offset: 0,
                        bytes_per_row: Some(8),
                        rows_per_image: Some(1),
                    },
                    wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                );
            }
            // Initialize noise textures with spectrum-driven noise on first frame
            if let Some(ref nt) = self.noise_textures {
                Self::write_spectrum_noise_2d(queue, &nt.lq.0, 256, 256, &features.bins);
                Self::write_spectrum_noise_2d(queue, &nt.mq.0, 256, 256, &features.bins);
                Self::write_spectrum_noise_2d(queue, &nt.hq.0, 256, 256, &features.bins);
                // noisevol_hq: 1024x32 atlas (32 tiles of 32x32)
                Self::write_spectrum_noise_volume_atlas(queue, &nt.vol_hq.0, 32, 32, &features.bins);
            }
        }

        // Per-frame spectrum-driven noise update for MilkDrop presets
        if self.math_engine.is_some() {
            if let Some(ref nt) = self.noise_textures {
                Self::write_spectrum_noise_2d(queue, &nt.lq.0, 256, 256, &features.bins);
                Self::write_spectrum_noise_2d(queue, &nt.mq.0, 256, 256, &features.bins);
                Self::write_spectrum_noise_2d(queue, &nt.hq.0, 256, 256, &features.bins);
                Self::write_spectrum_noise_volume_atlas(queue, &nt.vol_hq.0, 32, 32, &features.bins);
            }
        }

        // Per-frame composite grid hue_shader update
        if self.math_engine.is_some() {
            if let Some(ref vb) = self.composite_vertex_buffer {
                let tf = time as f32;
                let hue = [
                    (tf * 0.27 + 3.0).cos(),
                    (tf * 0.13 + 0.8).sin(),
                    (tf * 0.09 + 1.2).cos(),
                    0.2 + 0.8 * (tf * 0.5).sin(),
                ];
                for v in &mut self.composite_vertices {
                    v[6] = hue[0];
                    v[7] = hue[1];
                    v[8] = hue[2];
                    v[9] = hue[3];
                }
                queue.write_buffer(vb.as_ref(), 0, bytemuck::cast_slice(&self.composite_vertices));
            }
        }

        // Run MathEngine per-frame equations
        if let Some(ref mut engine) = self.math_engine {
            engine.run_per_frame(features, time, dt, resolution);

            // Read fDecay from engine context after per_frame equations.
            // fDecay controls the amount of the previous frame to retain
            // as a blend constant: 0 = clear screen each frame (no
            // persistence), 1 = no decay (full feedback retention).
            // This maps directly to our blend operation: output = dst * constant.
            self.decay_factor = engine.get_param_float("fdecay", crate::config::get_milkdrop_default("fdecay")) as f32;
            let decay_blend = self.decay_factor;
            self.milkdrop_decay_factor.store(decay_blend.to_bits(), std::sync::atomic::Ordering::Relaxed);

            // Read border params and update vertex buffer
            let ob_a = engine.get_param_float("ob_a", crate::config::get_milkdrop_default("ob_a")) as f32;
            let ib_a = engine.get_param_float("ib_a", crate::config::get_milkdrop_default("ib_a")) as f32;
            if ob_a > 0.001 || ib_a > 0.001 {
                let ob_size = engine.get_param_float("ob_size", crate::config::get_milkdrop_default("ob_size")) as f32;
                let ib_size = engine.get_param_float("ib_size", crate::config::get_milkdrop_default("ib_size")) as f32;
                let ob_r = engine.get_param_float("ob_r", crate::config::get_milkdrop_default("ob_r")) as f32;
                let ob_g = engine.get_param_float("ob_g", crate::config::get_milkdrop_default("ob_g")) as f32;
                let ob_b = engine.get_param_float("ob_b", crate::config::get_milkdrop_default("ob_b")) as f32;
                let ib_r = engine.get_param_float("ib_r", crate::config::get_milkdrop_default("ib_r")) as f32;
                let ib_g = engine.get_param_float("ib_g", crate::config::get_milkdrop_default("ib_g")) as f32;
                let ib_b = engine.get_param_float("ib_b", crate::config::get_milkdrop_default("ib_b")) as f32;

                let ob_outer = 1.0;
                let ob_inner = 1.0 - ob_size;
                let ib_outer = 1.0 - ob_size;
                let ib_inner = 1.0 - ob_size - ib_size;

                // Build vertex data: 48 vertices × 6 floats (pos[2] + color[4])
                // 8 triangles per border × 2 borders × 3 vertices = 48 vertices
                // Each triangle covers one quarter of the rectangular ring:
                //   [outer_quad] [inner_quad]
                //   T0+T1 = right side, T2+T3 = top side
                //   T4+T5 = left side, T6+T7 = bottom side
                let mut border_data = [0.0f32; 288];

                let outer_tris: [[[f32; 2]; 3]; 8] = [
                    [[ ob_outer,  ob_outer], [ ob_inner,  ob_inner], [ ob_outer, -ob_outer]],
                    [[ ob_inner,  ob_inner], [ ob_inner, -ob_inner], [ ob_outer, -ob_outer]],
                    [[-ob_outer,  ob_outer], [ ob_outer,  ob_outer], [-ob_inner,  ob_inner]],
                    [[ ob_outer,  ob_outer], [ ob_inner,  ob_inner], [-ob_inner,  ob_inner]],
                    [[-ob_outer, -ob_outer], [-ob_inner, -ob_inner], [-ob_outer,  ob_outer]],
                    [[-ob_inner, -ob_inner], [-ob_inner,  ob_inner], [-ob_outer,  ob_outer]],
                    [[ ob_outer, -ob_outer], [ ob_inner, -ob_inner], [-ob_outer, -ob_outer]],
                    [[ ob_inner, -ob_inner], [-ob_inner, -ob_inner], [-ob_outer, -ob_outer]],
                ];
                for (ti, tri) in outer_tris.iter().enumerate() {
                    for (vi, v) in tri.iter().enumerate() {
                        let idx = (ti * 3 + vi) * 6;
                        border_data[idx] = v[0];
                        border_data[idx + 1] = v[1];
                        border_data[idx + 2] = ob_r;
                        border_data[idx + 3] = ob_g;
                        border_data[idx + 4] = ob_b;
                        border_data[idx + 5] = ob_a;
                    }
                }

                let inner_tris: [[[f32; 2]; 3]; 8] = [
                    [[ ib_outer,  ib_outer], [ ib_inner,  ib_inner], [ ib_outer, -ib_outer]],
                    [[ ib_inner,  ib_inner], [ ib_inner, -ib_inner], [ ib_outer, -ib_outer]],
                    [[-ib_outer,  ib_outer], [ ib_outer,  ib_outer], [-ib_inner,  ib_inner]],
                    [[ ib_outer,  ib_outer], [ ib_inner,  ib_inner], [-ib_inner,  ib_inner]],
                    [[-ib_outer, -ib_outer], [-ib_inner, -ib_inner], [-ib_outer,  ib_outer]],
                    [[-ib_inner, -ib_inner], [-ib_inner,  ib_inner], [-ib_outer,  ib_outer]],
                    [[ ib_outer, -ib_outer], [ ib_inner, -ib_inner], [-ib_outer, -ib_outer]],
                    [[ ib_inner, -ib_inner], [-ib_inner, -ib_inner], [-ib_outer, -ib_outer]],
                ];
                for (ti, tri) in inner_tris.iter().enumerate() {
                    for (vi, v) in tri.iter().enumerate() {
                        let idx = 144 + (ti * 3 + vi) * 6;
                        border_data[idx] = v[0];
                        border_data[idx + 1] = v[1];
                        border_data[idx + 2] = ib_r;
                        border_data[idx + 3] = ib_g;
                        border_data[idx + 4] = ib_b;
                        border_data[idx + 5] = ib_a;
                    }
                }

                if let Some(ref b_buf) = self.border_vertex_buffer {
                    queue.write_buffer(b_buf, 0, bytemuck::cast_slice(&border_data));
                }
            }

            // Upload the full MilkDropUniforms struct (q1..q32 + dx/dy/cx/cy/
            // sx/sy/warp/zoom/rot) to the GPU storage buffer in a single
            // write_buffer call. Total 41 floats = 164 bytes. The CPU
            // per_frame sets the initial values; the GPU per_pixel pass
            // overwrites dx/dy/cx/cy/sx/sy/warp/zoom/rot and the GPU warp
            // pass reads them — single source of truth, no stack-local copies.
            let q_vals = engine.get_milkdrop_uniforms();
            if let Some(ref buf) = self.milkdrop_uniform_buffer {
                queue.write_buffer(buf, 0, bytemuck::cast_slice(&q_vals));
            }

            // D-02: Generate the warp mesh (now a fullscreen quad — 4
            // vertices). The CPU per_vertex AST is still evaluated inside
            // generate_warp_mesh for any consumer (preserves backward
            // compat for presets that set zoom/dx/dy/etc. in per_vertex),
            // but the actual mesh is a static 4-vertex quad. The warp
            // fragment shader applies the displacement per-pixel using
            // q_vars.dx/dy/zoom/rot.
            let mesh = engine.generate_warp_mesh(32, 24);
            self.mesh_vertex_count = mesh.len() as u32;
            if let Some(ref v_buf) = self.vertex_buffer {
                queue.write_buffer(v_buf, 0, bytemuck::cast_slice(&mesh));
            }

            // Evaluate custom waves & shapes
            let mut geom_verts = Vec::new();
            self.geom_draw_calls.clear();
            
            // Re-borrow mutably to execute CPU math engine
            engine.evaluate_custom_geometry(features, &mut geom_verts, &mut self.geom_draw_calls);

            if !geom_verts.is_empty() {
                // Clamp/truncate to 65536 vertices to fit in preallocated buffer
                if geom_verts.len() > 65536 {
                    geom_verts.truncate(65536);
                    for draw in &mut self.geom_draw_calls {
                        if draw.vertex_offset >= 65536 {
                            draw.vertex_count = 0;
                        } else if draw.vertex_offset + draw.vertex_count > 65536 {
                            draw.vertex_count = 65536 - draw.vertex_offset;
                        }
                    }
                }
                if let Some(ref g_buf) = self.geom_vertex_buffer {
                    queue.write_buffer(g_buf, 0, bytemuck::cast_slice(&geom_verts));
                }
            }

            *self.milkdrop_geom_draw_calls.lock().unwrap_or_else(|e| e.into_inner()) = self.geom_draw_calls.clone();
            self.milkdrop_warp_vertex_count.store(self.mesh_vertex_count, std::sync::atomic::Ordering::Relaxed);
        }

        let is_milkdrop = self.math_engine.is_some();
        self.uniforms.update_with_milkdrop(features, time, dt, resolution, is_milkdrop);
        queue.write_buffer(
            self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
            0,
            cast_slice(&[self.uniforms]),
        );
        queue.write_buffer(
            self.storage_buffer.as_ref().expect("storage_buffer: set in init()"),
            0,
            bytemuck::cast_slice(&features.bins),
        );
        
        // Write ISF uniform data if present
        if self.isf_metadata.is_some() {
            let isf_data = self.serialize_isf_data();
            if !isf_data.is_empty() {
                queue.write_buffer(
                    self.isf_uniform_buffer.as_ref().expect("isf_uniform_buffer: set in init()"),
                    0,
                    &isf_data,
                );
            }
        }
    }

    fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        _intermediate_view: Option<&wgpu::TextureView>,
        _feedback_view: Option<&wgpu::TextureView>,
    ) {
        if !self.render_graph.nodes.is_empty() {
            let external_textures = std::collections::HashMap::new();
            let dummy_features = AudioFeatures::default();
            self.render_graph.execute(encoder, target_view, &external_textures, &dummy_features);
            return;
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(&format!("{} Render Pass", self.name)),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            ..Default::default()
        });
        let pipeline = self.pipeline.as_ref()
            .expect("pipeline: set in init()");
        let bind_group = self.bind_group.as_ref()
            .expect("bind_group: recreated in bind_textures()");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn bind_audio_texture(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        audio_view_isf_fft: &wgpu::TextureView,
        audio_view_isf_wave: &wgpu::TextureView,
    ) {
        let dummy_view = bind_group::dummy_view_helper(&self.dummy_texture);
        let bg = bind_group::recreate_bind_group(
            device,
            self.bind_group_layout.as_ref().expect("bind_group_layout: set in init()"),
            self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
            self.storage_buffer.as_ref().expect("storage_buffer: set in init()"),
            self.isf_uniform_buffer.as_ref(),
            self.milkdrop_uniform_buffer.as_ref(),
            self.sampler.as_ref().expect("sampler: set in init()"),
            &self.dummy_texture,
            audio_view,
            &dummy_view,
            &self.name,
        );

        let has_passes = self.math_engine.is_some() || self.shadertoy_metadata.is_some() || self.isf_metadata.as_ref().map(|m| !m.passes.is_empty()).unwrap_or(false);
        if has_passes {
            self.recreate_render_graph_bind_groups(device, audio_view, audio_view_isf_fft, audio_view_isf_wave);
        } else if !self.render_graph.nodes.is_empty() {
            self.render_graph.nodes[0].bind_group = Some(bg);
        } else {
            self.bind_group = Some(bg);
        }
    }

    fn bind_textures(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        audio_view_isf_fft: &wgpu::TextureView,
        audio_view_isf_wave: &wgpu::TextureView,
        feedback_view: &wgpu::TextureView,
        _intermediate_view: &wgpu::TextureView,
    ) {
        let bg = bind_group::recreate_bind_group(
            device,
            self.bind_group_layout.as_ref().expect("bind_group_layout: set in init()"),
            self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
            self.storage_buffer.as_ref().expect("storage_buffer: set in init()"),
            self.isf_uniform_buffer.as_ref(),
            self.milkdrop_uniform_buffer.as_ref(),
            self.sampler.as_ref().expect("sampler: set in init()"),
            &self.dummy_texture,
            audio_view,
            feedback_view,
            &self.name,
        );

        let has_passes = self.math_engine.is_some() || self.shadertoy_metadata.is_some() || self.isf_metadata.as_ref().map(|m| !m.passes.is_empty()).unwrap_or(false);
        if has_passes {
            self.recreate_render_graph_bind_groups(device, audio_view, audio_view_isf_fft, audio_view_isf_wave);
        } else if !self.render_graph.nodes.is_empty() {
            self.render_graph.nodes[0].bind_group = Some(bg);
        } else {
            self.bind_group = Some(bg);
        }
    }

    fn is_multi_pass(&self) -> bool {
        if self.math_engine.is_some() {
            return true;
        }
        if let Some(ref st_meta) = self.shadertoy_metadata {
            let pass_count = st_meta.passes.iter().filter(|p| p.type_ != "common").count();
            if pass_count > 1 {
                return true;
            }
        }
        if let Some(ref metadata) = self.isf_metadata {
            if metadata.passes.len() > 1 {
                return true;
            }
        }
        false
    }

    fn is_milkdrop(&self) -> bool {
        self.math_engine.is_some()
    }

    fn get_fft_attack_decay(&self) -> (f32, f32) {
        if let Some(ref engine) = self.math_engine {
            let attack = engine.get_param_float("fftattack", 0.15) as f32;
            let decay = engine.get_param_float("fftdecay", 0.15) as f32;
            (attack, decay)
        } else {
            (0.15, 0.15)
        }
    }

    fn render_graph(&self) -> Option<&crate::renderer::RenderGraph> {
        Some(&self.render_graph)
    }

    /// Render blur chain: blur1 from feedback, blur2 from blur1, blur3 from blur2.
    /// Each pass uses a bind group with the appropriate source texture at binding 3.
    fn render_blurs(&self, encoder: &mut wgpu::CommandEncoder, device: &wgpu::Device) {
        let pipeline = match self.blur_pipeline.as_ref() {
            Some(p) => p,
            None => return,
        };
        let sampler = match self.sampler.as_ref() {
            Some(s) => s,
            None => return,
        };
        let bind_group_layout = match self.bind_group_layout.as_ref() {
            Some(bgl) => bgl,
            None => return,
        };

        // Helper to create a bind group with a specific source texture at binding 3
        let make_blur_bg = |src_view: &wgpu::TextureView| {
            let dummy_view = bind_group::dummy_view_helper(&self.dummy_texture);
            let mut entries = vec![
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 24,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ];

            if let Some(ref isf_buf) = self.isf_uniform_buffer {
                entries.push(wgpu::BindGroupEntry {
                    binding: 2,
                    resource: isf_buf.as_entire_binding(),
                });
            }

            if let Some(ref milkdrop_buf) = self.milkdrop_uniform_buffer {
                entries.push(wgpu::BindGroupEntry {
                    binding: 25,
                    resource: milkdrop_buf.as_entire_binding(),
                });
            }

            // Bind iChannel0..10
            for n in 0..10 {
                let tex_binding = (4 + n * 2) as u32;
                let samp_binding = (4 + n * 2 + 1) as u32;
                entries.push(wgpu::BindGroupEntry {
                    binding: tex_binding,
                    resource: wgpu::BindingResource::TextureView(&dummy_view),
                });
                entries.push(wgpu::BindGroupEntry {
                    binding: samp_binding,
                    resource: wgpu::BindingResource::Sampler(sampler),
                });
            }

            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Blur Bind Group"),
                layout: bind_group_layout,
                entries: &entries,
            })
        };

        // --- Blur1: feedback -> blur1 (1/2 resolution) ---
        if let Some((_, blur1_view)) = self.blur_textures[0].as_ref() {
            // Need feedback texture view from render graph
            let feedback_view = match self.render_graph.feedback_texture_views.get("feedback") {
                Some((v0, _)) => v0,
                None => return,
            };
            let blur1_bg = make_blur_bg(feedback_view);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Blur1 Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: blur1_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &blur1_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // --- Blur2: blur1 -> blur2 (1/4 resolution) ---
        if let (Some((_, blur1_view)), Some((_, blur2_view))) = (&self.blur_textures[0], &self.blur_textures[1]) {
            let blur2_bg = make_blur_bg(blur1_view);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Blur2 Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: blur2_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &blur2_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // --- Blur3: blur2 -> blur3 (1/8 resolution) ---
        if let (Some((_, blur2_view)), Some((_, blur3_view))) = (&self.blur_textures[1], &self.blur_textures[2]) {
            let blur3_bg = make_blur_bg(blur2_view);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Blur3 Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: blur3_view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &blur3_bg, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl DynamicEffect {
    /// Serialize ISF parameter data to bytes for GPU upload.
    fn serialize_isf_data(&self) -> Vec<u8> {
        let metadata = match &self.isf_metadata {
            Some(m) => m,
            None => return Vec::new(),
        };
        isf_uniform::create_isf_uniform_data(&metadata.inputs)
    }

    /// Write spectrum-driven noise into a 2D texture.
    /// Each column's noise amplitude is modulated by the corresponding FFT bin.
    fn write_spectrum_noise_2d(
        queue: &wgpu::Queue,
        tex: &wgpu::Texture,
        width: u32,
        height: u32,
        bins: &[f32; 512],
    ) {
        let pixel_count = (width * height) as usize;
        let mut data = vec![0u8; pixel_count * 4];
        let bins_per_col = 512.0 / width as f32;
        for y in 0..height {
            for x in 0..width {
                let bin_idx = ((x as f32) * bins_per_col) as usize;
                let bin_val = bins[bin_idx.min(511)];
                let h = ((x as u64) | ((y as u64) << 16))
                    .wrapping_mul(0x9E3779B97F4A7C15);
                let noise_base = ((h >> 32) as u32) as f32 / 4294967296.0;
                let noise = noise_base * (0.3 + bin_val * 0.7);
                let pixel = (noise * 255.0).clamp(0.0, 255.0) as u8;
                let idx = ((y * width + x) * 4) as usize;
                data[idx] = pixel;
                data[idx + 1] = pixel;
                data[idx + 2] = pixel;
                data[idx + 3] = 255;
            }
        }
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
    }

    /// Write spectrum-driven 3D noise volume into a 2D atlas texture.
    /// The atlas stores `num_slices` tiles of `tile_size × tile_size` in a
    /// single horizontal row (atlas width = tile_size * num_slices).
    /// Each z-slice is modulated by a frequency bin group.
    fn write_spectrum_noise_volume_atlas(
        queue: &wgpu::Queue,
        tex: &wgpu::Texture,
        tile_size: u32,
        num_slices: u32,
        bins: &[f32; 512],
    ) {
        let atlas_width = tile_size * num_slices;
        let atlas_height = tile_size;
        let pixel_count = (atlas_width * atlas_height) as usize;
        let mut data = vec![0u8; pixel_count * 4];
        let bins_per_slice = 512.0 / num_slices as f32;
        for z in 0..num_slices {
            let bin_idx = (z as f32 * bins_per_slice) as usize;
            let bin_val = bins[bin_idx.min(511)];
            for y in 0..tile_size {
                for x in 0..tile_size {
                    let h = ((x as u64) | ((y as u64) << 16) | ((z as u64) << 32))
                        .wrapping_mul(0x9E3779B97F4A7C15);
                    let noise_base = ((h >> 32) as u32) as f32 / 4294967296.0;
                    let noise = noise_base * (0.3 + bin_val * 0.7);
                    let pixel = (noise * 255.0).clamp(0.0, 255.0) as u8;
                    let atlas_x = x + z * tile_size;
                    let idx = ((y * atlas_width + atlas_x) * 4) as usize;
                    data[idx] = pixel;
                    data[idx + 1] = pixel;
                    data[idx + 2] = pixel;
                    data[idx + 3] = 255;
                }
            }
        }
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &data,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(atlas_width * 4),
                rows_per_image: Some(atlas_height),
            },
            wgpu::Extent3d { width: atlas_width, height: atlas_height, depth_or_array_layers: 1 },
        );
    }

    /// Generate the 32x24 composite grid mesh matching projectM's layout.
    /// Each vertex stores position (screen-space), UV, and polar coords (rad, ang).
    fn generate_composite_grid_mesh(&mut self, device: &wgpu::Device, config: &RenderConfig) {
        const GRID_W: u32 = 32;
        const GRID_H: u32 = 24;
        const INDEX_COUNT: usize = ((GRID_W - 2) * (GRID_H - 2) * 6) as usize;

        let aspect_x = config.width as f32 / config.height as f32;
        let aspect_y = 1.0;
        let half_tex_w = 0.5 / config.width as f32;
        let half_tex_h = 0.5 / config.height as f32;
        let divided_by_x = 1.0 / (GRID_W - 2) as f32;
        let divided_by_y = 1.0 / (GRID_H - 2) as f32;

        let mut vertices: Vec<[f32; 10]> = Vec::with_capacity((GRID_W * GRID_H) as usize);

        for gy in 0..GRID_H {
            let gy2 = gy - gy / (GRID_H / 2);
            let v = Self::squish_to_center(gy2 as f32 * divided_by_y, 3.0);
            let sy = -(v * 2.0 - 1.0);

            for gx in 0..GRID_W {
                let gx2 = gx - gx / (GRID_W / 2);
                let u = Self::squish_to_center(gx2 as f32 * divided_by_x, 3.0);
                let sx = u * 2.0 - 1.0;

                let px = (u * 2.0 - 1.0) * aspect_x;
                let py = (v * 2.0 - 1.0) * aspect_y;
                let rad = (px * px + py * py).sqrt() / (aspect_x * aspect_x + aspect_y * aspect_y).sqrt();
                let mut ang = py.atan2(px);
                if ang < 0.0 {
                    ang += 6.2831853071796;
                }

                vertices.push([sx, sy, u + half_tex_w, v + half_tex_h, rad, ang, 1.0, 1.0, 1.0, 1.0]);
            }
        }

        let mut indices: Vec<u32> = Vec::with_capacity(INDEX_COUNT);
        for gy in 0..GRID_H - 1 {
            if gy == GRID_H / 2 - 1 {
                continue;
            }
            for gx in 0..GRID_W - 1 {
                if gx == GRID_W / 2 - 1 {
                    continue;
                }
                let left = gx < GRID_W / 2;
                let top = gy < GRID_H / 2;
                let center4 = gx == GRID_W / 2 && gy == GRID_H / 2;
                let parity = (left as u32 + top as u32 + center4 as u32) % 2;
                if parity == 1 {
                    indices.extend_from_slice(&[
                        gy * GRID_W + gx,
                        gy * GRID_W + gx + 1,
                        (gy + 1) * GRID_W + gx + 1,
                        (gy + 1) * GRID_W + gx + 1,
                        (gy + 1) * GRID_W + gx,
                        gy * GRID_W + gx,
                    ]);
                } else {
                    indices.extend_from_slice(&[
                        (gy + 1) * GRID_W + gx,
                        gy * GRID_W + gx,
                        gy * GRID_W + gx + 1,
                        gy * GRID_W + gx + 1,
                        (gy + 1) * GRID_W + gx + 1,
                        (gy + 1) * GRID_W + gx,
                    ]);
                }
            }
        }

        self.composite_vertex_buffer = Some(Arc::new(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Composite Grid Vertex Buffer"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        })));
        self.composite_index_buffer = Some(Arc::new(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Composite Grid Index Buffer"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        })));
        self.composite_index_count = indices.len() as u32;
        self.composite_vertices = vertices;
    }

    /// projectM's SquishToCenter: maps grid coordinates toward the center.
    fn squish_to_center(x: f32, exponent: f32) -> f32 {
        if x > 0.5 {
            (x * 2.0 - 1.0).powf(exponent) * 0.5 + 0.5
        } else {
            (1.0 - (1.0 - x * 2.0).powf(exponent)) * 0.5
        }
    }

    /// Create blur pipeline, textures, and bind group layout for blur1/2/3.
fn init_blur(&mut self, device: &wgpu::Device, config: &RenderConfig, pipeline_layout: &wgpu::PipelineLayout) {
        // Create blur textures at 1/2, 1/4, 1/8 resolution
        for level in 0..3 {
            let w = (config.width >> (level + 1)).max(1);
            let h = (config.height >> (level + 1)).max(1);
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("Blur{} Texture", level + 1)),
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: config.texture_format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.blur_textures[level] = Some((tex, view));
        }

        // Create blur pipeline using the shared pipeline layout.
        // Fragment shader reads from binding 3 (sampler_main / feedback)
        // and binding 24 (sampler), matching the warp bind group layout.
        let vs_src = r#"
            struct VertexOutput {
                @builtin(position) position: vec4<f32>,
                @location(0) uv: vec2<f32>,
            };
            @vertex
            fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOutput {
                let x = f32(i32(idx) & 1) * 4.0 - 1.0;
                let y = f32(i32(idx) & 2) * 2.0 - 1.0;
                let uv = vec2<f32>(x * 0.5 + 0.5, -y * 0.5 + 0.5);
                return VertexOutput(vec4<f32>(x, y, 0.0, 1.0), uv);
            }
        "#;
        let vs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Blur VS"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(vs_src)),
        });
        let fs_src = r#"
            @group(0) @binding(3) var blur_src: texture_2d<f32>;
            @group(0) @binding(24) var blur_smp: sampler;

            @fragment
            fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
                var offsets: array<vec2<f32>, 25> = array<vec2<f32>, 25>(
                    vec2<f32>(-2.0, -2.0), vec2<f32>(-1.0, -2.0), vec2<f32>(0.0, -2.0), vec2<f32>(1.0, -2.0), vec2<f32>(2.0, -2.0),
                    vec2<f32>(-2.0, -1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(0.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(2.0, -1.0),
                    vec2<f32>(-2.0,  0.0), vec2<f32>(-1.0,  0.0), vec2<f32>(0.0,  0.0), vec2<f32>(1.0,  0.0), vec2<f32>(2.0,  0.0),
                    vec2<f32>(-2.0,  1.0), vec2<f32>(-1.0,  1.0), vec2<f32>(0.0,  1.0), vec2<f32>(1.0,  1.0), vec2<f32>(2.0,  1.0),
                    vec2<f32>(-2.0,  2.0), vec2<f32>(-1.0,  2.0), vec2<f32>(0.0,  2.0), vec2<f32>(1.0,  2.0), vec2<f32>(2.0,  2.0)
                );
                var weights: array<f32, 25> = array<f32, 25>(
                    0.003765, 0.015019, 0.023792, 0.015019, 0.003765,
                    0.015019, 0.059912, 0.094907, 0.059912, 0.015019,
                    0.023792, 0.094907, 0.150342, 0.094907, 0.023792,
                    0.015019, 0.059912, 0.094907, 0.059912, 0.015019,
                    0.003765, 0.015019, 0.023792, 0.015019, 0.003765
                );
                let tex_size = vec2<f32>(textureDimensions(blur_src, 0));
                var color: vec4<f32> = vec4<f32>(0.0, 0.0, 0.0, 0.0);
                for (var i: u32 = 0u; i < 25u; i = i + 1u) {
                    let offset = offsets[i] / tex_size;
                    color = color + textureSampleLevel(blur_src, blur_smp, uv + offset, 0.0) * weights[i];
                }
                return color;
            }
        "#;
        let fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Blur FS"),
            source: wgpu::ShaderSource::Wgsl(Cow::Owned(fs_src.to_string())),
        });
        self.blur_pipeline = Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Blur Pipeline"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: &vs,
                entry_point: "vs_main",
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &fs,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.texture_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        }));
    }



    fn init_rand_textures(&mut self, device: &wgpu::Device) {
        let _base_seed: u64 = rand::random();
        for n in 0..16 {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&format!("Rand{:02} Texture", n)),
                size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.rand_textures[n] = Some((tex, view));
        }
    }

    fn recreate_render_graph_bind_groups(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        audio_view_isf_fft: &wgpu::TextureView,
        audio_view_isf_wave: &wgpu::TextureView,
    ) {
        let dummy_view = self.dummy_texture.as_ref().unwrap().create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = self.sampler.as_ref().unwrap();

        let mut external_textures = std::collections::HashMap::new();
        external_textures.insert("audio".to_string(), audio_view);

        if self.math_engine.is_some() {
            for node in &mut self.render_graph.nodes {
                if node.name == "Decay Pass" || node.name == "Geometry Pass" {
                    node.bind_group = None;
                    continue;
                }

                let mut entries = vec![
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
                    },
                ];

                let input_view = if !node.inputs.is_empty() {
                    match &node.inputs[0] {
                        NodeInput::Texture(name) => {
                            if self.render_graph.feedback_texture_views.contains_key(name) {
                                let views = &self.render_graph.feedback_texture_views[name];
                                let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                if swapped { &views.1 } else { &views.0 }
                            } else {
                                self.render_graph.texture_views.get(name).unwrap_or(&dummy_view)
                            }
                        }
                        NodeInput::Feedback(name) => {
                            if let Some(views) = self.render_graph.feedback_texture_views.get(name) {
                                let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                if swapped { &views.0 } else { &views.1 }
                            } else {
                                &dummy_view
                            }
                        }
                        _ => &dummy_view,
                    }
                } else {
                    &dummy_view
                };

                entries.push(wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(input_view),
                });
                entries.push(wgpu::BindGroupEntry {
                    binding: 24,
                    resource: wgpu::BindingResource::Sampler(sampler),
                });

                if let Some(ref milkdrop_buf) = self.milkdrop_uniform_buffer {
                    entries.push(wgpu::BindGroupEntry {
                        binding: 25,
                        resource: milkdrop_buf.as_entire_binding(),
                    });
                }

                entries.push(wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(audio_view),
                });
                entries.push(wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(sampler),
                });

                for n in 1..10 {
                    let view = match n {
                        1 => self.noise_textures.as_ref().map(|nt| &nt.lq.1).unwrap_or(&dummy_view),
                        2 => self.noise_textures.as_ref().map(|nt| &nt.mq.1).unwrap_or(&dummy_view),
                        3 => self.noise_textures.as_ref().map(|nt| &nt.hq.1).unwrap_or(&dummy_view),
                        4 => self.noise_textures.as_ref().map(|nt| &nt.vol_hq.1).unwrap_or(&dummy_view),
                        5 | 6 | 7 => {
                            let blur_idx = (n - 5) as usize;
                            if let Some((_, ref view)) = self.blur_textures[blur_idx] {
                                view
                            } else {
                                &dummy_view
                            }
                        }
                        8 => {
                            if let Some((_, ref view)) = self.rand_textures[0] {
                                view
                            } else {
                                &dummy_view
                            }
                        }
                        _ => &dummy_view,
                    };
                    entries.push(wgpu::BindGroupEntry {
                        binding: (4 + n * 2) as u32,
                        resource: wgpu::BindingResource::TextureView(view),
                    });
                    entries.push(wgpu::BindGroupEntry {
                        binding: (4 + n * 2 + 1) as u32,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    });
                }

                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&format!("{} Bind Group", node.name)),
                    layout: self.bind_group_layout.as_ref().unwrap(),
                    entries: &entries,
                });
                node.bind_group = Some(bind_group);
            }
        }

        if let Some(ref st_meta) = self.shadertoy_metadata {
            for node in &mut self.render_graph.nodes {
                if let Some(pass) = st_meta.passes.iter().find(|p| p.name == node.name) {
                    let mut entries = vec![
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&dummy_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 24,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ];

                    let mut channel_views = std::collections::HashMap::new();
                    for input in &pass.inputs {
                        let view = if input.type_ == "music" || input.type_ == "musicstream" || input.type_ == "mic" {
                            audio_view
                        } else if input.type_ == "buffer" {
                            let fp = input.filepath.as_deref().unwrap_or("");
                            let dest_name = if fp.contains("buffer00") {
                                Some("Buffer A")
                            } else if fp.contains("buffer01") {
                                Some("Buffer B")
                            } else if fp.contains("buffer02") {
                                Some("Buffer C")
                            } else if fp.contains("buffer03") {
                                Some("Buffer D")
                            } else {
                                None
                            };

                            if let Some(dest_name) = dest_name {
                                let src_idx = match pass.name.as_str() {
                                    "Buffer A" => 0,
                                    "Buffer B" => 1,
                                    "Buffer C" => 2,
                                    "Buffer D" => 3,
                                    _ => 4,
                                };
                                let dest_idx = match dest_name {
                                    "Buffer A" => 0,
                                    "Buffer B" => 1,
                                    "Buffer C" => 2,
                                    "Buffer D" => 3,
                                    _ => 4,
                                };

                                let node_input = if dest_idx >= src_idx {
                                    NodeInput::Feedback(dest_name.to_string())
                                } else {
                                    NodeInput::Texture(dest_name.to_string())
                                };

                                match &node_input {
                                    NodeInput::External(ext_name) => {
                                        external_textures.get(ext_name).copied().unwrap_or(&dummy_view)
                                    }
                                    NodeInput::Texture(name) => {
                                        if self.render_graph.feedback_texture_views.contains_key(name) {
                                            let views = &self.render_graph.feedback_texture_views[name];
                                            let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                            if swapped {
                                                &views.1
                                            } else {
                                                &views.0
                                            }
                                        } else {
                                            self.render_graph.texture_views.get(name).unwrap_or(&dummy_view)
                                        }
                                    }
                                    NodeInput::Feedback(name) => {
                                        if let Some(views) = self.render_graph.feedback_texture_views.get(name) {
                                            let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                            if swapped {
                                                &views.0
                                            } else {
                                                &views.1
                                            }
                                        } else {
                                            &dummy_view
                                        }
                                    }
                                }
                            } else {
                                &dummy_view
                            }
                        } else {
                            &dummy_view
                        };
                        channel_views.insert(input.channel, view);
                    }

                    for n in 0..10 {
                        let view = channel_views.get(&n).copied().unwrap_or(&dummy_view);
                        entries.push(wgpu::BindGroupEntry {
                            binding: (4 + n * 2) as u32,
                            resource: wgpu::BindingResource::TextureView(view),
                        });
                        entries.push(wgpu::BindGroupEntry {
                            binding: (4 + n * 2 + 1) as u32,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        });
                    }

                    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some(&format!("{} Graph Bind Group", pass.name)),
                        layout: self.bind_group_layout.as_ref().unwrap(),
                        entries: &entries,
                    });
                    node.bind_group = Some(bind_group);
                }
            }
        }

        if let Some(ref metadata) = self.isf_metadata {
            for node in &mut self.render_graph.nodes {
                if node.name == "__screen_blit" {
                    let blit_src = &node.inputs[0];
                    let view = match blit_src {
                        NodeInput::Texture(name) => {
                            if self.render_graph.feedback_texture_views.contains_key(name) {
                                let views = &self.render_graph.feedback_texture_views[name];
                                let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                if swapped { &views.1 } else { &views.0 }
                            } else {
                                self.render_graph.texture_views.get(name).unwrap_or(&dummy_view)
                            }
                        }
                        _ => &dummy_view,
                    };

                    let mut entries = vec![
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&dummy_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 24,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        },
                    ];

                    entries.push(wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(view),
                    });
                    entries.push(wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    });

                    for n in 1..10 {
                        entries.push(wgpu::BindGroupEntry {
                            binding: (4 + n * 2) as u32,
                            resource: wgpu::BindingResource::TextureView(&dummy_view),
                        });
                        entries.push(wgpu::BindGroupEntry {
                            binding: (4 + n * 2 + 1) as u32,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        });
                    }

                    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("__screen_blit Bind Group"),
                        layout: self.bind_group_layout.as_ref().unwrap(),
                        entries: &entries,
                    });
                    node.bind_group = Some(bind_group);
                    continue;
                }

                if node.name.starts_with("Pass ") {
                    let pass_idx: usize = node.name["Pass ".len()..].parse().unwrap_or(0);

                    let mut entries = vec![
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
                        },
                    ];

                    if let Some(ref isf_buf) = self.isf_uniform_buffer {
                        entries.push(wgpu::BindGroupEntry {
                            binding: 2,
                            resource: isf_buf.as_entire_binding(),
                        });
                    }

                    entries.push(wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&dummy_view),
                    });
                    entries.push(wgpu::BindGroupEntry {
                        binding: 24,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    });

                    let mut channel_views = std::collections::HashMap::new();
                    let has_audio_input = metadata.inputs.iter().any(|p| p.type_ == "audio" || p.type_ == "audioFFT");
                    let mut next_channel = if has_audio_input { 2 } else { 1 };
                    let mut mapped_first_image = false;

                    for param in &metadata.inputs {
                        match param.type_.as_str() {
                            "image" | "audio" | "audioFFT" | "texture" => {
                                let _channel_num = if param.type_ == "audio" {
                                    0
                                } else if param.type_ == "audioFFT" {
                                    1
                                } else {
                                    if !has_audio_input && !mapped_first_image {
                                        mapped_first_image = true;
                                        0
                                    } else {
                                        let ch = next_channel.min(9);
                                        next_channel += 1;
                                        ch
                                    }
                                };
                                let view_to_use = if param.type_ == "audio" {
                                    audio_view_isf_wave
                                } else if param.type_ == "audioFFT" {
                                    audio_view_isf_fft
                                } else {
                                    audio_view
                                };
                                channel_views.insert(_channel_num, view_to_use);
                            }
                            _ => {}
                        }
                    }

                    for (other_pass_idx, other_pass) in metadata.passes.iter().enumerate() {
                        if let Some(ref target) = other_pass.target {
                            let _ch = next_channel.min(9);
                            next_channel += 1;

                            let node_input = if other_pass_idx >= pass_idx {
                                NodeInput::Feedback(target.clone())
                            } else {
                                NodeInput::Texture(target.clone())
                            };

                            let view = match &node_input {
                                NodeInput::External(ext_name) => {
                                    external_textures.get(ext_name).copied().unwrap_or(&dummy_view)
                                }
                                NodeInput::Texture(name) => {
                                    if self.render_graph.feedback_texture_views.contains_key(name) {
                                        let views = &self.render_graph.feedback_texture_views[name];
                                        let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                        if swapped { &views.1 } else { &views.0 }
                                    } else {
                                        self.render_graph.texture_views.get(name).unwrap_or(&dummy_view)
                                    }
                                }
                                NodeInput::Feedback(name) => {
                                    if let Some(views) = self.render_graph.feedback_texture_views.get(name) {
                                        let swapped = self.render_graph.feedback_swapped.borrow()[name];
                                        if swapped { &views.0 } else { &views.1 }
                                    } else {
                                        &dummy_view
                                    }
                                }
                            };
                            channel_views.insert(_ch, view);
                        }
                    }

                    for n in 0..10 {
                        let view = channel_views.get(&n).copied().unwrap_or(&dummy_view);
                        entries.push(wgpu::BindGroupEntry {
                            binding: (4 + n * 2) as u32,
                            resource: wgpu::BindingResource::TextureView(view),
                        });
                        entries.push(wgpu::BindGroupEntry {
                            binding: (4 + n * 2 + 1) as u32,
                            resource: wgpu::BindingResource::Sampler(sampler),
                        });
                    }

                    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some(&format!("{} Graph Bind Group", node.name)),
                        layout: self.bind_group_layout.as_ref().unwrap(),
                        entries: &entries,
                    });
                    node.bind_group = Some(bind_group);
                }
            }
        }
    }
}
