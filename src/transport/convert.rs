use crossterm::style::Color;

use crate::transport::capabilities::Capabilities;
use crate::transport::glyphs::GlyphRenderer;
use crate::transport::grid::CharGrid;

#[inline(always)]
pub fn quantize_color(r: u8, g: u8, b: u8, caps: &Capabilities) -> Color {
    if caps.supports_true_color {
        return Color::Rgb { r, g, b };
    }

    let r_quant = (r as u16 * 5 / 255) as u8;
    let g_quant = (g as u16 * 5 / 255) as u8;
    let b_quant = (b as u16 * 5 / 255) as u8;

    let is_gray = (r as i16 - g as i16).unsigned_abs() < 10
        && (r as i16 - b as i16).unsigned_abs() < 10
        && (g as i16 - b as i16).unsigned_abs() < 10;

    if is_gray {
        let gray = ((r as u16 + g as u16 + b as u16) / 3) as u8;
        let gray_idx = 232 + (gray as u16 * 23 / 255) as u8;
        return Color::AnsiValue(gray_idx);
    }

    let color_idx = 16 + (r_quant * 36) + (g_quant * 6) + b_quant;
    Color::AnsiValue(color_idx)
}

/// Downsamples the GPU render target pixels to the terminal character grid.
///
/// Near-black pixels (max channel <= 20) are treated as background and excluded
/// from the per-cell average, so thin bright lines and shapes on dark backgrounds
/// keep their full color and intensity at any render scale instead of being
/// averaged away into mud. Cell intensity is the perceptual luminance of the
/// active-pixel average, with a floor of 96 so dim-luminance colors (e.g. pure
/// blue) still produce visible characters. The perceptual luminance restores the
/// gradation that max-channel intensity flattens (notably in the spectrogram).
pub fn pixels_to_grid(
    pixels: &[u8],
    render_width: u32,
    render_height: u32,
    grid: &mut CharGrid,
    caps: &Capabilities,
    glyph_renderer: &GlyphRenderer,
) {
    let rows = grid.height();
    pixels_to_grid_rows(
        pixels,
        render_width,
        render_height,
        grid,
        rows,
        caps,
        glyph_renderer,
    );
}

/// Downsamples the GPU render target pixels into the top `max_rows` rows of
/// `grid` (clamped to `grid.height()`). Pass `grid.height() - 1` when the
/// bottom row is reserved for the info bar so no part of the visual is cut off.
pub fn pixels_to_grid_rows(
    pixels: &[u8],
    render_width: u32,
    render_height: u32,
    grid: &mut CharGrid,
    max_rows: u32,
    caps: &Capabilities,
    glyph_renderer: &GlyphRenderer,
) {
    if pixels.is_empty() || render_width == 0 || render_height == 0 {
        return;
    }

    let gw = grid.width() as usize;
    let gh = (max_rows.min(grid.height())) as usize;
    if gw == 0 || gh == 0 {
        return;
    }
    let total_cells = gw * gh;
    let rw = render_width as usize;
    let rh = render_height as usize;

    if pixels.len() < rw * rh * 4 {
        return;
    }

    // Allocate accumulators: each cell needs (r_sum, g_sum, b_sum, count)
    let mut cell_r = vec![0u32; total_cells];
    let mut cell_g = vec![0u32; total_cells];
    let mut cell_b = vec![0u32; total_cells];
    let mut cell_count = vec![0u32; total_cells];

    // Row-major pass: for each render pixel row, find which grid row(s) it maps to
    // and accumulate into the correct grid columns.
    for py in 0..rh {
        let gy = py * gh / rh;
        let row_offset = py * rw;

        for px in 0..rw {
            let idx = (row_offset + px) * 4;
            let r = pixels[idx] as u32;
            let g = pixels[idx + 1] as u32;
            let b = pixels[idx + 2] as u32;
            let max_val = r.max(g).max(b);
            if max_val > 20 {
                let gx = px * gw / rw;
                let cell_idx = gy * gw + gx;
                cell_r[cell_idx] += r;
                cell_g[cell_idx] += g;
                cell_b[cell_idx] += b;
                cell_count[cell_idx] += 1;
            }
        }
    }

    // Finalize cells
    for gy in 0..gh {
        for gx in 0..gw {
            let cell_idx = gy * gw + gx;
            let active_count = cell_count[cell_idx];

            let (r, g, b, intensity) =
                if let Some(divisor) = std::num::NonZeroU32::new(active_count) {
                    let div = divisor.get();
                    let r_act = (cell_r[cell_idx] / div) as f32;
                    let g_act = (cell_g[cell_idx] / div) as f32;
                    let b_act = (cell_b[cell_idx] / div) as f32;
                    let act_intensity = r_act.max(g_act).max(b_act);
                    let luminance = 0.299 * r_act + 0.587 * g_act + 0.114 * b_act;

                    let effective = if act_intensity > 20.0 && luminance < 96.0_f32 {
                        96.0_f32
                    } else {
                        luminance
                    };
                    let intensity = effective as u8;

                    (r_act as u8, g_act as u8, b_act as u8, intensity)
                } else {
                    (0, 0, 0, 0)
                };

            let character = glyph_renderer.char_for_luminance(intensity);

            if let Some(cell) = grid.get_mut(gx as u32, gy as u32) {
                cell.character = character;
                cell.fg = quantize_color(r, g, b, caps);
                cell.bg = Color::Rgb { r: 0, g: 0, b: 0 };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pixels_to_grid_color_uniform_intensity() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);

        // We create a grid of 3x1.
        // Cell 0: filled with pure red (255, 0, 0).
        // Cell 1: filled with pure green (0, 255, 0).
        // Cell 2: filled with pure blue (0, 0, 255).
        // The render resolution is 3x2. Each cell has 1x2 pixels.
        let render_width = 3;
        let render_height = 2;
        let mut grid = CharGrid::new(3, 1);

        let mut pixels = vec![0u8; (render_width * render_height * 4) as usize];

        // Populate pixels (RGBA format)
        // Row 0: Red, Green, Blue
        pixels[0..4].copy_from_slice(&[255, 0, 0, 255]);
        pixels[4..8].copy_from_slice(&[0, 255, 0, 255]);
        pixels[8..12].copy_from_slice(&[0, 0, 255, 255]);

        // Row 1: Red, Green, Blue
        pixels[12..16].copy_from_slice(&[255, 0, 0, 255]);
        pixels[16..20].copy_from_slice(&[0, 255, 0, 255]);
        pixels[20..24].copy_from_slice(&[0, 0, 255, 255]);

        pixels_to_grid(
            &pixels,
            render_width,
            render_height,
            &mut grid,
            &caps,
            &glyph_renderer,
        );

        // Assert that red and blue get the same character (both floored at the
        // visibility floor of 96, giving '▃'), while green is one level brighter
        // ('▄') due to its higher perceptual luminance.
        // This ensures dim-luminance colors remain visible while restoring the
        // perceptual gradation lost with pure max-channel intensity.
        let cells = grid.cells();
        assert!(cells[0].character != ' ');
        assert!(cells[1].character != ' ');
        assert!(cells[2].character != ' ');
        assert_eq!(cells[0].character, cells[2].character); // red == blue (both floored)
        assert_ne!(cells[0].character, cells[1].character); // red != green
        assert!(cells[1].character as u32 > cells[0].character as u32); // green > red/blue
    }

    #[test]
    fn test_pixels_to_grid_empty_buffer() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);
        let mut grid = CharGrid::new(10, 10);
        pixels_to_grid(&[], 0, 0, &mut grid, &caps, &glyph_renderer);
        for cell in grid.cells() {
            assert_eq!(cell.character, ' ');
        }
    }

    #[test]
    fn test_pixels_to_grid_single_pixel() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: false,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Xterm,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);
        let mut grid = CharGrid::new(1, 1);
        let pixels = vec![255u8, 255, 255, 255];
        pixels_to_grid(&pixels, 1, 1, &mut grid, &caps, &glyph_renderer);
        let cell = grid.get_mut(0, 0).unwrap();
        assert_ne!(cell.character, ' ');
        assert_eq!(
            cell.fg,
            Color::Rgb {
                r: 255,
                g: 255,
                b: 255
            }
        );
    }

    #[test]
    fn test_quantize_color_true_color_passthrough() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        assert_eq!(
            quantize_color(128, 64, 32, &caps),
            Color::Rgb {
                r: 128,
                g: 64,
                b: 32
            }
        );
    }

    #[test]
    fn test_quantize_color_256_fallback() {
        let caps = Capabilities {
            supports_true_color: false,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Xterm,
        };
        let color = quantize_color(200, 200, 200, &caps);
        match color {
            Color::AnsiValue(_) => {}
            _ => panic!("expected AnsiValue for 256-color fallback"),
        }
    }

    #[test]
    fn test_pixels_to_grid_row_major_equivalence() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);

        // Uniform red buffer: 6x4 render, 3x1 grid
        // Each grid cell gets the same uniform red input -> result must be pure red.
        let render_width = 6;
        let render_height = 4;
        let mut grid = CharGrid::new(3, 1);

        let n = (render_width * render_height) as usize;
        let mut pixels = vec![0u8; n * 4];
        for chunk in pixels.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&[255, 0, 0, 255]);
        }

        pixels_to_grid(
            &pixels,
            render_width,
            render_height,
            &mut grid,
            &caps,
            &glyph_renderer,
        );

        // All cells should be non-space (solid color blocks)
        for cell in grid.cells() {
            assert_ne!(cell.character, ' ', "cell should have content");
        }
        // Every cell must be pure red
        for cell in grid.cells() {
            assert_eq!(cell.fg, Color::Rgb { r: 255, g: 0, b: 0 });
        }
    }

    #[test]
    fn test_pixels_to_grid_short_buffer_returns_early() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);
        let mut grid = CharGrid::new(4, 4);
        pixels_to_grid(&[0u8, 1, 2, 3], 8, 8, &mut grid, &caps, &glyph_renderer);
        for cell in grid.cells() {
            assert_eq!(cell.character, ' ');
        }
    }

    #[test]
    fn test_pixels_to_grid_thin_line_full_intensity() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);

        // One active pixel per cell (a 1px bright red line on an 8x2 render over
        // an 8x1 grid) must render at the full floored intensity ('▃'), not dimmed.
        let render_width = 8;
        let render_height = 2;
        let mut grid = CharGrid::new(8, 1);

        let mut pixels = vec![0u8; (render_width * render_height * 4) as usize];
        for px in 0..render_width as usize {
            let idx = ((render_height as usize - 1) * render_width as usize + px) * 4;
            pixels[idx..idx + 4].copy_from_slice(&[255, 0, 0, 255]);
        }

        pixels_to_grid(
            &pixels,
            render_width,
            render_height,
            &mut grid,
            &caps,
            &glyph_renderer,
        );

        for cell in grid.cells() {
            assert_eq!(cell.character, '▃');
            assert_eq!(cell.fg, Color::Rgb { r: 255, g: 0, b: 0 });
        }
    }

    #[test]
    fn test_pixels_to_grid_rows_preserves_bottom_row_for_info_bar() {
        let caps = Capabilities {
            supports_true_color: true,
            supports_unicode: true,
            supports_braille: false,
            terminal_kind: crate::transport::capabilities::TerminalKind::Unknown,
        };
        let glyph_renderer = GlyphRenderer::new(&caps);

        // 4x4 render target with bright red pixels ONLY on the bottom pixel row.
        // Mapping into max_rows = 3 of a 4x4 grid must place the bottom render row
        // onto grid row 2 (visible above the info bar) and leave row 3 untouched.
        let mut grid = CharGrid::new(4, 4);
        let mut pixels = vec![0u8; 4 * 4 * 4];
        for px in 0..4usize {
            let idx = (3 * 4 + px) * 4;
            pixels[idx..idx + 4].copy_from_slice(&[255, 0, 0, 255]);
        }

        pixels_to_grid_rows(&pixels, 4, 4, &mut grid, 3, &caps, &glyph_renderer);

        for x in 0..4usize {
            assert_ne!(
                grid.cells()[2 * 4 + x].character,
                ' ',
                "bottom pixel row should map into row 2"
            );
            assert_eq!(
                grid.cells()[3 * 4 + x].character,
                ' ',
                "reserved bottom info-bar row must stay empty"
            );
        }
    }
}
