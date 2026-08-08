pub mod builtin_waves;
pub mod custom_shapes;
pub mod custom_waves;
pub mod error_log;
pub mod golden_diff;
pub mod hot_reload;
pub mod isf;
pub mod loader;
pub mod math_context;
pub mod math_engine;
pub mod math_expr;
pub mod milkdrop;
pub mod milkdrop_rewriter;
pub mod motion_vectors;
pub mod shadertoy;
pub mod transpile;
pub mod vertex_context;
pub mod vertex_types;
pub mod warp_mesh;
pub mod zip_loader;

pub use isf::{IsfField, IsfMetadata, IsfParam, transpile_isf};
pub use milkdrop_rewriter::strip_sampler_worms_declarations;
pub use vertex_context::VertexContext;

use std::path::PathBuf;

pub use error_log::{
    ShaderErrorContext, ShaderStage, clear_error_log, extract_naga_span, log_shader_error,
    log_shader_error_with, write_error_entry,
};
pub use hot_reload::{HotReloadHandler, watch_shader_directory};
pub use loader::{load_shader_as_effect, read_shader_source};
pub use milkdrop::{
    MILKDROP_WGSL_MAPPING, MilkDropPreset, TEXPACK_NAMES, detect_texpack_texture,
    detect_texpack_texture_in_sources, generate_milkdrop_functions, generate_milkdrop_injection,
    generate_milkdrop_preamble, is_milk_content, parse_milk_file, translate_milkdrop_hlsl_to_glsl,
    transpile_milkdrop,
};
pub use shadertoy::{ShaderToyMetadata, inject_shadertoy_preamble, transpile_preset};
pub use transpile::{
    Diagnostic, check_compatibility, detect_ichannel_references, glsl_to_wgsl, normalize_version,
};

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
