use std::path::{Path, PathBuf};
use std::fs;

use super::{Diagnostic, ShaderFormat, ShaderSource};

pub use crate::renderer::RenderConfig;

pub fn detect_format(path: &Path, content: &str) -> ShaderFormat {
    match path.extension().and_then(|e| e.to_str()) {
        Some("wgsl") => ShaderFormat::Wgsl,
        Some("glsl") | Some("frag") | Some("fs") => {
            if content.contains("mainImage") {
                ShaderFormat::GlslShaderToy
            } else {
                ShaderFormat::GlslGeneric
            }
        }
        Some("json") => {
            if content.contains("\"renderpass\"") && content.contains("\"code\"") && content.contains("mainImage") {
                ShaderFormat::GlslShaderToy
            } else {
                ShaderFormat::Unknown
            }
        }
        Some("milk") => ShaderFormat::MilkDrop,
        _ => ShaderFormat::Unknown,
    }
}

pub fn read_shader_source(path: &Path) -> Result<ShaderSource, String> {
    let extension = path.extension().and_then(|e| e.to_str());
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let mut isf_metadata = None;
    let mut shadertoy_metadata = None;
    let mut final_source;
    let format;

    if extension == Some("json") {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

        #[derive(serde::Deserialize)]
        struct ShaderToyInput {
            channel: usize,
            #[serde(rename = "type")]
            type_: String,
        }
        #[derive(serde::Deserialize)]
        struct ShaderToyRenderPass {
            #[serde(rename = "type")]
            type_: String,
            code: String,
            #[serde(default)]
            inputs: Vec<ShaderToyInput>,
        }
        #[derive(serde::Deserialize)]
        struct ShaderToyJson {
            renderpass: Vec<ShaderToyRenderPass>,
        }

        let json_data: ShaderToyJson = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse ShaderToy JSON in {}: {}", path.display(), e))?;

        let image_pass = json_data.renderpass.iter()
            .find(|p| p.type_ == "image")
            .ok_or_else(|| format!("No 'image' pass found in ShaderToy JSON: {}", path.display()))?;

        let common_pass = json_data.renderpass.iter()
            .find(|p| p.type_ == "common");

        let common_code = common_pass.map(|p| p.code.as_str()).unwrap_or("");

        final_source = if common_code.is_empty() {
            image_pass.code.clone()
        } else {
            format!("{}\n{}", common_code, image_pass.code)
        };

        let mut audio_channel = 0;
        let mut found_audio = false;

        for input in &image_pass.inputs {
            if input.type_ == "music" || input.type_ == "musicstream" || input.type_ == "mic" {
                audio_channel = input.channel;
                found_audio = true;
                break;
            }
        }

        if !found_audio {
            for input in &image_pass.inputs {
                if input.type_ == "buffer" {
                    audio_channel = input.channel;
                    break;
                }
            }
        }

        format = ShaderFormat::GlslShaderToy;
        shadertoy_metadata = Some(super::ShaderToyMetadata { audio_channel });
    } else {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;
        format = detect_format(path, &content);
        final_source = content;

        if format == ShaderFormat::GlslShaderToy {
            let json_path = path.with_extension("json");
            if json_path.exists() {
                if let Ok(json_content) = fs::read_to_string(&json_path) {
                    #[derive(serde::Deserialize)]
                    struct ShaderToyInput {
                        channel: usize,
                        #[serde(rename = "type")]
                        type_: String,
                    }
                    #[derive(serde::Deserialize)]
                    struct ShaderToyRenderPass {
                        #[serde(rename = "type")]
                        type_: String,
                        code: String,
                        #[serde(default)]
                        inputs: Vec<ShaderToyInput>,
                    }
                    #[derive(serde::Deserialize)]
                    struct ShaderToyJson {
                        renderpass: Vec<ShaderToyRenderPass>,
                    }

                    if let Ok(json_data) = serde_json::from_str::<ShaderToyJson>(&json_content) {
                        let common_pass = json_data.renderpass.iter()
                            .find(|p| p.type_ == "common");
                        if let Some(common) = common_pass {
                            final_source = format!("{}\n{}", common.code, final_source);
                        }

                        let image_pass = json_data.renderpass.iter()
                            .find(|p| p.type_ == "image");
                        if let Some(image) = image_pass {
                            let mut audio_channel = 0;
                            let mut found_audio = false;

                            for input in &image.inputs {
                                if input.type_ == "music" || input.type_ == "musicstream" || input.type_ == "mic" {
                                    audio_channel = input.channel;
                                    found_audio = true;
                                    break;
                                }
                            }

                            if !found_audio {
                                for input in &image.inputs {
                                    if input.type_ == "buffer" {
                                        audio_channel = input.channel;
                                        break;
                                    }
                                }
                            }
                            shadertoy_metadata = Some(super::ShaderToyMetadata { audio_channel });
                        }
                    }
                }
            }
        }

        isf_metadata = match super::isf::extract_isf_block(&final_source) {
            Some(json_str) => match super::isf::deserialize_isf(&json_str) {
                Ok(metadata) => Some(metadata),
                Err(e) => {
                    return Err(format!("ISF metadata deserialization error in {}: {}", path.display(), e));
                }
            },
            None => None,
        };
    }

    Ok(ShaderSource {
        path: path.to_path_buf(),
        name,
        source: final_source,
        format,
        isf_metadata,
        shadertoy_metadata,
    })
}


/// Load a shader as a DynamicEffect, handling all format variants.
///
/// Returns `Ok(DynamicEffect)` if the shader compiled successfully,
/// or `Err(String)` with an error description.
/// Used by both initial loading and hot-reload.
pub fn load_shader_as_effect(
    shader_source: &ShaderSource,
    device: &wgpu::Device,
    config: &RenderConfig,
) -> Result<crate::vis::dynamic_effect::DynamicEffect, String> {
    let mut math_engine = None;
    let mut warp_wgsl = None;
    let mut comp_wgsl = None;
    let wgsl_source: String = match shader_source.format {
        ShaderFormat::Wgsl => shader_source.source.clone(),
        ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
            let is_isf = shader_source.isf_metadata.is_some();
            if let Err(diag) = super::shadertoy::check_compatibility(&shader_source.source, is_isf) {
                return Err(diag.human_readable());
            }
            if let Some(ref metadata) = shader_source.isf_metadata {
                super::isf::transpile_isf(&shader_source.source, metadata)
                    .map_err(|e| format!("Naga conversion error: {}", e))?
            } else {
                let source_with_isf = super::isf::inject_isf_uniforms(&shader_source.source);
                super::shadertoy::transpile_preset(&source_with_isf)
                    .map_err(|e| format!("Naga conversion error: {}", e))?
            }
        }
        ShaderFormat::MilkDrop => {
            let preset = super::milkdrop::parse_milk_file(&shader_source.path)
                .map_err(|e| format!("Failed to parse .milk file: {}", e))?;
            
            let mut params = preset.params.clone();
            for (k, v) in &preset.q_vars {
                params.insert(k.clone(), *v);
            }

            let engine = super::math_engine::MathEngine::new(
                &preset.per_frame_init_eqs,
                &preset.per_frame_eqs,
                &preset.per_vertex_eqs,
                &preset.custom_wave_init_eqs,
                &preset.custom_wave_per_frame_eqs,
                &preset.custom_wave_per_point_eqs,
                &preset.custom_shape_init_eqs,
                &preset.custom_shape_per_frame_eqs,
                params,
            );
            math_engine = Some(engine);

            let tex_wrap = preset.get_param("btexwrap", 1.0) != 0.0;

            let warp_glsl = if let Some(ref custom_warp) = preset.warp_shader {
                super::milkdrop::translate_milkdrop_hlsl_to_glsl(custom_warp, true, tex_wrap, Some(&preset))
            } else {
                super::milkdrop::translate_milkdrop_hlsl_to_glsl(&format!("void main() {{\n    ret = GetPixel(uv);\n}}"), true, tex_wrap, Some(&preset))
            };
            let w_wgsl = super::milkdrop::transpile_milkdrop(&warp_glsl, tex_wrap)
                .map_err(|e| format!("Warp GLSL to WGSL error: {}", e))?;
            warp_wgsl = Some(w_wgsl);

            let comp_glsl = if let Some(ref custom_comp) = preset.composite_shader {
                super::milkdrop::translate_milkdrop_hlsl_to_glsl(custom_comp, false, tex_wrap, Some(&preset))
            } else {
                let gamma = preset.get_param("fgammaadj", 1.0);
                super::milkdrop::translate_milkdrop_hlsl_to_glsl(&format!(
                    "void main() {{\n\
                        vec3 col = GetPixel(uv).rgb;\n\
                        col = pow(col, vec3(1.0 / {:.6}));\n\
                        ret = col;\n\
                    }}",
                    gamma
                ), false, tex_wrap, Some(&preset))
            };
            let c_wgsl = super::milkdrop::transpile_milkdrop(&comp_glsl, tex_wrap)
                .map_err(|e| format!("Composite GLSL to WGSL error: {}", e))?;
            comp_wgsl = Some(c_wgsl);

            String::new()
        }
        ShaderFormat::Unknown => {
            return Err(format!("Unknown preset format: {}", shader_source.path.display()));
        }
        ShaderFormat::Incompatible => {
            return Err("incompatible shader".to_string());
        }
    };

    let mut effect = crate::vis::dynamic_effect::DynamicEffect::new(
        shader_source.name.clone(),
        wgsl_source,
        shader_source.isf_metadata.clone(),
        shader_source.shadertoy_metadata.clone(),
        math_engine,
        warp_wgsl,
        comp_wgsl,
    );
    let init_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        use crate::vis::effect_trait::VisualEffect;
        effect.init(device, config);
    })).is_ok();
    if init_ok {
        Ok(effect)
    } else {
        Err(format!("Failed to init effect '{}'", shader_source.name))
    }
}



pub fn discover_shaders_with_check(preset_dir: &Path) -> Vec<(PathBuf, ShaderFormat, Option<Diagnostic>)> {
    if !preset_dir.exists() {
        return Vec::new();
    }
    let mut results = Vec::new();
    discover_recursive_with_check(preset_dir, &mut results);
    results.sort_by(|a, b| a.0.cmp(&b.0));
    results
}

fn discover_recursive_with_check(dir: &Path, results: &mut Vec<(PathBuf, ShaderFormat, Option<Diagnostic>)>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if !name.starts_with('.') {
                    discover_recursive_with_check(&path, results);
                }
            }
        } else if path.is_file() {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                match ext {
                    "wgsl" | "glsl" | "frag" | "fs" | "milk" | "json" => {
                        if let Ok(content) = fs::read_to_string(&path) {
                            let format = detect_format(&path, &content);
                            let is_isf = super::isf::extract_isf_block(&content).is_some();
                            let diag = match format {
                                ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                                    super::shadertoy::check_compatibility(&content, is_isf).err()
                                }
                                _ => None,
                            };
                            let format = if diag.is_some() {
                                ShaderFormat::Incompatible
                            } else {
                                format
                            };
                           results.push((path, format, diag));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vis::VisualEffect;
    use std::path::Path;

    #[test]
    fn test_milk_presets_compilation() {
        let dir = Path::new("presets/milk");
        if !dir.exists() {
            return;
        }

        let (device, queue, has_gpu) = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                ..Default::default()
            });
            let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions::default()).await;
            if let Some(adapter) = adapter {
                if let Ok((device, queue)) = adapter.request_device(&wgpu::DeviceDescriptor::default(), None).await {
                    (Some(device), Some(queue), true)
                } else {
                    (None, None, false)
                }
            } else {
                (None, None, false)
            }
        });

        if !has_gpu {
            return;
        }
        let dev = device.as_ref().unwrap();
        let q = queue.as_ref().unwrap();

        let paths = std::fs::read_dir(dir).expect("Failed to read presets directory");
        let mut compiled_count = 0;
        for entry in paths {
            let entry = entry.expect("Failed to read directory entry");
            let path = entry.path();
            let ext = path.extension().and_then(|s| s.to_str());
            
            if ext == Some("milk") {
                let shader_source = read_shader_source(&path)
                    .unwrap_or_else(|e| panic!("Failed to read source from {}: {}", path.display(), e));
                
                let render_config = crate::renderer::RenderConfig {
                    width: 800,
                    height: 600,
                    grid_width: 80,
                    grid_height: 24,
                    texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    transition_speed: crate::renderer::TransitionSpeed::Standard,
                    grid_refresh_rate: 60,
                };
                let mut effect = load_shader_as_effect(&shader_source, dev, &render_config)
                    .unwrap_or_else(|e| {
                        if let Ok(preset) = crate::shaders::milkdrop::parse_milk_file(&path) {
                            let tex_wrap = preset.get_param("btexwrap", 1.0) != 0.0;
                            if let Some(ref custom_warp) = preset.warp_shader {
                                println!("--- WARP GLSL for {} ---\n{}", path.display(), crate::shaders::milkdrop::translate_milkdrop_hlsl_to_glsl(custom_warp, true, tex_wrap, Some(&preset)));
                            }
                            if let Some(ref custom_comp) = preset.composite_shader {
                                println!("--- COMPOSITE GLSL for {} ---\n{}", path.display(), crate::shaders::milkdrop::translate_milkdrop_hlsl_to_glsl(custom_comp, false, tex_wrap, Some(&preset)));
                            }
                        }
                        panic!("Failed to compile MilkDrop preset {}: {}", path.display(), e);
                    });
                
                let mut features = crate::fft::features::AudioFeatures::default();
                features.bins = [0.5; 512];
                features.waveform = [0.5; 512];

                effect.update(q, &features, 1.0, 0.016, (800, 600));

                let render_target = crate::renderer::texture::create_render_texture(dev, &render_config);
                let intermediate_target = crate::renderer::texture::create_render_texture(dev, &render_config);
                let mut encoder = dev.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
                
                let audio_texture = crate::renderer::texture::create_audio_texture(dev);
                effect.bind_textures(dev, &audio_texture.view, &render_target.view, &intermediate_target.view);
                effect.render(&mut encoder, &render_target.view, Some(&intermediate_target.view), Some(&render_target.view));
                
                q.submit(std::iter::once(encoder.finish()));
                compiled_count += 1;
            }
        }
        assert!(compiled_count > 0, "Should have compiled at least one MilkDrop preset");
    }
}


