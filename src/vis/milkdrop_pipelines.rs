use wgpu;
use std::borrow::Cow;
use crate::shaders::math_engine::WarpVertex;

/// MilkDrop multi-pass rendering pipelines.
///
/// Contains three render pipelines for the Decay, Warp, and Composite passes
/// used in MilkDrop preset rendering. Bind groups for warp and composite
/// are managed separately (recreated at runtime via bind_group module).
pub struct MilkDropPipelines {
    pub decay_pipeline: wgpu::RenderPipeline,
    pub warp_pipeline: wgpu::RenderPipeline,
    pub composite_pipeline: wgpu::RenderPipeline,
}

impl MilkDropPipelines {
    /// Creates all three multi-pass render pipelines.
    ///
    /// - Decay pipeline: fullscreen triangle with (Zero, Constant) blending,
    ///   uses its own pipeline layout with no bind groups.
    /// - Warp pipeline: renders warped mesh grid using WarpVertex layout,
    ///   uses the shared `pipeline_layout`.
    /// - Composite pipeline: fullscreen triangle (no input vertices),
    ///   uses the shared `pipeline_layout`.
    ///
    /// # Parameters
    /// - `warp_wgsl_source`: The dynamically compiled warp fragment shader WGSL.
    /// - `composite_wgsl_source`: The dynamically compiled composite fragment shader WGSL.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        texture_format: wgpu::TextureFormat,
        pipeline_layout: &wgpu::PipelineLayout,
        warp_wgsl_source: &str,
        composite_wgsl_source: &str,
    ) -> Self {
        // ── Decay pass pipeline ──────────────────────────────────────────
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
        let decay_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                    format: texture_format,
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
        });

        // ── Warp pass pipeline ──────────────────────────────────────────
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
            label: Some("Warp VS"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(warp_vs_src)),
        });
        let warp_fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Warp FS"),
            source: wgpu::ShaderSource::Wgsl(Cow::Owned(warp_wgsl_source.to_string())),
        });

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

        let warp_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Warp Pipeline"),
            layout: Some(pipeline_layout),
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
                    format: texture_format,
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

        // ── Composite pass pipeline ─────────────────────────────────────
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
            label: Some("Composite VS"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(comp_vs_src)),
        });
        let comp_fs = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Composite FS"),
            source: wgpu::ShaderSource::Wgsl(Cow::Owned(composite_wgsl_source.to_string())),
        });

        let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Composite Pipeline"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: &comp_vs,
                entry_point: "vs_main",
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_fs,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: texture_format,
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

        Self {
            decay_pipeline,
            warp_pipeline,
            composite_pipeline,
        }
    }
}
