pub mod error_log;
pub mod hot_reload;
pub mod isf;
pub mod loader;
pub mod milkdrop;
pub mod shadertoy;
pub mod transpile;
pub mod math_engine;
pub mod equation_parser;
pub mod math_context;
pub mod milkdrop_rewriter;
pub mod vertex_context;
pub mod custom_shapes;
pub mod builtin_waves;
pub mod custom_waves;
pub mod vertex_types;
pub mod warp_mesh;

pub use isf::{IsfMetadata, IsfParam, IsfField, transpile_isf};
pub use math_context::*;
pub use milkdrop_rewriter::*;
pub use milkdrop_rewriter::strip_sampler_worms_declarations;
pub use vertex_context::VertexContext;
pub use vertex_types::*;

use std::path::PathBuf;

pub use error_log::{clear_error_log, write_error_entry};
pub use hot_reload::{watch_shader_directory, HotReloadHandler};
pub use loader::*;
pub use milkdrop::{
    MilkDropPreset, parse_milk_file, is_milk_content, generate_milkdrop_preamble,
    generate_milkdrop_functions, MILKDROP_WGSL_MAPPING, transpile_milkdrop,
    translate_milkdrop_hlsl_to_glsl, generate_milkdrop_injection,
};
pub use shadertoy::{inject_shadertoy_preamble, transpile_preset, ShaderToyMetadata};
pub use transpile::{glsl_to_wgsl, Diagnostic, check_compatibility, normalize_version, detect_ichannel_references};

pub fn substitute_milkdrop_template(template: &str, preset: &MilkDropPreset) -> String {
    template
        .replace("MILKDROP_PARAM_RATING_VAL", &format!("{:.6}", preset.get_param("fRating", 3.0)))
        .replace("MILKDROP_PARAM_GAMMA_VAL", &format!("{:.6}", preset.get_param("fGamma", 1.0)))
        .replace("MILKDROP_PARAM_BRIGHTEN_VAL", &format!("{:.6}", preset.get_param("fBrighten", 0.0)))
        .replace("MILKDROP_PARAM_WARP_AMT_VAL", &format!("{:.6}", preset.get_q("q1", 0.01)))
        .replace("MILKDROP_PARAM_ZOOM_VAL", &format!("{:.6}", preset.get_q("q2", 0.9)))
        .replace("MILKDROP_Q1_VAL", &format!("{:.6}", preset.get_q("q1", 0.0)))
        .replace("MILKDROP_Q2_VAL", &format!("{:.6}", preset.get_q("q2", 0.0)))
        .replace("MILKDROP_Q3_VAL", &format!("{:.6}", preset.get_q("q3", 0.0)))
        .replace("MILKDROP_Q4_VAL", &format!("{:.6}", preset.get_q("q4", 0.0)))
        .replace("MILKDROP_Q5_VAL", &format!("{:.6}", preset.get_q("q5", 0.0)))
        .replace("MILKDROP_Q6_VAL", &format!("{:.6}", preset.get_q("q6", 0.0)))
        .replace("MILKDROP_Q7_VAL", &format!("{:.6}", preset.get_q("q7", 0.0)))
        .replace("MILKDROP_Q8_VAL", &format!("{:.6}", preset.get_q("q8", 0.0)))
}



#[derive(Debug, Clone, PartialEq)]
pub enum ShaderFormat {
    Wgsl,
    GlslShaderToy,
    GlslGeneric,
    MilkDrop,
    Unknown,
    Incompatible,
}

#[derive(Debug, Clone)]
pub struct ShaderSource {
    pub path: PathBuf,
    pub name: String,
    pub source: String,
    pub format: ShaderFormat,
    pub isf_metadata: Option<IsfMetadata>,
    pub shadertoy_metadata: Option<ShaderToyMetadata>,
    pub hash: u64,
    pub cached_wgsl: Option<String>,
    pub cached_warp_wgsl: Option<String>,
    pub cached_comp_wgsl: Option<String>,
    pub cached_per_pixel_wgsl: Option<String>,
}
