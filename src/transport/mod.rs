pub mod capabilities;
pub mod convert;
pub mod glyphs;
pub mod grid;
pub mod info_bar;
pub mod output;
pub mod retro_bar;

pub use capabilities::{Capabilities, TerminalKind, capabilities_string};
pub use convert::pixels_to_grid;
pub use glyphs::GlyphRenderer;
pub use grid::CharCell;
pub use grid::CharGrid;
pub use info_bar::{
    render_help_overlay, render_info_bar, render_status_popup, render_volume_popup,
};
pub use output::should_render;
pub use retro_bar::{render_retro_scroller, retro_bar_height};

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

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::style::Color;

    #[test]
    fn test_char_grid_creation() {
        let grid = CharGrid::new(80, 24);
        assert_eq!(grid.width(), 80);
        assert_eq!(grid.height(), 24);
    }

    #[test]
    fn test_char_grid_write_and_read() {
        let mut grid = CharGrid::new(10, 10);
        grid.set_cell(
            5,
            5,
            CharCell {
                character: 'X',
                fg: Color::Red,
                bg: Color::Black,
            },
        );
        let cell = grid.get_mut(5, 5).unwrap();
        assert_eq!(cell.character, 'X');
        assert_eq!(cell.fg, Color::Red);
    }

    #[test]
    fn test_char_grid_default_cells() {
        let mut grid = CharGrid::new(10, 10);
        let cell = grid.get_mut(5, 5).unwrap();
        assert_eq!(cell.character, ' ');
        assert_eq!(cell.fg, Color::White);
        assert_eq!(cell.bg, Color::Black);
    }
}
