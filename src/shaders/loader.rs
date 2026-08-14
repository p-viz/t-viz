use std::fs;
use std::path::{Path, PathBuf};

use super::{Diagnostic, ShaderFormat, ShaderSource};

pub use crate::renderer::RenderConfig;

/// MilkDrop warp/composite transpiler selection: the allow-listed contract
/// path vs the rewriter path. `Auto` follows [`WGPU_MILK_SLICE_PRESETS`];
/// `Contract`/`Rewriter` force one path for A/B visual testing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MilkdropTranspilerMode {
    Auto,
    Contract,
    Rewriter,
}

static MILKDROP_TRANSPILER: std::sync::Mutex<MilkdropTranspilerMode> =
    std::sync::Mutex::new(MilkdropTranspilerMode::Auto);

/// Override the MilkDrop transpiler selection (set once at startup from the CLI).
pub fn set_milkdrop_transpiler(mode: MilkdropTranspilerMode) {
    *MILKDROP_TRANSPILER
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = mode;
}

/// Whether the webgpu-milk contract path is used. Retirement default: yes for
/// every preset (rewriter is only the fallback when contract transpile fails);
/// `Rewriter` forces the legacy path for A/B testing.
fn use_contract_path() -> bool {
    !matches!(
        *MILKDROP_TRANSPILER
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
        MilkdropTranspilerMode::Rewriter
    )
}

/// Presets excluded from loading entirely: they hard-crash the renderer (a
/// t-viz wgpu readback lifecycle bug triggered by these presets), so they are
/// skipped rather than rendered. Kept minimal; extended as more are found.
/// These are separate from presets that merely fail to compile (those are
/// caught and logged to shader-errors.log).
pub(crate) const EXCLUDED_MILKDROP_PRESETS: &[&str] =
    &["Geiss - Mandelbrot 9a4.milk", "Geiss - Mandelbrot 9c2.milk"];

/// Curated allow-list for the webgpu-milk vertical slice: MilkDrop presets
/// verified (by the golden-diff gate) to render at byte or near-identical
/// parity via webgpu-milk. With the retirement default (contract for all) this
/// no longer drives runtime selection — it documents the verified set and
/// gates the golden-diff promotion assertion in tests.
#[cfg(test)]
pub(crate) const WGPU_MILK_SLICE_PRESETS: &[&str] = &[
    "Geiss - Bipolar 2 Enhanced.milk",
    "Geiss - De La Moutard 1.milk",
    "Geiss - Downward Spiral - color invert mirror x.milk",
    "Zylot - In death there is life (surface reflection mix).milk",
    "Geiss - Bipolar 5.milk",
    "Geiss - Constant Velocity - glow.milk",
    "Geiss - Blur Mix 3.milk",
    "Aderrasi - Airhandler (Kali Mix) - Painterly.milk",
    "Aderrasi + Geiss - Airhandler (Kali Mix) - Canvas Mix.milk",
    "Aderrasi + Geiss - Airhandler (Kali Mix) - Painterly Kaleidoscope 2.milk",
    "Aderrasi + Geiss - Airhandler (Kali Mix) - Painterly Tendrils Colorfast.milk",
    "Aderrasi + Geiss - Airhandler (Painterly Relief Mix).milk",
    "Aderrasi + Geiss - Airhandler (Square Mix).milk",
    "Flexi - evolved from empirical modelling.milk",
    "Geiss - 3 layers (Minefield Mix).milk",
    "Geiss - All-Spark.milk",
    "Geiss - All-Spark Polar.milk",
    "Geiss - All-Spark Sinews.milk",
    "Geiss - Aurora Industrialis.milk",
    "Geiss - Bas Relief.milk",
    "Geiss - Brain Zoom 3.milk",
    "Geiss - Brain Zoom 3 (random texture mix).milk",
    "Geiss - Brain Zoom 4.milk",
    "Geiss - Cauldron - painterly 2.milk",
    "Geiss - Cauldron - Tendrils.milk",
    "Geiss - Cepia Dither.milk",
    "Geiss - Chromatexture Paint-In 2.milk",
    "Geiss - Chrome.milk",
    "Geiss - Color Pox (Acid Impression Mix).milk",
    "Geiss - Color Pox (Measles Mix).milk",
    "Geiss - Color Pox (Van Gogh Mix).milk",
    "Geiss - Confetti (Kaleidoscope Mix).milk",
    "Geiss - Cosmic Dust 2 - cloud journey.milk",
    "Geiss - Cosmic Dust 2 - Game of Life mix.milk",
    "Geiss - Cosmic Dust 2 - Laplacian Mix.milk",
    "Geiss - Cosmic Dust 2 - quasistatic noise (Grow Mix).milk",
    "Geiss - Cosmic Dust 2 - quasistatic noise desat trails 2.milk",
    "Geiss - Cosmic Dust 2 - quasistatic noise desat trails.milk",
    "Geiss - Cosmic Dust 2 - static noise.milk",
    "Geiss - Cosmic Dust 2 - Trails 5b.milk",
    "Geiss - Cosmic Dust 2 - Trails 7.milk",
    "Geiss - Beat Dots 2.milk",
    "Geiss - Constant Velocity - angular blur.milk",
    "Flexi - predator-prey-spirals [stahlregens gelatine finish].milk",
    "Bmelgren + Geiss - Godhead (Canvas Mix).milk",
    "EoS + Geiss - glowsticks v2 03 music shifter edit b (water mix).milk",
    "EoS + Phat + Geiss - chasers 15 sentinels male and female (Dementia Mix).milk",
    "fiShbRaiN + geiss - witchcraft (Grow Mix 2).milk",
    "fiShbRaiN + geiss - witchcraft (Grow Mix 3).milk",
    "fiShbRaiN + geiss - witchcraft (Grow Mix).milk",
    "Geiss - beetle bore - color invert mirror x.milk",
    "Geiss - Cycloid 1 - painterly vortex 3.milk",
    "Geiss - Dancing Spirits.milk",
    "Geiss - Desert Rose (Grow Mix).milk",
    "Geiss - Desert Rose 2.milk",
    "Geiss - Digitunnel.milk",
    "Geiss - Drop Shadow 1.milk",
    "Geiss - Drop Shadow 2.milk",
    "Geiss - Dynamic Swirls 2 - max invert.milk",
    "Geiss - Explosion 2.milk",
    "Geiss - Explosion 3 (Relief Mix).milk",
    "Geiss - Explosion 3.milk",
    "Geiss - Explosion.milk",
    "Geiss - Fog Zone.milk",
    "Geiss - Game of Life 2.milk",
    "Geiss - Game of Life 3.milk",
    "Geiss - Game of Life.milk",
    "Geiss - Hyperion (LSB mix).milk",
    "Geiss - Iris Storm.milk",
    "Geiss - Julia Fractal 3 square mix.milk",
    "Geiss - Julia Fractal 3.milk",
    "Geiss - Kaleidoscope 1.milk",
    "Geiss - Liquid Beats 2.milk",
    "Geiss - Liquid Beats.milk",
    "Geiss - Mash-Up 1.milk",
    "Geiss - Mash-Up 3.milk",
    "Geiss - Mash-Up 4.milk",
    "Geiss - MicroCheckers 2.milk",
    "Geiss - MicroCheckers 5.milk",
    "Geiss - Mosaic Octopus 7.milk",
    "Geiss - Mosaic Octopus.milk",
    "Geiss - Motion Blur 2.milk",
    "Geiss - Planar Travel.milk",
    "Geiss - Plasma.milk",
    "Geiss - Reaction Diffusion (Relief Mix).milk",
    "Geiss - Reaction Diffusion (Royal Crown Mix).milk",
    "Geiss - Rose 4 (LSB mix).milk",
    "Geiss - Rose 5 Crossfire Beats.milk",
    "Geiss - Skin Dots 10.milk",
    "Geiss - Skin Dots 10b.milk",
    "Geiss - Skin Dots 3.milk",
    "Geiss - Skin Dots 9.milk",
    "Geiss - Skin Dots Multi-layer 1.milk",
    "Geiss - Smoke Rings.milk",
    "Geiss - Smoke Trail.milk",
    "Geiss - Soft.milk",
    "Geiss - Swirlie 2.milk",
    "Geiss - Tokamak Plus 4.milk",
    "Geiss - Virus 2.milk",
    "Geiss - Virus Broth.milk",
    "Geiss - Vortex 2 Painterly.milk",
    "MilkDrop2077.0001.milk",
    "MilkDrop2077.0002.milk",
    "MilkDrop2077.0003.milk",
    "Rovastar - Starquake (Sunquake MD2 Mix).milk",
    "Rovastar + Geiss - Hyperkaleidoscope Glow 2 motion blur.milk",
    "Rovastar + Geiss - Snapshot Of Space (LSB mix).milk",
    "shifter - tumbling cubes (endless) radial blur.milk",
    "shifter + geiss - neon pulse (glow mix).milk",
    "Stahlregen & fiSHbRaiN + flexi + Geiss + shifter - Stonecraft (Beetle Relief mix).milk",
    "Stahlregen & Geiss + TobiasWolfBoi - Space Gelatin (Color Xplosion).milk",
    "UWP.milk",
    "Vovan - Bass With Flover - smooth kaleidoscope.milk",
    "xmuzack + martin + Mig + EoS - look inside the stained glass flame.milk",
    "Zylot - In death there is life (Dancing Lights mix).milk",
    "Zylot - In death there is life (Geiss Layered Mix).milk",
    "Unchained + Geiss - Furious Spirals (Blur and Glow Remix).milk",
    "ech0 - purp-trip of purpose.milk",
    "fed - slowfast 1.1 (geiss composite remix).milk",
    "Geiss - Desert Rose 4.milk",
    "Geiss - MicroCheckers 3.milk",
    "MilkDrop2077.0010.milk",
    "Rovastar + Geiss - Hurricane Nightmare (Gold Chrome Mix).milk",
    "Rovastar + Loadus - FractalDrop (Active Sparks Mix) Steady.milk",
    "Rovastar + Loadus + Geiss - FractalDrop (Atmospheric Mix).milk",
    "Rovastar + Loadus + Geiss - FractalDrop (Cauliflower Mix).milk",
    "shifter - feathers (angel wings)_phat_remix relief 2.milk",
    "Vovan + Geiss - Bass With Flover (Feedback Mix).milk",
    "Zylot - Crossing Over (Geiss Tweak).milk",
];

fn read_shader_source_from_zip(zip_path: &Path) -> Result<ShaderSource, String> {
    let (_entry_name, content, format) = super::zip_loader::read_shader_from_zip(zip_path)?;

    let mut name = zip_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    if format == ShaderFormat::GlslShaderToy {
        #[derive(serde::Deserialize)]
        struct ShaderToyJson {
            #[serde(default)]
            info: Option<ShaderToyJsonInfo>,
            renderpass: Vec<super::shadertoy::ShaderToyPass>,
        }

        #[derive(serde::Deserialize)]
        struct ShaderToyJsonInfo {
            #[serde(default)]
            name: Option<String>,
        }

        let json_data: ShaderToyJson = serde_json::from_str(&content).map_err(|e| {
            format!(
                "Failed to parse ShaderToy JSON in {}: {}",
                zip_path.display(),
                e
            )
        })?;

        if let Some(json_name) = json_data.info.as_ref().and_then(|i| i.name.as_ref())
            && !json_name.is_empty()
        {
            name = json_name.clone();
        }

        let image_pass = json_data
            .renderpass
            .iter()
            .find(|p| p.type_ == "image")
            .ok_or_else(|| {
                format!(
                    "No 'image' pass found in ShaderToy JSON: {}",
                    zip_path.display()
                )
            })?;

        let common_pass = json_data.renderpass.iter().find(|p| p.type_ == "common");
        let common_code = common_pass.map(|p| p.code.as_str()).unwrap_or("");

        let final_source = if common_code.is_empty() {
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

        let shadertoy_metadata = Some(super::ShaderToyMetadata {
            audio_channel,
            passes: json_data.renderpass,
        });

        let hash = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            content.hash(&mut hasher);
            final_source.hash(&mut hasher);
            if let Ok(json_str) = serde_json::to_string(&shadertoy_metadata) {
                json_str.hash(&mut hasher);
            }
            hasher.finish()
        };

        return Ok(ShaderSource {
            path: zip_path.to_path_buf(),
            name,
            source: final_source,
            format: ShaderFormat::GlslShaderToy,
            isf_metadata: None,
            shadertoy_metadata,
            hash,
            cached_wgsl: None,
            cached_warp_wgsl: None,
            cached_comp_wgsl: None,
            cached_per_pixel_wgsl: None,
        });
    }

    let isf_metadata = match super::isf::extract_isf_block(&content) {
        Some(json_str) => match super::isf::deserialize_isf(&json_str) {
            Ok(metadata) => Some(metadata),
            Err(e) => {
                return Err(format!(
                    "ISF metadata deserialization error in {}: {}",
                    zip_path.display(),
                    e
                ));
            }
        },
        None => None,
    };

    let detected_format = if isf_metadata.is_some() {
        ShaderFormat::GlslGeneric
    } else {
        format
    };

    let hash = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        content.hash(&mut hasher);
        if let Some(ref isf_meta) = isf_metadata
            && let Ok(json_str) = serde_json::to_string(isf_meta)
        {
            json_str.hash(&mut hasher);
        }
        hasher.finish()
    };

    Ok(ShaderSource {
        path: zip_path.to_path_buf(),
        name,
        source: content,
        format: detected_format,
        isf_metadata,
        shadertoy_metadata: None,
        hash,
        cached_wgsl: None,
        cached_warp_wgsl: None,
        cached_comp_wgsl: None,
        cached_per_pixel_wgsl: None,
    })
}

pub fn detect_format(path: &Path, content: &str) -> ShaderFormat {
    match path.extension().and_then(|e| e.to_str()) {
        Some("wgsl") => ShaderFormat::Wgsl,
        Some("fs") => {
            if content.contains("mainImage") {
                ShaderFormat::GlslShaderToy
            } else {
                ShaderFormat::GlslGeneric
            }
        }
        Some("json") => {
            if content.contains("\"renderpass\"")
                && content.contains("\"code\"")
                && content.contains("mainImage")
            {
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

    if extension == Some("zip") {
        return read_shader_source_from_zip(path);
    }

    let mut name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let raw_content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read {}: {}", path.display(), e))?;

    let mut isf_metadata = None;
    let mut shadertoy_metadata = None;
    let mut final_source;
    let format;

    if extension == Some("json") {
        #[derive(serde::Deserialize)]
        struct Info {
            #[serde(default)]
            name: Option<String>,
        }

        #[derive(serde::Deserialize)]
        struct ShaderToyJson {
            #[serde(default)]
            info: Option<Info>,
            renderpass: Vec<super::shadertoy::ShaderToyPass>,
        }

        let json_data: ShaderToyJson = serde_json::from_str(&raw_content).map_err(|e| {
            format!(
                "Failed to parse ShaderToy JSON in {}: {}",
                path.display(),
                e
            )
        })?;

        if let Some(json_name) = json_data.info.as_ref().and_then(|i| i.name.as_ref())
            && !json_name.is_empty()
        {
            name = json_name.clone();
        }

        let image_pass = json_data
            .renderpass
            .iter()
            .find(|p| p.type_ == "image")
            .ok_or_else(|| {
                format!(
                    "No 'image' pass found in ShaderToy JSON: {}",
                    path.display()
                )
            })?;

        let common_pass = json_data.renderpass.iter().find(|p| p.type_ == "common");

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
        shadertoy_metadata = Some(super::ShaderToyMetadata {
            audio_channel,
            passes: json_data.renderpass,
        });
    } else {
        format = detect_format(path, &raw_content);
        final_source = raw_content.clone();

        if format == ShaderFormat::GlslShaderToy {
            let json_path = path.with_extension("json");
            let mut passes = Vec::new();
            let mut audio_channel = 0;
            if json_path.exists()
                && let Ok(json_content) = fs::read_to_string(&json_path)
            {
                #[derive(serde::Deserialize)]
                struct ShaderToyJson {
                    renderpass: Vec<super::shadertoy::ShaderToyPass>,
                }

                if let Ok(json_data) = serde_json::from_str::<ShaderToyJson>(&json_content) {
                    passes = json_data.renderpass;
                    let common_pass = passes.iter().find(|p| p.type_ == "common");
                    if let Some(common) = common_pass {
                        final_source = format!("{}\n{}", common.code, final_source);
                    }

                    if let Some(image_pass) = passes.iter().find(|p| p.type_ == "image") {
                        let mut found_audio = false;
                        for input in &image_pass.inputs {
                            if input.type_ == "music"
                                || input.type_ == "musicstream"
                                || input.type_ == "mic"
                            {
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
                    }
                }
            }

            if passes.is_empty() {
                let mut inputs = Vec::new();
                let ichannels = super::transpile::detect_ichannel_references(&final_source);
                for ch in ichannels {
                    let type_ = if ch == 0 {
                        "music".to_string()
                    } else {
                        "texture".to_string()
                    };
                    inputs.push(super::shadertoy::ShaderToyInput {
                        channel: ch,
                        type_,
                        id: None,
                        filepath: None,
                    });
                }
                passes.push(super::shadertoy::ShaderToyPass {
                    name: "Image".to_string(),
                    type_: "image".to_string(),
                    code: final_source.clone(),
                    inputs,
                    wgsl: None,
                });
            } else {
                // Update image pass's code with the actual glsl file contents (which might be hot-reloaded)
                if let Some(image_pass) = passes.iter_mut().find(|p| p.type_ == "image") {
                    image_pass.code = final_source.clone();
                }
            }

            shadertoy_metadata = Some(super::ShaderToyMetadata {
                audio_channel,
                passes,
            });
        }

        isf_metadata = match super::isf::extract_isf_block(&final_source) {
            Some(json_str) => match super::isf::deserialize_isf(&json_str) {
                Ok(metadata) => Some(metadata),
                Err(e) => {
                    return Err(format!(
                        "ISF metadata deserialization error in {}: {}",
                        path.display(),
                        e
                    ));
                }
            },
            None => None,
        };
    }

    let hash = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        raw_content.hash(&mut hasher);
        final_source.hash(&mut hasher);
        if let Some(ref st_meta) = shadertoy_metadata
            && let Ok(json_str) = serde_json::to_string(st_meta)
        {
            json_str.hash(&mut hasher);
        }
        if let Some(ref isf_meta) = isf_metadata
            && let Ok(json_str) = serde_json::to_string(isf_meta)
        {
            json_str.hash(&mut hasher);
        }
        hasher.finish()
    };

    Ok(ShaderSource {
        path: path.to_path_buf(),
        name,
        source: final_source,
        format,
        isf_metadata,
        shadertoy_metadata,
        hash,
        cached_wgsl: None,
        cached_warp_wgsl: None,
        cached_comp_wgsl: None,
        cached_per_pixel_wgsl: None,
    })
}

/// Load a shader as a DynamicEffect, handling all format variants.
///
/// Returns `Ok(DynamicEffect)` if the shader compiled successfully,
/// or `Err(String)` with an error description.
/// Used by both initial loading and hot-reload.
pub fn load_shader_as_effect(
    shader_source: &mut ShaderSource,
    device: &wgpu::Device,
    config: &RenderConfig,
) -> Result<crate::vis::dynamic_effect::DynamicEffect, String> {
    // Skip presets that hard-crash the renderer (see EXCLUDED_MILKDROP_PRESETS).
    if let Some(name) = shader_source.path.file_name().and_then(|s| s.to_str())
        && EXCLUDED_MILKDROP_PRESETS.contains(&name)
    {
        tracing::warn!("Skipping excluded MilkDrop preset: {name}");
        return Err(format!("excluded preset: {name}"));
    }
    let mut math_engine = None;
    let mut warp_wgsl = None;
    let mut comp_wgsl = None;
    let mut per_pixel_wgsl = None;
    let mut isf_metadata = shader_source.isf_metadata.clone();
    let mut shadertoy_metadata = shader_source.shadertoy_metadata.clone();
    if isf_metadata.is_some() {
        shadertoy_metadata = None;
    }
    let mut has_custom_warp = false;
    let mut texpack_texture: Option<String> = None;

    let wgsl_source: String = if let Some(ref cached) = shader_source.cached_wgsl {
        if shader_source.format == ShaderFormat::MilkDrop {
            warp_wgsl = shader_source.cached_warp_wgsl.clone();
            comp_wgsl = shader_source.cached_comp_wgsl.clone();
            per_pixel_wgsl = shader_source.cached_per_pixel_wgsl.clone();

            let preset = super::milkdrop::parse_milk_file(&shader_source.path)
                .map_err(|e| format!("Failed to parse .milk file: {}", e))?;
            has_custom_warp = preset.warp_shader.is_some();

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
        }
        cached.clone()
    } else {
        let wgsl = match shader_source.format {
            ShaderFormat::Wgsl => shader_source.source.clone(),
            ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                let is_isf = isf_metadata.is_some();
                if is_isf {
                    if let Err(diag) =
                        super::transpile::check_compatibility(&shader_source.source, is_isf)
                    {
                        return Err(diag.human_readable());
                    }
                    if let Some(ref mut metadata) = isf_metadata {
                        let pass_count = metadata.passes.len();
                        if pass_count > 0 {
                            for i in 0..pass_count {
                                let wgsl = super::isf::transpile_isf_pass(
                                    &shader_source.source,
                                    metadata,
                                    i,
                                )
                                .map_err(|e| {
                                    format!("Naga conversion error in ISF pass {}: {}", i, e)
                                })?;
                                metadata.passes[i].wgsl = Some(wgsl);
                            }
                            shader_source.isf_metadata = Some(metadata.clone());
                            metadata.passes[pass_count - 1]
                                .wgsl
                                .clone()
                                .ok_or_else(|| {
                                    "ISF final pass WGSL missing after transpilation".to_string()
                                })?
                        } else {
                            let trans = super::isf::transpile_isf(&shader_source.source, metadata)
                                .map_err(|e| format!("Naga conversion error: {}", e))?;
                            shader_source.isf_metadata = Some(metadata.clone());
                            trans
                        }
                    } else {
                        return Err("ISF metadata missing".to_string());
                    }
                } else if let Some(ref mut st_meta) = shadertoy_metadata {
                    let common_code = st_meta
                        .passes
                        .iter()
                        .find(|p| p.type_ == "common")
                        .map(|p| p.code.clone())
                        .unwrap_or_default();

                    for pass in &mut st_meta.passes {
                        if pass.type_ == "common" || pass.type_ == "sound" {
                            continue;
                        }
                        let combined_code = if common_code.is_empty() {
                            pass.code.clone()
                        } else {
                            format!("{}\n{}", common_code, pass.code)
                        };
                        if let Err(diag) =
                            super::transpile::check_compatibility(&combined_code, false)
                        {
                            return Err(diag.human_readable());
                        }
                        let source_with_isf = super::isf::inject_isf_uniforms(&combined_code);
                        let wgsl =
                            super::shadertoy::transpile_preset(&source_with_isf).map_err(|e| {
                                format!("Naga conversion error in pass '{}': {}", pass.name, e)
                            })?;
                        pass.wgsl = Some(wgsl);
                    }

                    shader_source.shadertoy_metadata = Some(st_meta.clone());

                    let image_pass = st_meta
                        .passes
                        .iter()
                        .find(|p| p.type_ == "image")
                        .ok_or_else(|| "No 'image' pass found in ShaderToy metadata".to_string())?;
                    image_pass
                        .wgsl
                        .clone()
                        .ok_or_else(|| "Image pass WGSL compilation failed".to_string())?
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
                has_custom_warp = preset.warp_shader.is_some();
                // Detect the texpack texture from the original HLSL: the
                // transpiled WGSL canonicalizes sampler names, so WGSL-based
                // detection fails on the contract path.
                texpack_texture = super::milkdrop::detect_texpack_texture(&preset);

                // Vertical-slice path: for allow-listed presets, transpile the
                // warp/composite shaders via webgpu-milk against the render
                // contract. On any failure we silently fall back to the
                // existing rewriter path below.
                if use_contract_path()
                    && let Ok(out) = webgpu_milk::transpile_contract(&shader_source.source)
                {
                    warp_wgsl = out.warp;
                    comp_wgsl = out.composite;
                    per_pixel_wgsl = out.per_pixel;
                    if let Some(w) = &warp_wgsl {
                        shader_source.cached_warp_wgsl = Some(w.clone());
                    }
                    if let Some(c) = &comp_wgsl {
                        shader_source.cached_comp_wgsl = Some(c.clone());
                    }
                    if let Some(p) = &per_pixel_wgsl {
                        shader_source.cached_per_pixel_wgsl = Some(p.clone());
                    }
                }

                let warp_glsl = if warp_wgsl.is_none() {
                    if let Some(ref custom_warp) = preset.warp_shader {
                        super::milkdrop::translate_milkdrop_hlsl_to_glsl(
                            custom_warp,
                            true,
                            tex_wrap,
                            Some(&preset),
                        )
                    } else {
                        super::milkdrop::translate_milkdrop_hlsl_to_glsl(
                            "void main() {\n\
                             ret = GetPixel(uv);\n\
                         }",
                            true,
                            tex_wrap,
                            Some(&preset),
                        )
                    }
                } else {
                    String::new()
                };
                if warp_wgsl.is_none() && !warp_glsl.is_empty() {
                    let w_wgsl = super::milkdrop::transpile_milkdrop(&warp_glsl, tex_wrap, false)
                        .map_err(|e| format!("Warp GLSL to WGSL error: {}", e))?;
                    warp_wgsl = Some(w_wgsl.clone());
                    shader_source.cached_warp_wgsl = Some(w_wgsl);
                }

                let comp_glsl = if comp_wgsl.is_none() {
                    if let Some(ref custom_comp) = preset.composite_shader {
                        super::milkdrop::translate_milkdrop_hlsl_to_glsl(
                            custom_comp,
                            false,
                            tex_wrap,
                            Some(&preset),
                        )
                    } else {
                        let gamma = preset.get_param(
                            "fgammaadj",
                            crate::config::get_milkdrop_default("fgammaadj") as f32,
                        );
                        super::milkdrop::translate_milkdrop_hlsl_to_glsl(
                            &format!(
                                "void main() {{\n\
                            vec3 col = GetPixel(uv).rgb;\n\
                            col = pow(col, vec3(1.0 / {:.6}));\n\
                            ret = col;\n\
                        }}",
                                gamma
                            ),
                            false,
                            tex_wrap,
                            Some(&preset),
                        )
                    }
                } else {
                    String::new()
                };
                if comp_wgsl.is_none() && !comp_glsl.is_empty() {
                    let c_wgsl = super::milkdrop::transpile_milkdrop(&comp_glsl, tex_wrap, true)
                        .map_err(|e| format!("Composite GLSL to WGSL error: {}", e))?;
                    comp_wgsl = Some(c_wgsl.clone());
                    shader_source.cached_comp_wgsl = Some(c_wgsl);
                }

                let pp_wgsl = if per_pixel_wgsl.is_some() {
                    per_pixel_wgsl
                } else if !preset.per_pixel_eqs.is_empty() {
                    let w = super::milkdrop::transpile_per_pixel(&preset.per_pixel_eqs).map_err(
                        |e| {
                            format!(
                                "Per-pixel GLSL to WGSL error in {}: {}",
                                shader_source.path.display(),
                                e
                            )
                        },
                    )?;
                    Some(w)
                } else {
                    None
                };
                per_pixel_wgsl = pp_wgsl.clone();
                shader_source.cached_per_pixel_wgsl = pp_wgsl;

                String::new()
            }
            ShaderFormat::Unknown => {
                return Err(format!(
                    "Unknown preset format: {}",
                    shader_source.path.display()
                ));
            }
            ShaderFormat::Incompatible => {
                return Err("incompatible shader".to_string());
            }
        };
        shader_source.cached_wgsl = Some(wgsl.clone());
        wgsl
    };

    let mut effect = crate::vis::dynamic_effect::DynamicEffect::new(
        shader_source.name.clone(),
        wgsl_source,
        isf_metadata,
        shadertoy_metadata,
        math_engine,
        warp_wgsl,
        comp_wgsl,
        per_pixel_wgsl,
        has_custom_warp,
    );
    if let crate::vis::dynamic_effect::DynamicEffect::MilkDrop(e) = &mut effect
        && let Some(name) = texpack_texture
    {
        e.set_texpack_texture_name(Some(name));
    }
    let init_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        use crate::vis::effect_trait::VisualEffect;
        effect.init(device, config);
    }))
    .is_ok();
    if init_ok {
        Ok(effect)
    } else {
        Err(format!("Failed to init effect '{}'", shader_source.name))
    }
}

/// Try to extract the `name` field from a ShaderToy JSON file.
/// Returns `Some(name)` if the file is valid JSON with a non-empty name field, `None` otherwise.
pub fn try_extract_json_name(path: &Path) -> Option<String> {
    let extension = path.extension().and_then(|e| e.to_str())?;

    if extension == "json" {
        let content = fs::read_to_string(path).ok()?;
        let value: serde_json::Value = serde_json::from_str(&content).ok()?;
        let name = value.get("info")?.get("name")?.as_str()?.to_string();
        if name.is_empty() { None } else { Some(name) }
    } else if extension == "zip" {
        let (_entry_name, content) = super::zip_loader::read_zip_entry(path, ".json").ok()?;
        let value: serde_json::Value = serde_json::from_str(&content).ok()?;
        let name = value.get("info")?.get("name")?.as_str()?.to_string();
        if name.is_empty() { None } else { Some(name) }
    } else {
        None
    }
}

pub fn discover_shaders_with_check(
    preset_dir: &Path,
) -> Vec<(PathBuf, ShaderFormat, Option<Diagnostic>)> {
    if !preset_dir.exists() {
        return Vec::new();
    }
    let mut results = Vec::new();
    discover_recursive_with_check(preset_dir, &mut results);
    results.sort_by(|a, b| a.0.cmp(&b.0));
    results
}

fn discover_recursive_with_check(
    dir: &Path,
    results: &mut Vec<(PathBuf, ShaderFormat, Option<Diagnostic>)>,
) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(name) = path.file_name().and_then(|n| n.to_str())
                && !name.starts_with('.')
            {
                discover_recursive_with_check(&path, results);
            }
        } else if path.is_file()
            && let Some(ext) = path.extension().and_then(|e| e.to_str())
        {
            match ext {
                "wgsl" | "fs" | "milk" | "json" => {
                    if let Ok(content) = fs::read_to_string(&path) {
                        let format = detect_format(&path, &content);
                        let is_isf = super::isf::extract_isf_block(&content).is_some();
                        let diag = match format {
                            ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                                super::transpile::check_compatibility(&content, is_isf).err()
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
                "zip" => {
                    if let Ok((_entry_name, content, format)) =
                        super::zip_loader::read_shader_from_zip(&path)
                    {
                        let is_isf = super::isf::extract_isf_block(&content).is_some();
                        let diag = match format {
                            ShaderFormat::GlslShaderToy | ShaderFormat::GlslGeneric => {
                                super::transpile::check_compatibility(&content, is_isf).err()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shader_cache_bypasses_transpilation() {
        let (device, _queue, has_gpu) = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                flags: wgpu::InstanceFlags::default(),
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                backend_options: wgpu::BackendOptions::default(),
                display: None,
            });
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await;
            if let Ok(adapter) = adapter {
                if let Ok((device, queue)) = adapter
                    .request_device(&wgpu::DeviceDescriptor::default())
                    .await
                {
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

        let render_config = crate::renderer::RenderConfig {
            width: 800,
            height: 600,
            grid_width: 80,
            grid_height: 24,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: crate::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };

        let mut source = ShaderSource {
            name: "test_cache_bypass".to_string(),
            path: std::path::PathBuf::from("dummy.glsl"),
            format: ShaderFormat::GlslShaderToy,
            source: "GARBAGE / INVALID GLSL THAT WOULD FAIL NAGA / COMPATIBILITY CHECK".to_string(),
            isf_metadata: None,
            shadertoy_metadata: None,
            hash: 12345,
            cached_wgsl: Some(
                r#"
struct AudioUniforms {
    bass: f32, mid: f32, treble: f32, total_energy: f32,
    spectral_flux: f32, beat: u32, time: f32, delta_time: f32,
    resolution: vec2<f32>,
};
@group(0) @binding(0) var<uniform> audio: AudioUniforms;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 0.0, 0.0, 1.0);
}
"#
                .to_string(),
            ),
            cached_warp_wgsl: None,
            cached_comp_wgsl: None,
            cached_per_pixel_wgsl: None,
        };

        let effect_res = load_shader_as_effect(&mut source, dev, &render_config);
        assert!(
            effect_res.is_ok(),
            "Failed to compile cached WGSL (transpilation bypass failed): {:?}",
            effect_res.err()
        );
    }

    #[test]
    fn milkdrop_transpiler_override_selects_path() {
        // Rewriter override must disable the contract path.
        set_milkdrop_transpiler(MilkdropTranspilerMode::Rewriter);
        assert!(!use_contract_path());
        // Contract override and Auto (retirement default) enable it.
        set_milkdrop_transpiler(MilkdropTranspilerMode::Contract);
        assert!(use_contract_path());
        set_milkdrop_transpiler(MilkdropTranspilerMode::Auto);
        assert!(use_contract_path());
    }

    #[test]
    fn webgpu_milk_contract_emits_fragment_for_milkdrop() {
        // The vertical-slice contract path: webgpu-milk transpiles a MilkDrop
        // warp/composite shader body to a fragment module targeting the frozen
        // render contract (Uniforms at binding 0, sampler_main at 3/24).
        let milk = "per_frame_1=` a = 1.0;\n\
                    comp_1=ret = saturate(lerp(tex2D(sampler_main, uv).rgb, vec3(bass), 0.5));\n";
        let out = webgpu_milk::transpile_contract(milk).expect("contract transpile");
        let fs = out
            .composite
            .expect("composite WGSL emitted for a comp_* preset");
        assert!(fs.contains("@fragment"), "must be a fragment module:\n{fs}");
        assert!(fs.contains("fn fs_main"));
        assert!(fs.contains("struct Uniforms"));
        assert!(fs.contains("@group(0) @binding(3)"), "feedback tex at 3");
        assert!(fs.contains("vec4f(ret, 1.0)"), "writes ret color");
    }

    #[test]
    fn webgpu_milk_slice_preset_compiles_and_inits() {
        // Vertical-slice compile+run gate: an allow-listed preset must load
        // through the webgpu-milk contract path, compile its warp/composite
        // fragment pipelines against t-viz's vertex shaders + bind group, and
        // initialize the MilkDrop effect. Skipped when no GPU adapter.
        let (device, _queue, has_gpu) = pollster::block_on(async {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                flags: wgpu::InstanceFlags::default(),
                memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
                backend_options: wgpu::BackendOptions::default(),
                display: None,
            });
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await;
            if let Ok(adapter) = adapter {
                if let Ok((device, queue)) = adapter
                    .request_device(&wgpu::DeviceDescriptor::default())
                    .await
                {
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

        let render_config = crate::renderer::RenderConfig {
            width: 800,
            height: 600,
            grid_width: 80,
            grid_height: 24,
            texture_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            transition_speed: crate::renderer::TransitionSpeed::Standard,
            grid_refresh_rate: 60,
            enable_profiling: false,
        };

        let path =
            std::path::PathBuf::from("presets/debugging/milkdrop/Geiss - Bipolar 2 Enhanced.milk");
        let text = std::fs::read_to_string(&path).expect("slice preset file present");
        let mut source = ShaderSource {
            name: "Geiss - Bipolar 2 Enhanced".to_string(),
            path,
            format: ShaderFormat::MilkDrop,
            source: text,
            isf_metadata: None,
            shadertoy_metadata: None,
            hash: 42001,
            cached_wgsl: None,
            cached_warp_wgsl: None,
            cached_comp_wgsl: None,
            cached_per_pixel_wgsl: None,
        };
        assert!(
            WGPU_MILK_SLICE_PRESETS.contains(&source.path.file_name().unwrap().to_str().unwrap()),
            "preset must be allow-listed for the contract path"
        );

        let effect_res = load_shader_as_effect(&mut source, dev, &render_config);
        assert!(
            effect_res.is_ok(),
            "slice preset failed to compile+init via webgpu-milk contract path: {:?}",
            effect_res.err()
        );
    }
}
