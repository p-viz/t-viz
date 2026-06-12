use crossterm::style::Color;

use crate::transport::capabilities::Capabilities;
use crate::transport::glyphs::GlyphRenderer;
use crate::transport::grid::CharGrid;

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
/// Uses active-pixel-aware downsampling to preserve thin waveform lines at any
/// render scale. The intensity of each grid cell is computed as:
///
///   `effective_luminance × min(1.0, active_count / REFERENCE_PIXELS)`
///
/// where `effective_luminance` is the perceptual luminance of the active-pixel
/// average, with a floor applied to ensure dim-luminance colors (e.g. pure blue)
/// produce visible characters. The perceptual luminance restores the gradation
/// that max-channel intensity flattens (notably in the spectrogram).
pub fn pixels_to_grid(
    pixels: &[u8],
    render_width: u32,
    render_height: u32,
    grid: &mut CharGrid,
    caps: &Capabilities,
    glyph_renderer: &GlyphRenderer,
) {
    if pixels.is_empty() || render_width == 0 || render_height == 0 {
        return;
    }

    let gw = grid.width();
    let gh = grid.height();
    let reference_pixels = 2.0;

    for gy in 0..gh {
        let py_start = (gy * render_height / gh) as usize;
        let py_end = ((gy + 1) * render_height / gh) as usize;

        for gx in 0..gw {
            let px_start = (gx * render_width / gw) as usize;
            let px_end = ((gx + 1) * render_width / gw) as usize;

            let mut r_active_sum: u32 = 0;
            let mut g_active_sum: u32 = 0;
            let mut b_active_sum: u32 = 0;
            let mut active_count: u32 = 0;

            for py in py_start..py_end {
                for px in px_start..px_end {
                    let idx = (py * render_width as usize + px) * 4;
                    let r = pixels[idx] as u32;
                    let g = pixels[idx + 1] as u32;
                    let b = pixels[idx + 2] as u32;
                    let max_val = r.max(g).max(b);
                    if max_val > 20 {
                        r_active_sum += r;
                        g_active_sum += g;
                        b_active_sum += b;
                        active_count += 1;
                    }
                }
            }

            let (r, g, b, intensity) =
                if let Some(divisor) = std::num::NonZeroU32::new(active_count) {
                    let div = divisor.get();
                    let r_act = (r_active_sum / div) as f32;
                    let g_act = (g_active_sum / div) as f32;
                    let b_act = (b_active_sum / div) as f32;
                    let act_intensity = r_act.max(g_act).max(b_act);
                    let luminance = 0.299 * r_act + 0.587 * g_act + 0.114 * b_act;

                    let coverage = (active_count as f32 / reference_pixels).min(1.0);
                    // Use luminance for character density to restore perceptual gradation.
                    // Apply a floor so dim-luminance colors (e.g. pure blue) remain visible.
                    let effective = if act_intensity > 20.0 && luminance < 96.0_f32 {
                        96.0_f32
                    } else {
                        luminance
                    };
                    let intensity = (effective * coverage) as u8;

                    (r_act as u8, g_act as u8, b_act as u8, intensity)
                } else {
                    (0, 0, 0, 0)
                };

            let character = glyph_renderer.char_for_luminance(intensity);

            if let Some(cell) = grid.get_mut(gx, gy) {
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
        // The render resolution is 3x2. Each cell has 1x2 pixels (so coverage = 2/2 = 100%).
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
}
