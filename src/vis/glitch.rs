use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline::create_fullscreen_pipeline;
use crate::renderer::{RenderConfig, ShaderUniforms};
use super::VisualEffect;
use bytemuck::cast_slice;
use bytemuck::Zeroable;
use wgpu::util::DeviceExt;

pub struct GlitchCutEffect {
    name: String,
    pipeline: Option<wgpu::RenderPipeline>,
    bind_group: Option<wgpu::BindGroup>,
    uniform_buffer: Option<wgpu::Buffer>,
    uniforms: ShaderUniforms,
}

impl GlitchCutEffect {
    pub fn new() -> Self {
        Self {
            name: "Glitch Cut".to_string(),
            pipeline: None,
            bind_group: None,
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

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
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

        self.bind_group = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glitch Bind Group"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()").as_entire_binding(),
            }],
        }));

        self.pipeline = Some(create_fullscreen_pipeline(
            device,
            &shader,
            config.texture_format,
            &bind_group_layout,
        ));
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
             self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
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
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Glitch Render Pass"),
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
        pass.set_pipeline(self.pipeline.as_ref().expect("pipeline: set in init()"));
        pass.set_bind_group(0, self.bind_group.as_ref().expect("bind_group: set in init()"), &[]);
        pass.draw(0..3, 0..1);
    }
}
