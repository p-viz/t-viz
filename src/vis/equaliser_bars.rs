use super::VisualEffect;
use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline::{create_fullscreen_pipeline, create_linear_sampler};
use crate::renderer::{
    FullscreenQuadDraw, PassLoadOp, RenderConfig, RenderGraph, RenderGraphNode, ShaderUniforms,
};
use bytemuck::Zeroable;
use bytemuck::cast_slice;
use wgpu::util::DeviceExt;

pub struct EqualiserBarsEffect {
    name: String,
    render_graph: RenderGraph,
    uniform_buffer: Option<wgpu::Buffer>,
    storage_buffer: Option<wgpu::Buffer>,
    uniforms: ShaderUniforms,
    dummy_texture: Option<wgpu::Texture>,
    sampler: Option<wgpu::Sampler>,
}

impl Default for EqualiserBarsEffect {
    fn default() -> Self {
        Self::new()
    }
}

impl EqualiserBarsEffect {
    pub fn new() -> Self {
        Self {
            name: "Equaliser Bars".to_string(),
            render_graph: RenderGraph::new(),
            uniform_buffer: None,
            storage_buffer: None,
            uniforms: ShaderUniforms::zeroed(),
            dummy_texture: None,
            sampler: None,
        }
    }
}

impl VisualEffect for EqualiserBarsEffect {
    fn name(&self) -> &str {
        &self.name
    }

    fn init(&mut self, device: &wgpu::Device, config: &RenderConfig) {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/equaliser.wgsl"));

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
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Equaliser Bind Group Layout"),
            entries: &layout_entries,
        });

        self.uniform_buffer = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Equaliser Uniforms"),
                contents: cast_slice(&[self.uniforms]),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            }),
        );

        self.storage_buffer = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Equaliser Bins"),
                contents: bytemuck::cast_slice(&[0.0f32; 512]),
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            }),
        );

        // Create dummy texture for iChannel slots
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
        let dummy_view = dummy_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = create_linear_sampler(device);
        self.dummy_texture = Some(dummy_tex);
        self.sampler = Some(sampler);

        let mut bind_entries = vec![
            wgpu::BindGroupEntry {
                binding: 0,
                resource: self
                    .uniform_buffer
                    .as_ref()
                    .expect("uniform_buffer: set in init()")
                    .as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: self
                    .storage_buffer
                    .as_ref()
                    .expect("storage_buffer: set in init()")
                    .as_entire_binding(),
            },
        ];
        for n in 0..10 {
            bind_entries.push(wgpu::BindGroupEntry {
                binding: 4 + n * 2,
                resource: wgpu::BindingResource::TextureView(&dummy_view),
            });
            bind_entries.push(wgpu::BindGroupEntry {
                binding: 4 + n * 2 + 1,
                resource: wgpu::BindingResource::Sampler(
                    self.sampler.as_ref().expect("sampler: set in init()"),
                ),
            });
        }
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Equaliser Bind Group"),
            layout: &bind_group_layout,
            entries: &bind_entries,
        });

        let pipeline =
            create_fullscreen_pipeline(device, &shader, config.texture_format, &bind_group_layout);

        let mut graph = RenderGraph::new();
        graph.add_node(RenderGraphNode {
            name: "Equaliser Pass".to_string(),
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
        queue.write_buffer(
            self.storage_buffer
                .as_ref()
                .expect("storage_buffer: set in init()"),
            0,
            bytemuck::cast_slice(&features.bins),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::RenderConfig;

    #[test]
    fn test_equaliser_bars_name() {
        let effect = EqualiserBarsEffect::new();
        assert_eq!(effect.name(), "Equaliser Bars");
    }

    #[test]
    fn test_equaliser_bars_gpu_init() {
        let has_gpu = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                flags: wgpu::InstanceFlags::default(),
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                backend_options: wgpu::BackendOptions::default(),
                display: None,
            });
            instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .is_ok()
        });

        if !has_gpu {
            return;
        }

        let (device, _queue) = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                flags: wgpu::InstanceFlags::default(),
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                backend_options: wgpu::BackendOptions::default(),
                display: None,
            });
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .unwrap();
            adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .unwrap()
        });

        let config = RenderConfig {
            width: 80,
            height: 80,
            grid_width: 10,
            grid_height: 10,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: crate::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };

        let mut effect = EqualiserBarsEffect::new();
        effect.init(&device, &config);
        assert!(effect.uniform_buffer.is_some());
        assert!(effect.storage_buffer.is_some());
    }
}
