pub mod bindings;
pub mod gpu;
pub mod pipeline;
pub mod render_graph;
pub mod texture;
pub mod uniform;

pub use gpu::GpuRenderer;
pub use render_graph::{
    CompositeGridDraw, FullscreenQuadDraw, NodeInput, PassLoadOp, RenderGraph, RenderGraphDraw,
    RenderGraphNode,
};
pub use texture::AudioTexture;
pub use texture::RenderTexture;
pub use uniform::ShaderUniforms;
pub use uniform::TransitionUniforms;

#[derive(Clone)]
pub struct RenderConfig {
    pub width: u32,
    pub height: u32,
    pub grid_width: u32,
    pub grid_height: u32,
    pub texture_format: wgpu::TextureFormat,
    pub transition_speed: TransitionSpeed,
    pub grid_refresh_rate: u32,
    pub enable_profiling: bool,
}

#[derive(Clone)]
pub enum TransitionSpeed {
    Slow,
    Standard,
    Fast,
    Random,
    Custom(f32),
}

impl TransitionSpeed {
    pub fn transition_duration_ms(&self) -> f32 {
        match self {
            TransitionSpeed::Slow => 1000.0,
            TransitionSpeed::Standard => 500.0,
            TransitionSpeed::Fast => 200.0,
            TransitionSpeed::Random => {
                rand::random::<f32>() * 750.0 + 250.0
            }
            TransitionSpeed::Custom(ms) => *ms,
        }
    }
}

pub enum GpuError {
    NoAdapter,
    DeviceRequestFailed(wgpu::RequestDeviceError),
    NotReady,
    BufferTooSmall,
    Other(String),
}

impl std::fmt::Debug for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GpuError::NoAdapter => write!(f, "No compatible GPU adapter found"),
            GpuError::DeviceRequestFailed(e) => write!(f, "Device request failed: {}", e),
            GpuError::NotReady => write!(f, "GPU readback buffer not ready"),
            GpuError::BufferTooSmall => write!(f, "Destination buffer is too small"),
            GpuError::Other(msg) => write!(f, "GPU error: {}", msg),
        }
    }
}

impl std::fmt::Display for GpuError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

impl std::error::Error for GpuError {}

impl From<wgpu::RequestDeviceError> for GpuError {
    fn from(e: wgpu::RequestDeviceError) -> Self {
        GpuError::DeviceRequestFailed(e)
    }
}
