use super::VisualEffect;
use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline::create_fullscreen_pipeline;
use crate::renderer::{
    FullscreenQuadDraw, PassLoadOp, RenderConfig, RenderGraph, RenderGraphNode, ShaderUniforms,
};
use bytemuck::Zeroable;
use bytemuck::cast_slice;
use wgpu::util::DeviceExt;

pub struct GlitchCutEffect {
    name: String,
    render_graph: RenderGraph,
    uniform_buffer: Option<wgpu::Buffer>,
    uniforms: ShaderUniforms,
}

impl Default for GlitchCutEffect {
    fn default() -> Self {
        Self::new()
    }
}

impl GlitchCutEffect {
    pub fn new() -> Self {
        Self {
            name: "decrunching".to_string(),
            render_graph: RenderGraph::new(),
            uniform_buffer: None,
            uniforms: ShaderUniforms::zeroed(),
        }
    }
}

impl VisualEffect for GlitchCutEffect {
    fn name(&self) -> &str {
        &self.name
    }

    fn init(&mut self, device: &wgpu::Device, config: &RenderConfig) {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/glitch.wgsl"));

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Glitch Bind Group Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        self.uniform_buffer = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Glitch Uniforms"),
                contents: cast_slice(&[self.uniforms]),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }),
        );

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glitch Bind Group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self
                    .uniform_buffer
                    .as_ref()
                    .expect("uniform_buffer: set in init()")
                    .as_entire_binding(),
            }],
        });

        let pipeline =
            create_fullscreen_pipeline(device, &shader, config.texture_format, &bind_group_layout);

        let mut graph = RenderGraph::new();
        graph.add_node(RenderGraphNode {
            name: "Glitch Pass".to_string(),
            pipeline: Some(pipeline),
            bind_group: Some(bind_group),
            output: None,
            inputs: vec![],
            load_op: PassLoadOp::Clear(wgpu::Color::BLACK),
            draw_call: Box::new(FullscreenQuadDraw),
        });

        let _ = graph.compile(device, config);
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
        self.uniforms.update(features, time, dt, resolution);
        queue.write_buffer(
            self.uniform_buffer
                .as_ref()
                .expect("uniform_buffer: set in init()"),
            0,
            cast_slice(&[self.uniforms]),
        );
    }

    fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_view: &wgpu::TextureView,
        _intermediate_view: Option<&wgpu::TextureView>,
        _feedback_view: Option<&wgpu::TextureView>,
    ) {
        let external_textures: [(String, &wgpu::TextureView); 0] = [];
        self.render_graph.execute(
            encoder,
            target_view,
            &external_textures,
            &AudioFeatures::default(),
        );
    }

    fn render_graph(&self) -> Option<&RenderGraph> {
        Some(&self.render_graph)
    }
}
