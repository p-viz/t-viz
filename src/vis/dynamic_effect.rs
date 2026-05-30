use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline;
use crate::renderer::{RenderConfig, ShaderUniforms};
use crate::shaders::isf::IsfMetadata;
use crate::shaders::ShaderToyMetadata;
use crate::shaders::math_engine::{MathEngine, WarpVertex, GeometryVertex, DynamicDrawCall};
use super::VisualEffect;
use bytemuck::cast_slice;
use bytemuck::Zeroable;
use wgpu::util::DeviceExt;
use std::borrow::Cow;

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

    // Math Engine & MilkDrop fields
    math_engine: Option<MathEngine>,
    milkdrop_uniform_buffer: Option<wgpu::Buffer>,
    vertex_buffer: Option<wgpu::Buffer>,
    mesh_vertex_count: u32,

    // Custom shape and wave rendering fields
    geom_vertex_buffer: Option<wgpu::Buffer>,
    geom_draw_calls: Vec<DynamicDrawCall>,
    shape_fill_pipeline: Option<wgpu::RenderPipeline>,
    shape_fill_additive_pipeline: Option<wgpu::RenderPipeline>,
    line_pipeline: Option<wgpu::RenderPipeline>,
    line_additive_pipeline: Option<wgpu::RenderPipeline>,
    point_pipeline: Option<wgpu::RenderPipeline>,
    point_additive_pipeline: Option<wgpu::RenderPipeline>,

    // Decay pass
    decay_factor: f32,
    decay_pipeline: Option<wgpu::RenderPipeline>,

    // Warp & Composite shader sources and pipelines (multi-pass)
    warp_wgsl_source: Option<String>,
    composite_wgsl_source: Option<String>,
    warp_pipeline: Option<wgpu::RenderPipeline>,
    warp_bind_group: Option<wgpu::BindGroup>,
    composite_pipeline: Option<wgpu::RenderPipeline>,
    composite_bind_group: Option<wgpu::BindGroup>,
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
            math_engine,
            milkdrop_uniform_buffer: None,
            vertex_buffer: None,
            mesh_vertex_count: 0,
            geom_vertex_buffer: None,
            geom_draw_calls: Vec::new(),
            shape_fill_pipeline: None,
            shape_fill_additive_pipeline: None,
            line_pipeline: None,
            line_additive_pipeline: None,
            point_pipeline: None,
            point_additive_pipeline: None,
            decay_factor: 1.0,
            decay_pipeline: None,
            warp_wgsl_source,
            composite_wgsl_source,
            warp_pipeline: None,
            warp_bind_group: None,
            composite_pipeline: None,
            composite_bind_group: None,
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
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ];

        // ISF uniform buffer at binding 2
        if let Some(ref metadata) = self.isf_metadata {
            let isf_buffer_size = calculate_isf_buffer_size(&metadata.inputs);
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
                self.isf_uniform_data = create_isf_uniform_data(&metadata.inputs);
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

        // MilkDrop uniforms at binding 25
        if self.math_engine.is_some() {
            layout_entries.push(wgpu::BindGroupLayoutEntry {
                binding: 25,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(128), // 32 floats = 128 bytes
                },
                count: None,
            });

            // Initialize MilkDrop uniform buffer (q1..q32)
            let q_data = [0.0f32; 32];
            self.milkdrop_uniform_buffer = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} MilkDrop Uniforms", self.name)),
                contents: bytemuck::cast_slice(&q_data),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }));

            // Allocate vertex buffer for 32x24 mesh grid (4608 vertices * 16 bytes = 73,728 bytes)
            let dummy_mesh = vec![WarpVertex { position: [0.0, 0.0], uv: [0.0, 0.0] }; 4608];
            self.vertex_buffer = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} Mesh Vertex Buffer", self.name)),
                contents: bytemuck::cast_slice(&dummy_mesh),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }));
            self.mesh_vertex_count = 4608;

            // Allocate a large vertex buffer for custom geometry (e.g. 65536 vertices)
            let dummy_geom = vec![GeometryVertex { position: [0.0, 0.0], color: [0.0, 0.0, 0.0, 0.0] }; 65536];
            self.geom_vertex_buffer = Some(device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(&format!("{} Geometry Vertex Buffer", self.name)),
                contents: bytemuck::cast_slice(&dummy_geom),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            }));

            // Compile pass-through VS/FS shader modules for geometry
            let geom_vs_src = r#"
                struct VertexInput {
                    @location(0) position: vec2<f32>,
                    @location(1) color: vec4<f32>,
                };
                struct VertexOutput {
                    @builtin(position) position: vec4<f32>,
                    @location(0) color: vec4<f32>,
                };
                @vertex
                fn vs_main(in: VertexInput) -> VertexOutput {
                    var out: VertexOutput;
                    out.position = vec4<f32>(in.position, 0.0, 1.0);
                    out.color = in.color;
                    return out;
                }
            "#;
            let geom_fs_src = r#"
                struct VertexOutput {
                    @builtin(position) position: vec4<f32>,
                    @location(0) color: vec4<f32>,
                };
                @fragment
                fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
                    return in.color;
                }
            "#;
            let geom_vs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Geom VS"),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(geom_vs_src)),
            });
            let geom_fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Geom FS"),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(geom_fs_src)),
            });

            let geom_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Geom Pipeline Layout"),
                bind_group_layouts: &[],
                push_constant_ranges: &[],
            });

            let geom_vertex_layouts = vec![wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GeometryVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x2,
                    },
                    wgpu::VertexAttribute {
                        offset: 8,
                        shader_location: 1,
                        format: wgpu::VertexFormat::Float32x4,
                    },
                ],
            }];

            let standard_blend = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                    operation: wgpu::BlendOperation::Add,
                },
            };

            let additive_blend = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::SrcAlpha,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::One,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            };

            let create_geom_pipeline = |topology: wgpu::PrimitiveTopology, blend: wgpu::BlendState| -> wgpu::RenderPipeline {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(&format!("Geom Pipeline {:?}", topology)),
                    layout: Some(&geom_layout),
                    vertex: wgpu::VertexState {
                        module: &geom_vs,
                        entry_point: "vs_main",
                        buffers: &geom_vertex_layouts,
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &geom_fs,
                        entry_point: "fs_main",
                        targets: &[Some(wgpu::ColorTargetState {
                            format: config.texture_format,
                            blend: Some(blend),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: wgpu::PipelineCompilationOptions::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology,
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

            self.shape_fill_pipeline = Some(create_geom_pipeline(wgpu::PrimitiveTopology::TriangleList, standard_blend));
            self.shape_fill_additive_pipeline = Some(create_geom_pipeline(wgpu::PrimitiveTopology::TriangleList, additive_blend));
            self.line_pipeline = Some(create_geom_pipeline(wgpu::PrimitiveTopology::LineStrip, standard_blend));
            self.line_additive_pipeline = Some(create_geom_pipeline(wgpu::PrimitiveTopology::LineStrip, additive_blend));
            self.point_pipeline = Some(create_geom_pipeline(wgpu::PrimitiveTopology::PointList, standard_blend));
            self.point_additive_pipeline = Some(create_geom_pipeline(wgpu::PrimitiveTopology::PointList, additive_blend));

            // Decay pass pipeline — fullscreen triangle with (Zero, Constant) blending
            let decay_vs_src = r#"
                struct VertexOutput {
                    @builtin(position) position: vec4<f32>,
                };
                @vertex
                fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOutput {
                    let x = f32(i32(idx) & 1) * 4.0 - 1.0;
                    let y = f32(i32(idx) & 2) * 2.0 - 1.0;
                    return VertexOutput(vec4<f32>(x, y, 0.0, 1.0));
                }
            "#;
            let decay_fs_src = r#"
                @fragment
                fn fs_main() -> @location(0) vec4<f32> {
                    return vec4<f32>(0.0);
                }
            "#;
            let decay_vs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Decay VS"),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(decay_vs_src)),
            });
            let decay_fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("Decay FS"),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(decay_fs_src)),
            });
            let decay_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("Decay Pipeline Layout"),
                bind_group_layouts: &[],
                push_constant_ranges: &[],
            });
            let decay_blend = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::Constant,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::Constant,
                    operation: wgpu::BlendOperation::Add,
                },
            };
            self.decay_pipeline = Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Decay Pipeline"),
                layout: Some(&decay_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &decay_vs,
                    entry_point: "vs_main",
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &decay_fs,
                    entry_point: "fs_main",
                    targets: &[Some(wgpu::ColorTargetState {
                        format: config.texture_format,
                        blend: Some(decay_blend),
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
        let dummy_view = dummy_view_helper(&self.dummy_texture);
        if self.math_engine.is_some() {
            self.recreate_bind_groups_milkdrop(device, &dummy_view, &dummy_view, &dummy_view);
        } else {
            self.recreate_bind_group(device, &dummy_view, &dummy_view);
        }

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(&format!("{} Pipeline Layout", self.name)),
            bind_group_layouts: &[self.bind_group_layout.as_ref().unwrap()],
            push_constant_ranges: &[],
        });

        if self.math_engine.is_some() && self.warp_wgsl_source.is_some() {
            // Compile Warp Shader Module
            let warp_fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("{} Warp FS", self.name)),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(self.warp_wgsl_source.as_ref().unwrap().clone())),
            });
            let warp_vs_src = r#"
                struct VertexInput {
                    @location(0) position: vec2<f32>,
                    @location(1) uv: vec2<f32>,
                };
                struct VertexOutput {
                    @builtin(position) position: vec4<f32>,
                    @location(0) uv: vec2<f32>,
                    @location(1) uv_orig: vec2<f32>,
                };
                @vertex
                fn vs_main(in: VertexInput) -> VertexOutput {
                    var out: VertexOutput;
                    out.position = vec4<f32>(in.position, 0.0, 1.0);
                    out.uv = in.uv;
                    out.uv_orig = in.position * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5, 0.5);
                    return out;
                }
            "#;
            let warp_vs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("{} Warp VS", self.name)),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(warp_vs_src)),
            });

            // Set up vertex buffer layout
            let vertex_buffers = vec![wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<WarpVertex>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Float32x2,
                    },
                    wgpu::VertexAttribute {
                        offset: 8,
                        shader_location: 1,
                        format: wgpu::VertexFormat::Float32x2,
                    },
                ],
            }];

            // Create Warp Pipeline
            self.warp_pipeline = Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("{} Warp Pipeline", self.name)),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &warp_vs,
                    entry_point: "vs_main",
                    buffers: &vertex_buffers,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &warp_fs,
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

            // Compile Composite Shader Module
            let comp_fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("{} Composite FS", self.name)),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(self.composite_wgsl_source.as_ref().unwrap().clone())),
            });
            let comp_vs_src = r#"
                struct VertexOutput {
                    @builtin(position) position: vec4<f32>,
                    @location(0) uv: vec2<f32>,
                    @location(1) uv_orig: vec2<f32>,
                };
                @vertex
                fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOutput {
                    let x = f32(i32(idx) & 1) * 4.0 - 1.0;
                    let y = f32(i32(idx) & 2) * 2.0 - 1.0;
                    let uv = vec2<f32>(x * 0.5 + 0.5, -y * 0.5 + 0.5);
                    return VertexOutput(
                        vec4<f32>(x, y, 0.0, 1.0),
                        uv,
                        uv,
                    );
                }
            "#;
            let comp_vs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("{} Composite VS", self.name)),
                source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(comp_vs_src)),
            });

            // Create Composite Pipeline
            self.composite_pipeline = Some(device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("{} Composite Pipeline", self.name)),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &comp_vs,
                    entry_point: "vs_main",
                    buffers: &[], // Fullscreen quad has no input vertex buffer
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &comp_fs,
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
    }

    fn update(
        &mut self,
        queue: &wgpu::Queue,
        features: &AudioFeatures,
        time: f32,
        dt: f32,
        resolution: (u32, u32),
    ) {
        // Run MathEngine per-frame equations
        if let Some(ref mut engine) = self.math_engine {
            engine.run_per_frame(features, time, dt, resolution);

            // Read fDecay from engine context after per_frame equations
            self.decay_factor = engine.get_param_float("fdecay", 0.98) as f32;

            // Upload q1..q32 to GPU uniform buffer
            let q_vals = engine.get_q_values();
            if let Some(ref buf) = self.milkdrop_uniform_buffer {
                queue.write_buffer(buf, 0, bytemuck::cast_slice(&q_vals));
            }

            // Generate warped grid mesh using CPU math engine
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
        }

        let is_milkdrop = self.math_engine.is_some();
        self.uniforms.update_with_milkdrop(features, time, dt, resolution, is_milkdrop);
        queue.write_buffer(
            self.uniform_buffer.as_ref().unwrap(),
            0,
            cast_slice(&[self.uniforms]),
        );
        queue.write_buffer(
            self.storage_buffer.as_ref().unwrap(),
            0,
            bytemuck::cast_slice(&features.bins),
        );
        
        // Write ISF uniform data if present
        if self.isf_metadata.is_some() {
            let isf_data = self.serialize_isf_data();
            if !isf_data.is_empty() {
                queue.write_buffer(
                    self.isf_uniform_buffer.as_ref().unwrap(),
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
        intermediate_view: Option<&wgpu::TextureView>,
        feedback_view: Option<&wgpu::TextureView>,
    ) {
        if self.math_engine.is_some() && self.warp_pipeline.is_some() {
            // Pass -1: Decay Pass — multiply feedback texture by fDecay before drawing new geometry
            if let Some(feedback_v) = feedback_view {
                if let Some(ref decay_pipe) = self.decay_pipeline {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Decay Pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: feedback_v,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        ..Default::default()
                    });
                    pass.set_pipeline(decay_pipe);
                    pass.set_blend_constant(wgpu::Color {
                        r: self.decay_factor as f64,
                        g: self.decay_factor as f64,
                        b: self.decay_factor as f64,
                        a: self.decay_factor as f64,
                    });
                    pass.draw(0..3, 0..1);
                }
            }

            // Pass 0: Custom Geometry Pass
            if let Some(feedback_v) = feedback_view {
                if !self.geom_draw_calls.is_empty() {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some(&format!("{} Custom Geometry Pass", self.name)),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: feedback_v,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        ..Default::default()
                    });
                    
                    pass.set_vertex_buffer(0, self.geom_vertex_buffer.as_ref().unwrap().slice(..));
                    
                    for draw in &self.geom_draw_calls {
                        if draw.vertex_count == 0 { continue; }
                        let pipeline = match draw.pipeline_type.as_str() {
                            "shape_fill" => self.shape_fill_pipeline.as_ref(),
                            "shape_fill_additive" => self.shape_fill_additive_pipeline.as_ref(),
                            "line" => self.line_pipeline.as_ref(),
                            "line_additive" => self.line_additive_pipeline.as_ref(),
                            "point" => self.point_pipeline.as_ref(),
                            "point_additive" => self.point_additive_pipeline.as_ref(),
                            _ => None,
                        };
                        if let Some(pipe) = pipeline {
                            pass.set_pipeline(pipe);
                            pass.draw(draw.vertex_offset..(draw.vertex_offset + draw.vertex_count), 0..1);
                        }
                    }
                }
            }

            // Pass 1: Warp Pass
            let warp_target = intermediate_view.expect("Warp target view (intermediate_view) must be provided for multi-pass effects!");
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(&format!("{} Warp Pass", self.name)),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: warp_target,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                pass.set_pipeline(self.warp_pipeline.as_ref().unwrap());
                pass.set_bind_group(0, self.warp_bind_group.as_ref().unwrap(), &[]);
                pass.set_vertex_buffer(0, self.vertex_buffer.as_ref().unwrap().slice(..));
                pass.draw(0..self.mesh_vertex_count, 0..1);
            }

            // Pass 2: Composite Pass
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(&format!("{} Composite Pass", self.name)),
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
                pass.set_pipeline(self.composite_pipeline.as_ref().unwrap());
                pass.set_bind_group(0, self.composite_bind_group.as_ref().unwrap(), &[]);
                pass.draw(0..3, 0..1);
            }
        } else {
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
            pass.set_pipeline(self.pipeline.as_ref().unwrap());
            pass.set_bind_group(0, self.bind_group.as_ref().unwrap(), &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn bind_audio_texture(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) {
        let dummy_view = dummy_view_helper(&self.dummy_texture);
        if self.math_engine.is_some() {
            self.recreate_bind_groups_milkdrop(device, view, &dummy_view, &dummy_view);
        } else {
            self.recreate_bind_group(device, view, &dummy_view);
        }
    }

    fn bind_textures(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        feedback_view: &wgpu::TextureView,
        intermediate_view: &wgpu::TextureView,
    ) {
        if self.math_engine.is_some() {
            self.recreate_bind_groups_milkdrop(device, audio_view, feedback_view, intermediate_view);
        } else {
            self.recreate_bind_group(device, audio_view, feedback_view);
        }
    }

    fn is_multi_pass(&self) -> bool {
        self.math_engine.is_some()
    }
}

fn dummy_view_helper(tex: &Option<wgpu::Texture>) -> wgpu::TextureView {
    tex.as_ref().unwrap().create_view(&wgpu::TextureViewDescriptor::default())
}

impl DynamicEffect {
    fn recreate_bind_groups_milkdrop(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        feedback_view: &wgpu::TextureView,
        intermediate_view: &wgpu::TextureView,
    ) {
        let sampler = self.sampler.as_ref().unwrap();
        let dummy_view = dummy_view_helper(&self.dummy_texture);

        // 1. Warp bind group entries (reads from feedback_view)
        let mut warp_entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
            },
        ];
        if self.isf_uniform_buffer.is_some() {
            warp_entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: self.isf_uniform_buffer.as_ref().unwrap().as_entire_binding(),
            });
        }
        warp_entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::TextureView(feedback_view),
        });
        warp_entries.push(wgpu::BindGroupEntry {
            binding: 24,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
        if let Some(ref buf) = self.milkdrop_uniform_buffer {
            warp_entries.push(wgpu::BindGroupEntry {
                binding: 25,
                resource: buf.as_entire_binding(),
            });
        }
        warp_entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(audio_view),
        });
        warp_entries.push(wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
        for n in 1..10 {
            warp_entries.push(wgpu::BindGroupEntry {
                binding: (4 + n * 2) as u32,
                resource: wgpu::BindingResource::TextureView(&dummy_view),
            });
            warp_entries.push(wgpu::BindGroupEntry {
                binding: (4 + n * 2 + 1) as u32,
                resource: wgpu::BindingResource::Sampler(sampler),
            });
        }
        self.warp_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("{} Warp Bind Group", self.name)),
            layout: self.bind_group_layout.as_ref().unwrap(),
            entries: &warp_entries,
        }));

        // 2. Composite bind group entries (reads from intermediate_view)
        let mut comp_entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),
            },
        ];
        if self.isf_uniform_buffer.is_some() {
            comp_entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: self.isf_uniform_buffer.as_ref().unwrap().as_entire_binding(),
            });
        }
        comp_entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::TextureView(intermediate_view),
        });
        comp_entries.push(wgpu::BindGroupEntry {
            binding: 24,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
        if let Some(ref buf) = self.milkdrop_uniform_buffer {
            comp_entries.push(wgpu::BindGroupEntry {
                binding: 25,
                resource: buf.as_entire_binding(),
            });
        }
        comp_entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(audio_view),
        });
        comp_entries.push(wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::Sampler(sampler),
        });
        for n in 1..10 {
            comp_entries.push(wgpu::BindGroupEntry {
                binding: (4 + n * 2) as u32,
                resource: wgpu::BindingResource::TextureView(&dummy_view),
            });
            comp_entries.push(wgpu::BindGroupEntry {
                binding: (4 + n * 2 + 1) as u32,
                resource: wgpu::BindingResource::Sampler(sampler),
            });
        }
        self.composite_bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("{} Composite Bind Group", self.name)),
            layout: self.bind_group_layout.as_ref().unwrap(),
            entries: &comp_entries,
        }));
    }

    fn recreate_bind_group(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        feedback_view: &wgpu::TextureView,
    ) {
        let sampler = self.sampler.as_ref().unwrap();
        let dummy_view = dummy_view_helper(&self.dummy_texture);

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

        // ISF uniform buffer at binding 2
        if self.isf_uniform_buffer.is_some() {
            entries.push(wgpu::BindGroupEntry {
                binding: 2,
                resource: self.isf_uniform_buffer.as_ref().unwrap().as_entire_binding(),
            });
        }

        // Feedback texture binding 3 and sampler binding 24
        entries.push(wgpu::BindGroupEntry {
            binding: 3,
            resource: wgpu::BindingResource::TextureView(feedback_view),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 24,
            resource: wgpu::BindingResource::Sampler(sampler),
        });

        // MilkDrop Q uniforms binding 25
        if let Some(ref buf) = self.milkdrop_uniform_buffer {
            entries.push(wgpu::BindGroupEntry {
                binding: 25,
                resource: buf.as_entire_binding(),
            });
        }

        // iChannels 0..10
        // iChannel0 binds the audio texture
        entries.push(wgpu::BindGroupEntry {
            binding: 4,
            resource: wgpu::BindingResource::TextureView(audio_view),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: 5,
            resource: wgpu::BindingResource::Sampler(sampler),
        });

        for n in 1..10 {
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

        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("{} Bind Group", self.name)),
            layout: self.bind_group_layout.as_ref().unwrap(),
            entries: &entries,
        }));
    }

    /// Serialize ISF parameter data to bytes for GPU upload.
    fn serialize_isf_data(&self) -> Vec<u8> {
        let metadata = match &self.isf_metadata {
            Some(m) => m,
            None => return Vec::new(),
        };
        create_isf_uniform_data(&metadata.inputs)
    }
}

fn align_to(offset: usize, alignment: usize) -> usize {
    (offset + alignment - 1) & !(alignment - 1)
}

/// Calculate the total byte size of ISF uniform data.
fn calculate_isf_buffer_size(params: &[crate::shaders::isf::IsfParam]) -> usize {
    let data = create_isf_uniform_data(params);
    data.len()
}

/// Create raw byte data for ISF uniform buffer from parameter defaults following Std140 alignment.
fn create_isf_uniform_data(params: &[crate::shaders::isf::IsfParam]) -> Vec<u8> {
    let mut data = Vec::new();
    for param in params {
        match param.type_.as_str() {
            "float" => {
                let val = param.default.as_ref()
                    .and_then(|v| v.as_f64().map(|f| f as f32)
                        .or_else(|| v.as_i64().map(|i| i as f32))
                        .or_else(|| v.as_bool().map(|b| if b { 1.0 } else { 0.0 })))
                    .unwrap_or(0.0);
                let current_len = data.len();
                let aligned = align_to(current_len, 4);
                data.resize(aligned, 0);
                data.extend_from_slice(&val.to_le_bytes());
            }
            "integer" | "long" => {
                let val = param.default.as_ref()
                    .and_then(|v| v.as_i64().map(|i| i as i32)
                        .or_else(|| v.as_f64().map(|f| f as i32))
                        .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 })))
                    .unwrap_or(0);
                let current_len = data.len();
                let aligned = align_to(current_len, 4);
                data.resize(aligned, 0);
                data.extend_from_slice(&val.to_le_bytes());
            }
            "color" => {
                let (r, g, b, a) = param.default.as_ref()
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        let r = arr.get(0).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let g = arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let b = arr.get(2).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let a = arr.get(3).and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                        (r, g, b, a)
                    })
                    .unwrap_or((1.0, 1.0, 1.0, 1.0));
                let current_len = data.len();
                let aligned = align_to(current_len, 16);
                data.resize(aligned, 0);
                data.extend_from_slice(&r.to_le_bytes());
                data.extend_from_slice(&g.to_le_bytes());
                data.extend_from_slice(&b.to_le_bytes());
                data.extend_from_slice(&a.to_le_bytes());
            }
            "point2D" => {
                let (x, y) = param.default.as_ref()
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        let x = arr.get(0).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        let y = arr.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                        (x, y)
                    })
                    .unwrap_or((0.0, 0.0));
                let current_len = data.len();
                let aligned = align_to(current_len, 8);
                data.resize(aligned, 0);
                data.extend_from_slice(&x.to_le_bytes());
                data.extend_from_slice(&y.to_le_bytes());
            }
            "bool" => {
                let val = param.default.as_ref()
                    .and_then(|v| v.as_bool().map(|b| if b { 1u32 } else { 0 })
                        .or_else(|| v.as_i64().map(|i| if i != 0 { 1u32 } else { 0 }))
                        .or_else(|| v.as_f64().map(|f| if f != 0.0 { 1u32 } else { 0 })))
                    .unwrap_or(0);
                let current_len = data.len();
                let aligned = align_to(current_len, 4);
                data.resize(aligned, 0);
                data.extend_from_slice(&val.to_le_bytes());
            }
            "image" | "audio" | "audioFFT" | "texture" => {
                // Skip texture/image parameters from the uniform buffer
            }
            _ => {
                // Default to float size (4 bytes)
                let val = param.default.as_ref()
                    .and_then(|v| v.as_f64().map(|f| f as f32))
                    .unwrap_or(0.0);
                let current_len = data.len();
                let aligned = align_to(current_len, 4);
                data.resize(aligned, 0);
                data.extend_from_slice(&val.to_le_bytes());
            }
        }
    }
    // Pad to 16 bytes alignment for the entire buffer
    let current_len = data.len();
    if current_len > 0 {
        let aligned = align_to(current_len, 16);
        data.resize(aligned, 0);
    }
    data
}
