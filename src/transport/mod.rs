pub mod capabilities;
pub mod convert;
pub mod glyphs;
pub mod grid;
pub mod info_bar;
pub mod output;

pub use capabilities::{capabilities_string, Capabilities, TerminalKind};
pub use convert::pixels_to_grid;
pub use glyphs::GlyphRenderer;
pub use grid::CharCell;
pub use grid::CharGrid;
pub use info_bar::render_info_bar;
pub use output::should_render;

use std::time::{Duration, Instant};

use crate::renderer::RenderConfig;

pub struct Transport {
    pub grid: CharGrid,
    pub previous_grid: CharGrid,
    pub stdout: std::io::Stdout,
    pub capabilities: Capabilities,
    pub glyph_renderer: GlyphRenderer,
    pub last_render: Instant,
    pub min_interval: Duration,
}

impl Transport {
    pub fn new(config: &RenderConfig) -> Self {
        let grid = CharGrid::new(config.grid_width, config.grid_height);
        let previous_grid = CharGrid::new(config.grid_width, config.grid_height);
        let caps = capabilities::detect_capabilities();
        let glyph_renderer = GlyphRenderer::new(&caps);
        let fps = config.grid_refresh_rate.max(1);
        let min_interval = Duration::from_micros(1_000_000 / fps as u64);

        tracing::info!("Terminal: {}", capabilities_string(&caps));

        Self {
            grid,
            previous_grid,
            stdout: std::io::stdout(),
            capabilities: caps,
            glyph_renderer,
            last_render: Instant::now(),
            min_interval,
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.grid = CharGrid::new(width, height);
        self.previous_grid = CharGrid::new(width, height);
        self.last_render = Instant::now();
    }

    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    pub fn should_render(&mut self) -> bool {
        output::should_render(&mut self.last_render, self.min_interval)
    }

    pub fn render_frame(&mut self, pixels: &[u8], render_width: u32, render_height: u32) {
        convert::pixels_to_grid(
            pixels,
            render_width,
            render_height,
            &mut self.grid,
            &self.capabilities,
            &self.glyph_renderer,
        );

        let _ = output::write_grid(&self.grid, Some(&self.previous_grid), &mut self.stdout);

        std::mem::swap(&mut self.grid, &mut self.previous_grid);
    }
}
