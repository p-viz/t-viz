use super::VisualEffect;
use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline;
use crate::renderer::{
    FullscreenQuadDraw, NodeInput, PassLoadOp, RenderConfig, RenderGraph, RenderGraphNode,
    ShaderUniforms,
};
use crate::shaders::ShaderToyMetadata;
use bytemuck::Zeroable;
use bytemuck::cast_slice;
use std::borrow::Cow;
use wgpu::util::DeviceExt;

pub struct ShaderToyEffect {
    name: String,
    bind_group_layout: Option<wgpu::BindGroupLayout>,
    uniform_buffer: Option<wgpu::Buffer>,
    storage_buffer: Option<wgpu::Buffer>,
    uniforms: ShaderUniforms,
    dummy_texture: Option<wgpu::Texture>,
    sampler: Option<wgpu::Sampler>,
    pub(crate) shadertoy_metadata: ShaderToyMetadata,
    render_graph: RenderGraph,
    bind_groups_dirty: bool,
}

impl ShaderToyEffect {
    pub fn new(name: impl Into<String>, shadertoy_metadata: ShaderToyMetadata) -> Self {
        Self {
            name: name.into(),
            bind_group_layout: None,
            uniform_buffer: None,
            storage_buffer: None,
            uniforms: ShaderUniforms::zeroed(),
            dummy_texture: None,
            sampler: None,
            shadertoy_metadata,
            render_graph: RenderGraph::new(),
            bind_groups_dirty: true,
        }
    }

    pub fn bind_group_layout(&self) -> Option<&wgpu::BindGroupLayout> {
        self.bind_group_layout.as_ref()
    }

    pub fn uniform_buffer(&self) -> Option<&wgpu::Buffer> {
        self.uniform_buffer.as_ref()
    }

    pub fn storage_buffer(&self) -> Option<&wgpu::Buffer> {
        self.storage_buffer.as_ref()
    }

    pub fn dummy_texture(&self) -> &Option<wgpu::Texture> {
        &self.dummy_texture
    }

    pub fn sampler(&self) -> Option<&wgpu::Sampler> {
        self.sampler.as_ref()
    }

    pub fn render_graph(&self) -> &RenderGraph {
        &self.render_graph
    }

    pub fn render_graph_mut(&mut self) -> &mut RenderGraph {
        &mut self.render_graph
    }
}

impl VisualEffect for ShaderToyEffect {
    fn name(&self) -> &str {
        &self.name
    }

    fn init(&mut self, device: &wgpu::Device, config: &RenderConfig) {
        let layout_entries =
            crate::vis::dynamic_effect::create_base_layout_entries(true, false, false);
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(&format!("{} BGL", self.name)),
            entries: &layout_entries,
        });
        self.bind_group_layout = Some(bgl);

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

        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Dummy iChannel Texture"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let sampler = pipeline::create_linear_sampler(device);
        self.dummy_texture = Some(dummy_tex);
        self.sampler = Some(sampler);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(&format!("{} Pipeline Layout", self.name)),
            bind_group_layouts: &[Some(
                self.bind_group_layout
                    .as_ref()
                    .expect("bind_group_layout set in init()"),
            )],
            immediate_size: 0,
        });

        let mut graph = RenderGraph::new();
        for pass in &self.shadertoy_metadata.passes {
            if pass.type_ == "common" || pass.type_ == "sound" {
                continue;
            }
            let is_image = pass.type_ == "image";
            let output = if is_image {
                None
            } else {
                Some(pass.name.clone())
            };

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

            let vs_module =
                device.create_shader_module(wgpu::include_wgsl!("shaders/fullscreen_quad.wgsl"));
            let fs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("{} Pass Shader: {}", self.name, pass.name)),
                source: wgpu::ShaderSource::Wgsl(Cow::Owned(
                    pass.wgsl.as_ref().expect("pass WGSL source loaded").clone(),
                )),
            });

            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("{} Pass Pipeline: {}", self.name, pass.name)),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &vs_module,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &fs_module,
                    entry_point: Some("fs_main"),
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
                multiview_mask: None,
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
        let _ = graph.compile(device, config);
        self.render_graph = graph;
        self.bind_groups_dirty = true;
    }

    fn update(
        &mut self,
        queue: &wgpu::Queue,
        features: &AudioFeatures,
        time: f32,
        dt: f32,
        resolution: (u32, u32),
    ) {
        for swapped in self.render_graph.feedback_swapped.borrow_mut().values_mut() {
            *swapped = !*swapped;
        }
        self.uniforms.update(features, time, dt, resolution);
        queue.write_buffer(
            self.uniform_buffer
                .as_ref()
                .expect("uniform_buffer set in init()"),
            0,
            cast_slice(&[self.uniforms]),
        );
        queue.write_buffer(
            self.storage_buffer
                .as_ref()
                .expect("storage_buffer set in init()"),
            0,
            bytemuck::cast_slice(&features.bins),
        );
    }

    fn render(
        &self,
        _encoder: &mut wgpu::CommandEncoder,
        _target_view: &wgpu::TextureView,
        _intermediate_view: Option<&wgpu::TextureView>,
        _feedback_view: Option<&wgpu::TextureView>,
    ) {
    }

    fn bind_audio_texture(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        _audio_view_isf_fft: &wgpu::TextureView,
        _audio_view_isf_wave: &wgpu::TextureView,
    ) {
        self.bind_groups_dirty = true;
        crate::vis::dynamic_effect::recreate_shadertoy_bind_groups(self, device, audio_view);
    }

    fn bind_textures(
        &mut self,
        device: &wgpu::Device,
        audio_view: &wgpu::TextureView,
        _audio_view_isf_fft: &wgpu::TextureView,
        _audio_view_isf_wave: &wgpu::TextureView,
        _feedback_view: &wgpu::TextureView,
        _intermediate_view: &wgpu::TextureView,
    ) {
        if !self.bind_groups_dirty {
            return;
        }
        crate::vis::dynamic_effect::recreate_shadertoy_bind_groups(self, device, audio_view);
        self.bind_groups_dirty = false;
    }

    fn is_multi_pass(&self) -> bool {
        let pass_count = self
            .shadertoy_metadata
            .passes
            .iter()
            .filter(|p| p.type_ != "common")
            .count();
        pass_count > 1
    }

    fn render_graph(&self) -> Option<&RenderGraph> {
        Some(&self.render_graph)
    }
}
