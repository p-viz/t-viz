use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::engine::state::TransientState;
use crate::fft::features::AudioFeatures;
use crate::renderer::pipeline;
use crate::renderer::texture;
use crate::renderer::{GpuError, RenderConfig, RenderTexture};
use crate::vis::EffectRegistry;

const BUFFER_STATE_UNMAPPED: usize = 0;
const BUFFER_STATE_MAPPING: usize = 1;
const BUFFER_STATE_MAPPED: usize = 2;

pub struct TransitionState {
    pub active: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub progress: f32,
    pub old_texture: wgpu::Texture,
    pub new_texture: wgpu::Texture,
    pub old_effect_index: usize,
    pub new_effect_index: usize,
    pub transition_pipeline: wgpu::RenderPipeline,
    pub transition_bind_group: wgpu::BindGroup,
    pub transition_uniform_buffer: wgpu::Buffer,
    pub old_is_multi_pass: bool,
    pub new_is_multi_pass: bool,
    pub transition_mode: u32,
    pub resolution: (u32, u32),
    /// True once the incoming MilkDrop preset's feedback buffer has been
    /// one-shot seeded from `old_texture` on the first transition frame.
    pub feedback_seeded: bool,
}

impl TransitionState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        config: &RenderConfig,
        sampler: &wgpu::Sampler,
        transition_pipeline: &wgpu::RenderPipeline,
        transition_bind_group_layout: &wgpu::BindGroupLayout,
        old_effect_index: usize,
        new_effect_index: usize,
        duration: f32,
        transition_mode: u32,
    ) -> Self {
        let old_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Transition Old Texture"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });

        let new_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Transition New Texture"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });

        let old_view = old_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let new_view = new_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let transition_uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Transition Uniform Buffer"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let transition_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Transition Bind Group"),
            layout: transition_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&old_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&new_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &transition_uniform_buffer,
                        offset: 0,
                        size: None,
                    }),
                },
            ],
        });

        Self {
            active: true,
            elapsed: 0.0,
            duration,
            progress: 0.0,
            old_texture,
            new_texture,
            old_effect_index,
            new_effect_index,
            transition_pipeline: transition_pipeline.clone(),
            transition_bind_group,
            transition_uniform_buffer,
            old_is_multi_pass: false,
            new_is_multi_pass: false,
            transition_mode,
            resolution: (config.width, config.height),
            feedback_seeded: false,
        }
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        // Clamp per-frame step so a brief hitch never skips the transition in one frame.
        self.elapsed += dt.clamp(0.0, 0.05);
        self.progress = (self.elapsed / self.duration).min(1.0);
        self.elapsed >= self.duration
    }

    pub fn transition_progress(&self) -> f32 {
        self.progress.clamp(0.0, 1.0)
    }
}

#[derive(Clone, Debug)]
struct PendingTransition {
    old_effect_index: usize,
    new_effect_index: usize,
    duration: f32,
    mode: u32,
}

#[cfg(target_os = "linux")]
fn pin_loaded_gl_driver_libs() {
    use std::ffi::{CStr, c_char, c_int, c_void};

    // Standard Linux/glibc dlopen flags (from <dlfcn.h>).
    const RTLD_LAZY: c_int = 0x00001;
    const RTLD_NOLOAD: c_int = 0x00004;
    const RTLD_NODELETE: c_int = 0x01000;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    }

    // On WSLg with Mesa's `d3d12` Gallium driver, the D3D12/UMD libraries
    // register pthread TLS destructors. Because `t-viz` runs on a spawned
    // thread (`visualizer-main`) and `wgpu-hal` dynamically loads/unloads
    // `libEGL.so.1`, `dlclose` on teardown can unmap those DSOs before glibc
    // runs thread-exit TLS destructors, causing a SIGSEGV on exit. Promoting
    // already-loaded EGL/D3D12 DSOs to `RTLD_NODELETE` prevents unmapping
    // while remaining a no-op for libraries that are not loaded.
    const LIBS: &[&CStr] = &[
        c"libEGL.so.1",
        c"libEGL_mesa.so.0",
        c"libd3d12.so",
        c"libd3d12core.so",
        c"libdxcore.so",
        c"libnvwgf2umx.so",
    ];

    for lib in LIBS {
        // SAFETY: `RTLD_NOLOAD | RTLD_NODELETE` only marks an already-loaded
        // shared object as non-unmappable and never loads new code.
        unsafe {
            let _ = dlopen(lib.as_ptr(), RTLD_LAZY | RTLD_NOLOAD | RTLD_NODELETE);
        }
    }
}

pub struct GpuRenderer {
    pub config: RenderConfig,
    pub render_target: RenderTexture,
    pub feedback_target: RenderTexture,
    pub intermediate_target: RenderTexture,
    pub secondary_texture: Option<RenderTexture>,
    pub readback_buffers: [wgpu::Buffer; 3],
    pub mapped_flags: [Arc<AtomicUsize>; 3],
    pub mapping_ids: [Arc<AtomicUsize>; 3],
    pub current_write_buffer_idx: usize,
    pub readback_ready_idx: Option<usize>,
    pub padded_bytes_per_row: u32,
    pub transition: Option<TransitionState>,
    pending_transition: Option<PendingTransition>,
    /// Set on instant (non-crossfaded) preset switches so the incoming MilkDrop
    /// effect gets a one-shot feedback seed from the outgoing `render_target`.
    pending_feedback_seed: bool,
    pub sampler: wgpu::Sampler,
    pub effects: Arc<Mutex<Option<EffectRegistry>>>,
    pub last_successful_index: Option<usize>,
    pub transient_state: Option<Arc<Mutex<TransientState>>>,
    pub audio_texture: Option<crate::renderer::AudioTexture>,
    pub audio_texture_isf_fft: Option<crate::renderer::AudioTexture>,
    pub audio_texture_isf_wave: Option<crate::renderer::AudioTexture>,
    pub glitch_cut_effect: Option<Box<dyn crate::vis::VisualEffect>>,
    pub pending_glitch_render: bool,
    pub transition_pipeline: wgpu::RenderPipeline,
    pub transition_bind_group_layout: wgpu::BindGroupLayout,
    pub cached_effect_name: String,
    pub cached_shader_type: String,
    pub query_set: Option<wgpu::QuerySet>,
    pub resolve_buffer: Option<wgpu::Buffer>,
    pub resolve_buffer_mapped: Option<wgpu::Buffer>,
    pub timestamp_period: f32,
    pub frame_query_index: u32,
    pub profiling_enabled: bool,
    // Drop GPU resources before queue/device/adapter/instance so EGL/Vulkan
    // teardown runs in valid dependency order.
    pub queue: Arc<wgpu::Queue>,
    pub device: Arc<wgpu::Device>,
    pub adapter: wgpu::Adapter,
    pub instance: wgpu::Instance,
}

impl Drop for GpuRenderer {
    fn drop(&mut self) {
        crate::vis::milkdrop_effect::clear_all_static_caches();
    }
}

impl GpuRenderer {
    pub async fn new(config: &RenderConfig) -> Result<Self, GpuError> {
        // Clear any process-global MilkDrop GPU caches from a prior wgpu::Instance
        // so wgpu 30's Instance-local DeviceId cannot alias across instances.
        crate::vis::milkdrop_effect::clear_all_static_caches();
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
        if cfg!(target_os = "linux") {
            desc.flags |= wgpu::InstanceFlags::DISCARD_HAL_LABELS;
        }
        let instance = wgpu::Instance::new(desc);

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: None,
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|_| GpuError::NoAdapter)?;

        let info = adapter.get_info();
        #[cfg(target_os = "linux")]
        if info.backend == wgpu::Backend::Gl {
            pin_loaded_gl_driver_libs();
        }
        tracing::info!(
            "Using GPU adapter: {} ({:?}) on backend {:?}",
            info.name,
            info.device_type,
            info.backend
        );

        let profiling_enabled = config.enable_profiling;
        let mut required_features = if profiling_enabled
            && adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY)
            && adapter
                .features()
                .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        {
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
        } else {
            if profiling_enabled {
                tracing::warn!(
                    "GPU profiling requested but adapter does not support TIMESTAMP_QUERY or TIMESTAMP_QUERY_INSIDE_ENCODERS — disabling profiling"
                );
            }
            wgpu::Features::empty()
        };
        if adapter
            .features()
            .contains(wgpu::Features::FLOAT32_FILTERABLE)
        {
            required_features |= wgpu::Features::FLOAT32_FILTERABLE;
        }

        let required_limits = if info.backend == wgpu::Backend::Gl {
            adapter.limits()
        } else {
            wgpu::Limits::default()
        };

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Visualizer Device"),
                required_features,
                required_limits,
                // Limit sub-allocated block sizes to 16 MB..64 MB (matching g-viz)
                // to prevent wgpu-hal's Performance hint from reserving 256 MB+ blocks.
                memory_hints: wgpu::MemoryHints::Manual {
                    suballocated_device_memory_block_size: (16 * 1024 * 1024)..(64 * 1024 * 1024),
                },
                experimental_features: wgpu::ExperimentalFeatures::default(),
                trace: wgpu::Trace::default(),
            })
            .await?;
        device.on_uncaptured_error(Arc::new(|err| {
            tracing::error!("wgpu uncaptured error: {err}");
        }));
        let device = Arc::new(device);
        let queue = Arc::new(queue);

        let (query_set, resolve_buffer, timestamp_period) = if profiling_enabled {
            let qs = device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("Timestamp Query Set"),
                count: 10,
                ty: wgpu::QueryType::Timestamp,
            });
            let rb = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Timestamp Resolve Buffer"),
                size: 10 * 8,
                usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            });
            let period = queue.get_timestamp_period();

            (Some(qs), Some(rb), period)
        } else {
            (None, None, 0.0)
        };

        let render_target = texture::create_render_texture(&device, config);
        let feedback_target = texture::create_render_texture(&device, config);
        let intermediate_target = texture::create_render_texture(&device, config);
        let (readback_buffer_0, padded_bytes_per_row) =
            texture::create_readback_buffer(&device, config.width, config.height);
        let (readback_buffer_1, _) =
            texture::create_readback_buffer(&device, config.width, config.height);
        let (readback_buffer_2, _) =
            texture::create_readback_buffer(&device, config.width, config.height);
        let mapped_flag_0 = Arc::new(AtomicUsize::new(BUFFER_STATE_UNMAPPED));
        let mapped_flag_1 = Arc::new(AtomicUsize::new(BUFFER_STATE_UNMAPPED));
        let mapped_flag_2 = Arc::new(AtomicUsize::new(BUFFER_STATE_UNMAPPED));
        let mapping_id_0 = Arc::new(AtomicUsize::new(0));
        let mapping_id_1 = Arc::new(AtomicUsize::new(0));
        let mapping_id_2 = Arc::new(AtomicUsize::new(0));

        let sampler = pipeline::create_linear_sampler(&device);
        let (transition_pipeline, transition_bind_group_layout) =
            pipeline::create_transition_pipeline(&device, config.texture_format);
        let audio_texture = texture::create_audio_texture(&device);
        let audio_texture_isf_fft = texture::create_audio_texture(&device);
        let audio_texture_isf_wave = texture::create_audio_texture(&device);

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            config: RenderConfig {
                width: config.width,
                height: config.height,
                grid_width: config.grid_width,
                grid_height: config.grid_height,
                texture_format: config.texture_format,
                transition_speed: config.transition_speed.clone(),
                grid_refresh_rate: config.grid_refresh_rate,
                enable_profiling: config.enable_profiling,
            },
            render_target,
            feedback_target,
            intermediate_target,
            secondary_texture: None,
            readback_buffers: [readback_buffer_0, readback_buffer_1, readback_buffer_2],
            mapped_flags: [mapped_flag_0, mapped_flag_1, mapped_flag_2],
            mapping_ids: [mapping_id_0, mapping_id_1, mapping_id_2],
            current_write_buffer_idx: 0,
            readback_ready_idx: None,
            padded_bytes_per_row,
            transition: None,
            pending_transition: None,
            pending_feedback_seed: false,
            sampler,
            effects: Arc::new(Mutex::new(None)),
            last_successful_index: None,
            transient_state: None,
            audio_texture: Some(audio_texture),
            audio_texture_isf_fft: Some(audio_texture_isf_fft),
            audio_texture_isf_wave: Some(audio_texture_isf_wave),
            glitch_cut_effect: None,
            pending_glitch_render: false,
            transition_pipeline,
            transition_bind_group_layout,
            cached_effect_name: String::new(),
            cached_shader_type: String::new(),
            query_set,
            resolve_buffer,
            resolve_buffer_mapped: None,
            timestamp_period,
            frame_query_index: 0,
            profiling_enabled,
        })
    }

    pub fn supports_background_gpu_compile(&self) -> bool {
        self.adapter.get_info().backend != wgpu::Backend::Gl
    }

    pub fn set_effect_registry(&mut self, mut registry: EffectRegistry) {
        registry.set_background_gpu_compile(self.supports_background_gpu_compile());
        *self.effects.lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);
    }

    pub fn set_transient_state(&mut self, state: Arc<Mutex<TransientState>>) {
        self.transient_state = Some(state);
    }

    pub fn set_glitch_cut_effect(&mut self, effect: Box<dyn crate::vis::VisualEffect>) {
        self.glitch_cut_effect = Some(effect);
    }

    pub fn render_glitch_cut(
        &mut self,
        features: &AudioFeatures,
        time_secs: f32,
        dt_secs: f32,
    ) -> Result<(), GpuError> {
        let effect = self
            .glitch_cut_effect
            .as_mut()
            .ok_or_else(|| GpuError::Other("Glitch cut effect not initialized".to_string()))?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Glitch Cut Encoder"),
            });

        effect.update(
            &self.queue,
            features,
            time_secs,
            dt_secs,
            (self.config.width, self.config.height),
        );

        if let Some(graph) = effect.render_graph() {
            let external_textures: [(String, &wgpu::TextureView); 0] = [];
            graph.execute(
                &mut encoder,
                &self.render_target.view,
                &external_textures,
                features,
            );
        } else {
            effect.render(&mut encoder, &self.render_target.view, None, None);
        }

        self.queue.submit([encoder.finish()]);
        Ok(())
    }

    pub fn get_effects_clone(&self) -> Arc<Mutex<Option<EffectRegistry>>> {
        Arc::clone(&self.effects)
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: u32) -> Result<(), GpuError> {
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });

        self.config.grid_width = width;
        self.config.grid_height = height;

        // Auto-scale target resolution based on grid dimensions to preserve aspect ratio
        let cell_aspect_ratio = 0.5f32;
        self.config.width = width * scale;
        self.config.height = ((height as f32 * scale as f32) / cell_aspect_ratio).round() as u32;

        self.render_target = texture::create_render_texture(&self.device, &self.config);
        self.feedback_target = texture::create_render_texture(&self.device, &self.config);
        self.intermediate_target = texture::create_render_texture(&self.device, &self.config);
        self.secondary_texture = None;

        let (buffer_0, padded) =
            texture::create_readback_buffer(&self.device, self.config.width, self.config.height);
        let (buffer_1, _) =
            texture::create_readback_buffer(&self.device, self.config.width, self.config.height);
        let (buffer_2, _) =
            texture::create_readback_buffer(&self.device, self.config.width, self.config.height);
        self.readback_buffers = [buffer_0, buffer_1, buffer_2];
        self.padded_bytes_per_row = padded;

        self.mapped_flags[0].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
        self.mapped_flags[1].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
        self.mapped_flags[2].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
        self.mapping_ids[0].fetch_add(1, Ordering::SeqCst);
        self.mapping_ids[1].fetch_add(1, Ordering::SeqCst);
        self.mapping_ids[2].fetch_add(1, Ordering::SeqCst);
        self.current_write_buffer_idx = 0;
        self.readback_ready_idx = None;

        if let Some(ref mut registry) = *self.effects.lock().unwrap_or_else(|e| e.into_inner()) {
            registry.init_all(&self.device, &self.config);
        }

        self.audio_texture = Some(texture::create_audio_texture(&self.device));
        self.audio_texture_isf_fft = Some(texture::create_audio_texture(&self.device));
        self.audio_texture_isf_wave = Some(texture::create_audio_texture(&self.device));

        self.transition = None;
        self.pending_feedback_seed = false;

        Ok(())
    }

    pub fn effect_count(&self) -> usize {
        self.effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or(0, |r| r.len())
    }

    pub fn active_effect_name(&self) -> String {
        self.effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or(String::new(), |r| r.active_name().to_string())
    }

    pub fn active_effect_index(&self) -> usize {
        self.effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or(0, |r| r.active_index())
    }

    pub fn activate_effect(&mut self, index: usize) {
        if let Some(ref mut registry) = *self.effects.lock().unwrap_or_else(|e| e.into_inner()) {
            let prev = registry.active_index();
            // Clear global megabuf so the new MilkDrop preset doesn't see stale data from previous presets.
            l_viz::milkdrop_engine::math_expr::get_gmegabuf()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            registry.activate(index);
            if self.last_successful_index.is_some() && index != prev {
                self.pending_feedback_seed = true;
            }
        }
    }

    pub fn render_frame(
        &mut self,
        features: &AudioFeatures,
        time_secs: f32,
        dt_secs: f32,
        is_milkdrop: bool,
    ) -> Result<(), GpuError> {
        let (at_view, at_fft_view, at_wave_view) = if let (Some(at), Some(at_fft), Some(at_wave)) = (
            &self.audio_texture,
            &self.audio_texture_isf_fft,
            &self.audio_texture_isf_wave,
        ) {
            (&at.view, &at_fft.view, &at_wave.view)
        } else {
            return Err(GpuError::Other(
                "Audio textures not initialized".to_string(),
            ));
        };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Frame Encoder"),
            });

        if let Some(query_set) = &self.query_set {
            encoder.write_timestamp(query_set, self.frame_query_index);
            self.frame_query_index += 1;
        }

        let mut registry_guard = self
            .effects
            .lock()
            .map_err(|_| GpuError::Other("Effects mutex poisoned".to_string()))?;
        let registry = registry_guard
            .as_mut()
            .ok_or_else(|| GpuError::Other("No effects registered".to_string()))?;

        // Determine if we should use the multi-pass rendering pipeline for this frame.
        let use_multi_pass = if let Some(ref transition) = self.transition {
            transition.new_is_multi_pass
        } else {
            if let Ok(active_effect) =
                registry.get_or_compile_effect(registry.active, &self.device, &self.config)
            {
                active_effect.is_multi_pass()
            } else {
                false
            }
        };

        if !use_multi_pass {
            // Swap render targets to alternate read/write targets (feedback ping-pong)
            std::mem::swap(&mut self.render_target, &mut self.feedback_target);
        }

        if let Some(query_set) = &self.query_set {
            encoder.write_timestamp(query_set, self.frame_query_index);
            self.frame_query_index += 1;
        }

        let mut clear_transition = false;
        let mut target_active_idx = None;

        if let Some(ref mut transition) = self.transition {
            let done = transition.tick(dt_secs);

            let old_view = transition
                .old_texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let new_view = transition
                .new_texture
                .create_view(&wgpu::TextureViewDescriptor::default());

            // Compile on-demand old_effect
            let mut old_compiled = false;
            let old_res = registry.get_or_compile_effect(
                transition.old_effect_index,
                &self.device,
                &self.config,
            );
            match old_res {
                Ok(old_effect) => {
                    old_effect.update(
                        &self.queue,
                        features,
                        time_secs,
                        dt_secs,
                        (self.config.width, self.config.height),
                    );
                    old_effect.bind_textures(
                        &self.device,
                        at_view,
                        at_fft_view,
                        at_wave_view,
                        &self.feedback_target.view,
                        &self.intermediate_target.view,
                    );
                    if let Some(graph) = old_effect.render_graph() {
                        let external_textures = [("audio".to_string(), at_view)];
                        graph.execute_with_callback(
                            &mut encoder,
                            &old_view,
                            &external_textures,
                            features,
                            |enc, node_name| {
                                if node_name == "Composite Pass" && old_effect.is_milkdrop() {
                                    old_effect.render_blurs(enc, &self.device);
                                }
                            },
                        );
                    } else {
                        old_effect.render(
                            &mut encoder,
                            &old_view,
                            Some(&self.intermediate_target.view),
                            Some(&self.feedback_target.view),
                        );
                    }
                    old_compiled = true;
                }
                Err(e) => {
                    let name = registry.presets
                        [transition.old_effect_index % registry.presets.len()]
                    .name
                    .clone();
                    let ctx = crate::shaders::error_log::ShaderErrorContext::for_file(
                        crate::shaders::error_log::ShaderStage::Pipeline,
                        format!("transition-from:{}", name),
                    );
                    crate::shaders::log_shader_error_with(&name, &e, Some(&ctx));
                    if let Some(ref state_arc) = self.transient_state
                        && let Ok(mut s) = state_arc.lock()
                    {
                        s.last_hot_reload_error = Some(e.clone());
                        s.hot_reload_error_frames_remaining = 120;
                    }
                }
            }

            // Compile on-demand new_effect
            let new_res = registry.get_or_compile_effect(
                transition.new_effect_index,
                &self.device,
                &self.config,
            );
            match new_res {
                Ok(new_effect) => {
                    new_effect.update(
                        &self.queue,
                        features,
                        time_secs,
                        dt_secs,
                        (self.config.width, self.config.height),
                    );
                    new_effect.bind_textures(
                        &self.device,
                        at_view,
                        at_fft_view,
                        at_wave_view,
                        &self.feedback_target.view,
                        &self.intermediate_target.view,
                    );
                    if old_compiled && !transition.feedback_seeded {
                        new_effect.seed_feedback_from(
                            &mut encoder,
                            &self.device,
                            &transition.old_texture,
                        );
                        transition.feedback_seeded = true;
                    }
                    if let Some(graph) = new_effect.render_graph() {
                        let external_textures = [("audio".to_string(), at_view)];
                        graph.execute_with_callback(
                            &mut encoder,
                            &new_view,
                            &external_textures,
                            features,
                            |enc, node_name| {
                                if node_name == "Composite Pass" && new_effect.is_milkdrop() {
                                    new_effect.render_blurs(enc, &self.device);
                                }
                            },
                        );
                    } else {
                        new_effect.render(
                            &mut encoder,
                            &new_view,
                            Some(&self.intermediate_target.view),
                            Some(&self.feedback_target.view),
                        );
                    }
                    if old_compiled {
                        // Write transition uniforms and render pass
                        let transition_uniforms = crate::renderer::TransitionUniforms::new(
                            transition.transition_progress(),
                            transition.transition_mode,
                            transition.resolution,
                        );
                        self.queue.write_buffer(
                            &transition.transition_uniform_buffer,
                            0,
                            bytemuck::cast_slice(&[transition_uniforms]),
                        );

                        {
                            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                label: Some("Transition Pass"),
                                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                    view: &self.render_target.view,
                                    resolve_target: None,
                                    ops: wgpu::Operations {
                                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                        store: wgpu::StoreOp::Store,
                                    },
                                    depth_slice: None,
                                })],
                                depth_stencil_attachment: None,
                                ..Default::default()
                            });
                            pass.set_pipeline(&transition.transition_pipeline);
                            pass.set_bind_group(0, &transition.transition_bind_group, &[]);
                            pass.draw(0..3, 0..1);
                        }

                        if done {
                            self.last_successful_index = Some(transition.new_effect_index);
                            clear_transition = true;
                        }
                    } else {
                        // Old effect failed to compile, but new effect succeeded.
                        // Abort transition and just render new effect directly on render_target.view
                        self.last_successful_index = Some(transition.new_effect_index);
                        target_active_idx = Some(transition.new_effect_index);
                        clear_transition = true;
                        if let Some(graph) = new_effect.render_graph() {
                            let external_textures = [("audio".to_string(), at_view)];
                            graph.execute_with_callback(
                                &mut encoder,
                                &self.render_target.view,
                                &external_textures,
                                features,
                                |enc, node_name| {
                                    if node_name == "Composite Pass" && new_effect.is_milkdrop() {
                                        new_effect.render_blurs(enc, &self.device);
                                    }
                                },
                            );
                        } else {
                            new_effect.render(
                                &mut encoder,
                                &self.render_target.view,
                                Some(&self.intermediate_target.view),
                                Some(&self.feedback_target.view),
                            );
                        }
                    }
                }
                Err(e) => {
                    // New effect failed to compile!
                    let name = registry.presets
                        [transition.new_effect_index % registry.presets.len()]
                    .name
                    .clone();
                    let ctx = crate::shaders::error_log::ShaderErrorContext::for_file(
                        crate::shaders::error_log::ShaderStage::Pipeline,
                        format!("transition-to:{}", name),
                    );
                    crate::shaders::log_shader_error_with(&name, &e, Some(&ctx));
                    tracing::warn!(
                        "New preset '{}' failed to compile: {}. Aborting transition.",
                        name,
                        e
                    );
                    if let Some(ref state_arc) = self.transient_state
                        && let Ok(mut s) = state_arc.lock()
                    {
                        s.last_hot_reload_error = Some(e.clone());
                        s.hot_reload_error_frames_remaining = 120;
                    }

                    // Abort transition, revert active to old_effect_index
                    let old_idx = transition.old_effect_index;
                    clear_transition = true;
                    target_active_idx = Some(old_idx);

                    // Try to compile and render old effect on render_target.view
                    if let Ok(old_effect) =
                        registry.get_or_compile_effect(old_idx, &self.device, &self.config)
                    {
                        self.last_successful_index = Some(old_idx);
                        old_effect.update(
                            &self.queue,
                            features,
                            time_secs,
                            dt_secs,
                            (self.config.width, self.config.height),
                        );
                        old_effect.bind_textures(
                            &self.device,
                            at_view,
                            at_fft_view,
                            at_wave_view,
                            &self.feedback_target.view,
                            &self.intermediate_target.view,
                        );
                        if let Some(graph) = old_effect.render_graph() {
                            let external_textures = [("audio".to_string(), at_view)];
                            graph.execute_with_callback(
                                &mut encoder,
                                &self.render_target.view,
                                &external_textures,
                                features,
                                |enc, node_name| {
                                    if node_name == "Composite Pass" && old_effect.is_milkdrop() {
                                        old_effect.render_blurs(enc, &self.device);
                                    }
                                },
                            );
                        } else {
                            old_effect.render(
                                &mut encoder,
                                &self.render_target.view,
                                Some(&self.intermediate_target.view),
                                Some(&self.feedback_target.view),
                            );
                        }
                    } else if !registry.presets.is_empty()
                        && let Ok(first_effect) =
                            registry.get_or_compile_effect(0, &self.device, &self.config)
                    {
                        target_active_idx = Some(0);
                        self.last_successful_index = Some(0);
                        first_effect.update(
                            &self.queue,
                            features,
                            time_secs,
                            dt_secs,
                            (self.config.width, self.config.height),
                        );
                        first_effect.bind_textures(
                            &self.device,
                            at_view,
                            at_fft_view,
                            at_wave_view,
                            &self.feedback_target.view,
                            &self.intermediate_target.view,
                        );
                        if let Some(graph) = first_effect.render_graph() {
                            let external_textures = [("audio".to_string(), at_view)];
                            graph.execute_with_callback(
                                &mut encoder,
                                &self.render_target.view,
                                &external_textures,
                                features,
                                |enc, node_name| {
                                    if node_name == "Composite Pass" && first_effect.is_milkdrop() {
                                        first_effect.render_blurs(enc, &self.device);
                                    }
                                },
                            );
                        } else {
                            first_effect.render(
                                &mut encoder,
                                &self.render_target.view,
                                Some(&self.intermediate_target.view),
                                Some(&self.feedback_target.view),
                            );
                        }
                    }
                }
            }
        } else {
            let active_idx = registry.active;
            let active_name = registry.active_name().to_string();
            let active_shader_type = registry.active_shader_type().to_string();
            let res = registry.get_or_compile_effect(active_idx, &self.device, &self.config);
            match res {
                Ok(active_effect) => {
                    self.last_successful_index = Some(active_idx);
                    self.cached_effect_name = active_name;
                    self.cached_shader_type = active_shader_type;
                    active_effect.update(
                        &self.queue,
                        features,
                        time_secs,
                        dt_secs,
                        (self.config.width, self.config.height),
                    );
                    active_effect.bind_textures(
                        &self.device,
                        at_view,
                        at_fft_view,
                        at_wave_view,
                        &self.feedback_target.view,
                        &self.intermediate_target.view,
                    );
                    if self.pending_feedback_seed {
                        self.pending_feedback_seed = false;
                        active_effect.seed_feedback_from(
                            &mut encoder,
                            &self.device,
                            &self.render_target.texture,
                        );
                    }
                    if let Some(graph) = active_effect.render_graph() {
                        let external_textures = [("audio".to_string(), at_view)];
                        graph.execute_with_callback(
                            &mut encoder,
                            &self.render_target.view,
                            &external_textures,
                            features,
                            |enc, node_name| {
                                if node_name == "Composite Pass" && active_effect.is_milkdrop() {
                                    active_effect.render_blurs(enc, &self.device);
                                }
                            },
                        );
                    } else {
                        active_effect.render(
                            &mut encoder,
                            &self.render_target.view,
                            Some(&self.intermediate_target.view),
                            Some(&self.feedback_target.view),
                        );
                    }
                }
                Err(err) => {
                    // Write error entry to log
                    let name = registry.presets[active_idx % registry.presets.len()]
                        .name
                        .clone();
                    let ctx = crate::shaders::error_log::ShaderErrorContext::for_file(
                        crate::shaders::error_log::ShaderStage::Pipeline,
                        format!("swap-to:{}", name),
                    );
                    crate::shaders::log_shader_error_with(&name, &err, Some(&ctx));
                    tracing::warn!(
                        "Preset '{}' failed to compile: {}. Trying fallback.",
                        name,
                        err
                    );
                    if let Some(ref state_arc) = self.transient_state
                        && let Ok(mut s) = state_arc.lock()
                    {
                        s.last_hot_reload_error = Some(err.clone());
                        s.hot_reload_error_frames_remaining = 120;
                    }

                    // Fallback logic
                    let mut fallback_success = false;
                    let mut fallback_active_idx = None;

                    // 1. Try last_successful_index
                    if let Some(prev_idx) = self.last_successful_index
                        && prev_idx != active_idx
                        && let Ok(prev_effect) =
                            registry.get_or_compile_effect(prev_idx, &self.device, &self.config)
                    {
                        prev_effect.update(
                            &self.queue,
                            features,
                            time_secs,
                            dt_secs,
                            (self.config.width, self.config.height),
                        );
                        prev_effect.bind_textures(
                            &self.device,
                            at_view,
                            at_fft_view,
                            at_wave_view,
                            &self.feedback_target.view,
                            &self.intermediate_target.view,
                        );
                        if let Some(graph) = prev_effect.render_graph() {
                            let external_textures = [("audio".to_string(), at_view)];
                            graph.execute_with_callback(
                                &mut encoder,
                                &self.render_target.view,
                                &external_textures,
                                features,
                                |enc, node_name| {
                                    if node_name == "Composite Pass" && prev_effect.is_milkdrop() {
                                        prev_effect.render_blurs(enc, &self.device);
                                    }
                                },
                            );
                        } else {
                            prev_effect.render(
                                &mut encoder,
                                &self.render_target.view,
                                Some(&self.intermediate_target.view),
                                Some(&self.feedback_target.view),
                            );
                        }
                        fallback_active_idx = Some(prev_idx);
                        fallback_success = true;
                    }

                    // 2. If no success, fall back to index 0
                    if !fallback_success
                        && !registry.presets.is_empty()
                        && let Ok(first_effect) =
                            registry.get_or_compile_effect(0, &self.device, &self.config)
                    {
                        self.last_successful_index = Some(0);
                        first_effect.update(
                            &self.queue,
                            features,
                            time_secs,
                            dt_secs,
                            (self.config.width, self.config.height),
                        );
                        first_effect.bind_textures(
                            &self.device,
                            at_view,
                            at_fft_view,
                            at_wave_view,
                            &self.feedback_target.view,
                            &self.intermediate_target.view,
                        );
                        if let Some(graph) = first_effect.render_graph() {
                            let external_textures = [("audio".to_string(), at_view)];
                            graph.execute_with_callback(
                                &mut encoder,
                                &self.render_target.view,
                                &external_textures,
                                features,
                                |enc, node_name| {
                                    if node_name == "Composite Pass" && first_effect.is_milkdrop() {
                                        first_effect.render_blurs(enc, &self.device);
                                    }
                                },
                            );
                        } else {
                            first_effect.render(
                                &mut encoder,
                                &self.render_target.view,
                                Some(&self.intermediate_target.view),
                                Some(&self.feedback_target.view),
                            );
                        }
                        fallback_active_idx = Some(0);
                        fallback_success = true;
                    }

                    if let Some(idx) = fallback_active_idx {
                        registry.active = idx;
                        self.cached_effect_name = registry.active_name().to_string();
                        self.cached_shader_type = registry.active_shader_type().to_string();
                    }

                    // 3. If even that fails, log error
                    if !fallback_success {
                        tracing::error!("All fallbacks failed for rendering!");
                    }
                }
            }
        }

        if clear_transition {
            self.transition = None;
            self.pending_feedback_seed = false;
        }
        if let Some(idx) = target_active_idx {
            registry.active = idx;
        }

        // is_milkdrop passed from caller to avoid redundant Mutex lock

        drop(registry_guard);

        if let Some(query_set) = &self.query_set {
            encoder.write_timestamp(query_set, self.frame_query_index);
            self.frame_query_index += 1;
        }

        if let (Some(at), Some(at_fft), Some(at_wave)) = (
            &self.audio_texture,
            &self.audio_texture_isf_fft,
            &self.audio_texture_isf_wave,
        ) {
            let bins_l = if is_milkdrop {
                &features.milkdrop_bins_l
            } else {
                &features.linear_bins_l
            };
            let bins_r = if is_milkdrop {
                &features.milkdrop_bins_r
            } else {
                &features.linear_bins_r
            };

            at.write_combined_data(&self.queue, bins_l, bins_r, &features.waveform);
            at_fft.write_isf_fft_data(&self.queue, bins_l, bins_r);
            at_wave.write_isf_wave_data(&self.queue, &features.waveform_l, &features.waveform_r);
        }

        if use_multi_pass {
            std::mem::swap(&mut self.feedback_target, &mut self.intermediate_target);
        }

        if let Some(query_set) = &self.query_set {
            encoder.write_timestamp(query_set, self.frame_query_index);
            self.frame_query_index += 1;
        }

        // Render glitch cut effect if pending (overlays the main render)
        if self.pending_glitch_render {
            self.pending_glitch_render = false;
            if let Some(ref mut effect) = self.glitch_cut_effect {
                effect.update(
                    &self.queue,
                    features,
                    time_secs,
                    dt_secs,
                    (self.config.width, self.config.height),
                );
                if let Some(graph) = effect.render_graph() {
                    let external_textures: [(String, &wgpu::TextureView); 0] = [];
                    graph.execute(
                        &mut encoder,
                        &self.render_target.view,
                        &external_textures,
                        features,
                    );
                } else {
                    effect.render(&mut encoder, &self.render_target.view, None, None);
                }
            }
        }

        self.begin_readback(&mut encoder);

        if let Some(query_set) = &self.query_set {
            encoder.write_timestamp(query_set, self.frame_query_index);
            self.frame_query_index += 1;
        }

        if let (Some(query_set), Some(resolve_buffer)) = (&self.query_set, &self.resolve_buffer) {
            encoder.resolve_query_set(query_set, 0..self.frame_query_index, resolve_buffer, 0);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        self.submit_and_map_readback();
        // Pump the device once per frame: staging buffers from queue writes
        // and deferred-destroyed resources are only reclaimed during a poll.
        // The readback cycle polls too, but only when the output pacing gate
        // lets a frame through — skipped frames would otherwise accumulate
        // staging (the g-viz shell hit a 2-3 GB watermark before its
        // per-frame poll; see g-viz 5fde0d0).
        self.device.poll(wgpu::PollType::Poll).ok();
        Ok(())
    }

    pub fn is_effect_cached(&self, index: usize) -> bool {
        self.effects
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|r| r.is_ready_for_switch(index))
    }

    /// Poll a deferred transition: if the pending target is now ready,
    /// promote it to a real `TransitionState`. Call once per frame before
    /// `render_frame`.
    pub fn poll_pending_transition(&mut self) -> bool {
        let Some(pending) = self.pending_transition.clone() else {
            return false;
        };
        let (ready, in_flight) = {
            let guard = self.effects.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref reg) = *guard {
                (
                    reg.is_ready_for_switch(pending.new_effect_index),
                    reg.is_in_flight(pending.new_effect_index),
                )
            } else {
                (false, false)
            }
        };
        if !ready {
            if !in_flight {
                tracing::warn!(
                    "Deferred transition to {} aborted (compile failed in background); remaining on current preset",
                    pending.new_effect_index
                );
                self.pending_transition = None;
            }
            return false;
        }
        // Cache/CPU-prep ready — materialize the crossfade without re-triggering prefetch.
        self.pending_transition = None;
        let (new_is_multi_pass, old_is_multi_pass) = {
            if let Ok(mut guard) = self.effects.lock()
                && let Some(ref mut reg) = *guard
            {
                let new_mp = match reg.get_or_compile_effect(
                    pending.new_effect_index,
                    &self.device,
                    &self.config,
                ) {
                    Ok(e) => e.is_multi_pass(),
                    Err(e) => {
                        tracing::warn!(
                            "Deferred transition to {} aborted (main-thread GPU compile failed: {}); remaining on current preset",
                            pending.new_effect_index,
                            e
                        );
                        return false;
                    }
                };
                let old_mp = reg
                    .get_or_compile_effect(pending.old_effect_index, &self.device, &self.config)
                    .map(|e| e.is_multi_pass())
                    .unwrap_or(false);
                (new_mp, old_mp)
            } else {
                (false, false)
            }
        };
        let mut t = TransitionState::new(
            &self.device,
            &self.config,
            &self.sampler,
            &self.transition_pipeline,
            &self.transition_bind_group_layout,
            pending.old_effect_index,
            pending.new_effect_index,
            pending.duration,
            pending.mode,
        );
        t.new_is_multi_pass = new_is_multi_pass;
        t.old_is_multi_pass = old_is_multi_pass;
        self.transition = Some(t);
        tracing::info!(
            "Deferred transition to {} now ready — crossfading",
            pending.new_effect_index
        );
        true
    }

    pub fn has_pending_transition(&self) -> bool {
        self.pending_transition.is_some()
    }

    pub fn handle_preset_switch(
        &mut self,
        old_effect_index: usize,
        new_effect_index: usize,
        transition_duration: f32,
        transition_mode: u32,
    ) {
        if transition_duration <= 0.0 {
            self.transition = None;
            self.pending_feedback_seed = false;
            self.pending_transition = None;
            return;
        }
        // Non-blocking: if the target isn't cached, defer the crossfade and
        // compile it in the background. Built-ins are cheap enough to compile
        // inline, so only defer `File` presets.
        let should_defer = {
            if let Ok(guard) = self.effects.lock()
                && let Some(reg) = guard.as_ref()
            {
                if reg.is_ready_for_switch(new_effect_index) {
                    false
                } else {
                    // Defer only for file-backed presets (MilkDrop/ShaderToy/ISF)
                    let idx = new_effect_index % reg.presets.len().max(1);
                    matches!(
                        reg.presets.get(idx).map(|m| &m.source),
                        Some(crate::vis::PresetSource::File(_, _))
                    )
                }
            } else {
                false
            }
        };
        if should_defer {
            // Kick background compile if not already in flight.
            let effects_clone = Arc::clone(&self.effects);
            let device_clone = Arc::clone(&self.device);
            let config_clone = self.config.clone();
            let transient_clone = self.transient_state.clone();
            crate::vis::EffectRegistry::trigger_prefetch(
                effects_clone,
                new_effect_index,
                device_clone,
                config_clone,
                transient_clone,
            );
            self.pending_transition = Some(PendingTransition {
                old_effect_index,
                new_effect_index,
                duration: transition_duration,
                mode: transition_mode,
            });
            tracing::info!(
                "Transition {}->{} deferred (not yet cached) — compiling in background",
                old_effect_index,
                new_effect_index
            );
            return;
        }
        self.pending_transition = None;
        let mut transition = TransitionState::new(
            &self.device,
            &self.config,
            &self.sampler,
            &self.transition_pipeline,
            &self.transition_bind_group_layout,
            old_effect_index,
            new_effect_index,
            transition_duration,
            transition_mode,
        );
        if let Ok(mut registry_opt) = self.effects.lock()
            && let Some(ref mut registry) = *registry_opt
        {
            if let Ok(e) =
                registry.get_or_compile_effect(new_effect_index, &self.device, &self.config)
            {
                transition.new_is_multi_pass = e.is_multi_pass();
            }
            if let Ok(e) =
                registry.get_or_compile_effect(old_effect_index, &self.device, &self.config)
            {
                transition.old_is_multi_pass = e.is_multi_pass();
            }
        }
        self.transition = Some(transition);
    }

    /// Clear any in-progress transition (used when the effect registry changes).
    pub fn clear_transition(&mut self) -> bool {
        let had = self.transition.is_some() || self.pending_transition.is_some();
        self.transition = None;
        self.pending_feedback_seed = false;
        self.pending_transition = None;
        had
    }

    pub fn begin_readback(&self, encoder: &mut wgpu::CommandEncoder) {
        let idx = self.current_write_buffer_idx;
        if self.mapped_flags[idx].load(Ordering::SeqCst) != BUFFER_STATE_UNMAPPED {
            self.mapping_ids[idx].fetch_add(1, Ordering::SeqCst);
            self.readback_buffers[idx].unmap();
            self.mapped_flags[idx].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
        }

        texture::copy_texture_to_readback_buffer(
            encoder,
            &self.render_target.texture,
            &self.readback_buffers[idx],
            self.config.width,
            self.config.height,
            self.padded_bytes_per_row,
        );
    }

    pub fn submit_and_map_readback(&self) {
        let idx = self.current_write_buffer_idx;
        let mapped = Arc::clone(&self.mapped_flags[idx]);
        let mapping_id = self.mapping_ids[idx].fetch_add(1, Ordering::SeqCst) + 1;
        let mapping_ids_clone = Arc::clone(&self.mapping_ids[idx]);

        mapped.store(BUFFER_STATE_MAPPING, Ordering::SeqCst);
        self.readback_buffers[idx]
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                if mapping_ids_clone.load(Ordering::SeqCst) == mapping_id {
                    if result.is_ok() {
                        mapped.store(BUFFER_STATE_MAPPED, Ordering::SeqCst);
                    } else {
                        mapped.store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
                    }
                }
            });
    }

    pub fn advance_readback_cycle(&mut self) {
        let _ = self.device.poll(wgpu::PollType::Poll);
        if self.readback_ready_idx.is_none() {
            for i in 0..3 {
                if self.mapped_flags[i].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
                    self.readback_ready_idx = Some(i);
                    break;
                }
            }
        }
        self.current_write_buffer_idx = (self.current_write_buffer_idx + 1) % 3;
    }

    pub fn readback_pixels(&mut self, dest: &mut [u8]) -> Result<(), GpuError> {
        let _ = self.device.poll(wgpu::PollType::Poll);

        if self.readback_ready_idx.is_none() {
            for i in 0..3 {
                if self.mapped_flags[i].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
                    self.readback_ready_idx = Some(i);
                    break;
                }
            }
        }

        if self.readback_ready_idx.is_none() {
            let oldest_idx = self.current_write_buffer_idx;
            if self.mapped_flags[oldest_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPING {
                while self.mapped_flags[oldest_idx].load(Ordering::SeqCst) != BUFFER_STATE_MAPPED {
                    let _ = self.device.poll(wgpu::PollType::Wait {
                        submission_index: None,
                        timeout: None,
                    });
                }
                self.readback_ready_idx = Some(oldest_idx);
            }
        }

        if let Some(ready_idx) = self.readback_ready_idx
            && self.mapped_flags[ready_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED
        {
            let buffer_slice = self.readback_buffers[ready_idx].slice(..);
            let data = buffer_slice.get_mapped_range().unwrap();

            let padded = self.padded_bytes_per_row as usize;
            let unpadded_row = (self.config.width * 4) as usize;

            let required = (self.config.height as usize) * unpadded_row;
            if dest.len() < required {
                drop(data);
                return Err(GpuError::BufferTooSmall);
            }

            let mut dest_offset = 0;
            for row in 0..self.config.height as usize {
                let start = row * padded;
                let dest_end = dest_offset + unpadded_row;
                if dest_end <= dest.len() {
                    dest[dest_offset..dest_end].copy_from_slice(&data[start..start + unpadded_row]);
                }
                dest_offset += unpadded_row;
            }

            drop(data);
            self.mapping_ids[ready_idx].fetch_add(1, Ordering::SeqCst);
            self.readback_buffers[ready_idx].unmap();
            self.mapped_flags[ready_idx].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);

            self.readback_ready_idx = None;
            return Ok(());
        }

        Err(GpuError::NotReady)
    }

    pub fn resolve_timestamps(&mut self) -> Option<Vec<f32>> {
        if !self.profiling_enabled {
            return None;
        }

        // Reset query index first so a panic below doesn't leave it stale
        self.frame_query_index = 0;

        let resolve_buffer = self.resolve_buffer.as_ref()?;
        let mapped_buffer = self.resolve_buffer_mapped.get_or_insert_with(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Timestamp Mapped Buffer"),
                size: 10 * 8,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            })
        });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Timestamp Resolve Encoder"),
            });
        encoder.copy_buffer_to_buffer(resolve_buffer, 0, mapped_buffer, 0, 10 * 8);
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = mapped_buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});

        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });

        let data = slice.get_mapped_range().unwrap();
        let timestamps: Vec<u64> = bytemuck::cast_slice(&data).to_vec();
        drop(data);
        mapped_buffer.unmap();

        let mut results = Vec::new();
        for i in 1..timestamps.len() {
            let delta =
                (timestamps[i] - timestamps[i - 1]) as f32 * self.timestamp_period / 1_000_000.0;
            results.push(delta);
        }

        Some(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::RenderConfig;

    #[test]
    fn test_gpu_renderer_auto_scale_resize() {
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
            eprintln!("test_gpu_renderer_auto_scale_resize: SKIPPED (no GPU adapter available)");
            return;
        }

        let mut renderer = match pollster::block_on(GpuRenderer::new(&config)) {
            Ok(r) => r,
            Err(_) => return,
        };

        renderer.resize(80, 24, 1).unwrap();

        assert_eq!(renderer.config.grid_width, 80);
        assert_eq!(renderer.config.grid_height, 24);
        assert_eq!(renderer.config.width, 80);
        assert_eq!(renderer.config.height, 48);
        assert_eq!(renderer.render_target.width, 80);
        assert_eq!(renderer.render_target.height, 48);
    }

    #[test]
    fn test_gpu_renderer_async_readback() {
        let config = RenderConfig {
            width: 1,
            height: 1,
            grid_width: 1,
            grid_height: 1,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: crate::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };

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
            eprintln!("test_gpu_renderer_async_readback: SKIPPED (no GPU adapter available)");
            return;
        }

        let mut renderer = match pollster::block_on(GpuRenderer::new(&config)) {
            Ok(r) => r,
            Err(_) => return,
        };

        // Initially we shouldn't have any ready frames because mapping hasn't happened yet
        let mut dest = vec![0u8; 8 * 8 * 4];
        let res = renderer.readback_pixels(&mut dest);
        assert!(matches!(res, Err(GpuError::NotReady)));

        // Map buffer 0. Because the triple-buffered readback maps asynchronously
        // on the GPU queue, the exact NotReady/Ready state at any instant is
        // timing-dependent (and can flake under parallel test load). Pump the
        // device until the mapped frame is surfaced by readback_pixels — that
        // deterministic contract is what this test is actually about.
        {
            let mut encoder =
                renderer
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("Test Encoder Frame 0"),
                    });
            renderer.begin_readback(&mut encoder);
            renderer.queue.submit(std::iter::once(encoder.finish()));
            renderer.submit_and_map_readback();
            renderer.advance_readback_cycle();
        }

        let mut ready = false;
        for _ in 0..10 {
            let res = renderer.readback_pixels(&mut dest);
            if res.is_ok() {
                ready = true;
                break;
            }
            // Give the GPU a moment to complete the mapping before retrying.
            let _ = renderer.device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_millis(5)),
            });
        }
        assert!(ready);
    }
}
