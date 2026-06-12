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
pub mod motion_vectors;
pub mod vertex_types;
pub mod warp_mesh;

pub use isf::{IsfMetadata, IsfParam, IsfField, transpile_isf};
pub use math_context::*;
pub use milkdrop_rewriter::*;
pub use milkdrop_rewriter::strip_sampler_worms_declarations;
pub use vertex_context::VertexContext;
pub use vertex_types::*;

use std::path::PathBuf;

pub use error_log::{clear_error_log, log_shader_error, write_error_entry};
pub use hot_reload::{watch_shader_directory, HotReloadHandler};
pub use loader::*;
pub use milkdrop::{
    MilkDropPreset, parse_milk_file, is_milk_content, generate_milkdrop_preamble,
    generate_milkdrop_functions, MILKDROP_WGSL_MAPPING, transpile_milkdrop,
    translate_milkdrop_hlsl_to_glsl, generate_milkdrop_injection,
};
pub use shadertoy::{inject_shadertoy_preamble, transpile_preset, ShaderToyMetadata};
pub use transpile::{glsl_to_wgsl, Diagnostic, check_compatibility, normalize_version, detect_ichannel_references};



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
