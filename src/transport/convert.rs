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
        return Color::AnsiValue(gray_idx.min(255));
    }

    let color_idx = 16 + (r_quant * 36) + (g_quant * 6) + b_quant;
    Color::AnsiValue(color_idx)
}

/// Downsamples the GPU render target pixels to the terminal character grid.
///
/// Uses active-pixel-aware downsampling to preserve thin waveform lines at any
/// render scale. The luminance of each grid cell is computed as:
///
///   `active_pixel_luminance × min(1.0, active_count / REFERENCE_PIXELS)`
///
/// where `REFERENCE_PIXELS = 2` matches the typical block area at scale=1
/// (1×2 pixels). Since the waveform geometry covers the same number of raster
/// pixels per cell regardless of render resolution, dividing by the constant
/// reference makes visual energy consistent across all scales.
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

            let mut r_active_sum: u64 = 0;
            let mut g_active_sum: u64 = 0;
            let mut b_active_sum: u64 = 0;
            let mut active_count: u64 = 0;

            for py in py_start..py_end {
                for px in px_start..px_end {
                    let idx = (py * render_width as usize + px) * 4;
                    if idx + 2 < pixels.len() {
                        let r = pixels[idx] as u64;
                        let g = pixels[idx + 1] as u64;
                        let b = pixels[idx + 2] as u64;
                        let lum = 299 * r + 587 * g + 114 * b;
                        if lum > 5000 {
                            r_active_sum += r;
                            g_active_sum += g;
                            b_active_sum += b;
                            active_count += 1;
                        }
                    }
                }
            }

            let (r, g, b, luminance) = if active_count > 0 {
                let r_act = (r_active_sum / active_count) as f32;
                let g_act = (g_active_sum / active_count) as f32;
                let b_act = (b_active_sum / active_count) as f32;
                let act_lum = 0.299 * r_act + 0.587 * g_act + 0.114 * b_act;

                let coverage = (active_count as f32 / reference_pixels).min(1.0);
                let luminance = (act_lum * coverage) as u8;

                (r_act as u8, g_act as u8, b_act as u8, luminance)
            } else {
                (0, 0, 0, 0)
            };

            let character = glyph_renderer.char_for_luminance(luminance);

            if let Some(cell) = grid.get_mut(gx, gy) {
                cell.character = character;
                cell.fg = quantize_color(r, g, b, caps);
                cell.bg = Color::Rgb {
                    r: 0,
                    g: 0,
                    b: 0,
                };
            }
        }
    }
}
