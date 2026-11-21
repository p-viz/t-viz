//! End-to-end gate for Shadertoy built-in media support.
//!
//! Drives a synthetic JSON preset referencing real embedded pack assets
//! across all four channel classes — `musicstream` (SoundCloud piped audio),
//! `cubemap`, `texture`, and `volume` — through the t-viz pipeline:
//!
//! 1. **Transpile parity** — l-viz emits `texture_cube<f32>` /
//!    `texture_3d<f32>` bindings for the declared input kinds and the module
//!    naga-validates.
//! 2. **Loader routing** — `read_shader_source` detects the Shadertoy format.
//! 3. **GPU wiring** — `ShaderToyEffect::init()` allocates pack textures, the
//!    first `update()` uploads pixels and fills `i_channel_resolution`, and
//!    frames render non-black output on a live device.

use std::path::Path;

use t_viz::fft::AudioFeatures;
use t_viz::renderer::RenderConfig;
use t_viz::shaders::ShaderFormat;
use t_viz::shaders::loader::{load_shader_as_effect, read_shader_source};
use t_viz::shaders::transpile_preset;
use t_viz::vis::effect_trait::VisualEffect;

const CUBEMAP_HASH: &str = "488bd40303a2e2b9a71987e48c66ef41f5e937174bf316d3ed0e86410784b919";
const TEXTURE_HASH: &str = "f735bee5b64ef98879dc618b016ecf7939a5756040c2cde21ccb15e69a6e1cfb";
const VOLUME_HASH: &str = "aea6b99da1d53055107966b59ac5444fc8bc7b3ce2d0bbb6a4a3cbae1d97f3aa";

const SHADER_CODE: &str = r#"void mainImage(out vec4 fragColor, in vec2 fragCoord){ vec2 uv = fragCoord / iResolution.xy; vec3 dir = normalize(vec3(uv - 0.5, 0.8)); vec3 cube = texture(iChannel1, dir).xyz; vec3 tex = texture(iChannel2, uv).xyz; vec3 vol = texture(iChannel3, vec3(uv, fract(iTime))).xyz; float fft = texture(iChannel0, vec2(0.25, uv.y)).x; fragColor = vec4(abs(cube) * tex + vol * 0.5 + vec3(fft * 0.5), 1.0); }"#;

pub fn media_preset_json() -> String {
    format!(
        r#"{{
  "ver": "0.1",
  "renderpass": [
    {{
      "name": "Image",
      "type": "image",
      "code": "{}",
      "inputs": [
        {{ "channel": 0, "type": "musicstream", "id": 123456, "filepath": "https://soundcloud.com/example/some-track" }},
        {{ "channel": 1, "type": "cubemap", "id": "XdX3zn", "filepath": "/media/a/{}.jpg" }},
        {{ "channel": 2, "type": "texture", "id": "XsfGRn", "filepath": "/media/a/{}.png" }},
        {{ "channel": 3, "type": "volume", "id": "0", "filepath": "/media/a/{}.bin" }}
      ],
      "outputs": [{{ "channel": 0, "id": "4dfGRr" }}]
    }}
  ]
}}"#,
        SHADER_CODE.replace('"', "\\\""),
        CUBEMAP_HASH,
        TEXTURE_HASH,
        VOLUME_HASH
    )
}

/// The transpiled module must declare the pack channels with their real
/// dimensions and validate under naga.
#[test]
fn media_preset_transpiles_with_typed_channels() {
    let wgsl = transpile_preset(&media_preset_json()).expect("media preset must transpile");
    assert!(
        wgsl.contains("var tex_iChannel1: texture_cube<f32>;"),
        "cubemap channel must be texture_cube:\n{wgsl}"
    );
    assert!(
        wgsl.contains("var tex_iChannel3: texture_3d<f32>;"),
        "volume channel must be texture_3d:\n{wgsl}"
    );
    let module = naga::front::wgsl::parse_str(&wgsl).expect("naga parse");
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    );
    validator.validate(&module).expect("naga validate");
}

fn request_gpu() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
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
            .ok()?;
        adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .ok()
    })
}

/// Full GPU round-trip: init allocates, update uploads, frames render.
#[test]
#[ignore = "requires a GPU adapter"]
fn media_preset_renders_non_black_on_gpu() {
    let Some((device, queue)) = request_gpu() else {
        eprintln!("SKIPPED media_preset_renders_non_black_on_gpu: no GPU adapter");
        return;
    };

    let json_path = Path::new("tests/fixtures/shadertoy/110-media-gate.json");
    std::fs::create_dir_all(json_path.parent().expect("parent")).expect("mkdir");
    std::fs::write(json_path, media_preset_json()).expect("write fixture");

    let mut source = read_shader_source(json_path).expect("loader routes the preset");
    assert_eq!(source.format, ShaderFormat::GlslShaderToy);
    assert!(source.shadertoy_metadata.is_some());

    let width = 320u32;
    let height = 240u32;
    let render_config = RenderConfig {
        width,
        height,
        grid_width: 80,
        grid_height: 24,
        texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        transition_speed: t_viz::renderer::TransitionSpeed::Standard,
        grid_refresh_rate: 60,
        enable_profiling: false,
    };

    let mut effect =
        load_shader_as_effect(&mut source, &device, &render_config).expect("effect init");

    let target_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Media Gate Target"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let audio_texture = t_viz::renderer::texture::create_audio_texture(&device);

    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded = (width * 4).div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Media Gate Staging"),
        size: (padded * height) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    for frame in 0..15 {
        let t = frame as f32 * (1.0 / 60.0);
        let mut features = AudioFeatures::default();
        let v = 0.5 + 0.5 * (t * 6.0).sin();
        let mut bins = [0.0f32; 512];
        for b in bins.iter_mut() {
            *b = v;
        }
        features.set_bins(bins);
        features.set_waveforms(bins, bins, bins);

        audio_texture.write_combined_data(
            &queue,
            &features.linear_bins_l,
            &features.linear_bins_r,
            &features.waveform,
        );

        effect.update(&queue, &features, t, 1.0 / 60.0, (width, height));
        effect.bind_textures(
            &device,
            &audio_texture.view,
            &audio_texture.view,
            &audio_texture.view,
            &target_view,
            &target_view,
        );

        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });

        if let Some(graph) = effect.render_graph() {
            let external = [("audio".to_string(), &audio_texture.view)];
            graph.execute_with_callback(
                &mut encoder,
                &target_view,
                &external,
                &features,
                |_, _| {},
            );
        } else {
            effect.render(
                &mut encoder,
                &target_view,
                Some(&target_view),
                Some(&target_view),
            );
        }

        if frame == 14 {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &target_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        queue.submit(Some(encoder.finish()));
    }

    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |res| {
        tx.send(res).expect("map channel send");
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    rx.recv().expect("map result").expect("map ok");

    let mapped = slice.get_mapped_range().expect("map range");
    let mut max_brightness = 0u8;
    for row in 0..height as usize {
        let start = row * padded as usize;
        let end = start + width as usize * 4;
        for px in mapped[start..end].as_chunks::<4>().0 {
            max_brightness = max_brightness.max(px[0]).max(px[1]).max(px[2]);
        }
    }
    drop(mapped);
    staging.unmap();

    assert!(
        max_brightness > 16,
        "expected visible pack-media output, max brightness {max_brightness}"
    );
}
