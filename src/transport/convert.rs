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

    for gy in 0..gh {
        let py_start = (gy * render_height / gh) as usize;
        let py_end = ((gy + 1) * render_height / gh) as usize;
        let block_h = (py_end - py_start).max(1);

        for gx in 0..gw {
            let px_start = (gx * render_width / gw) as usize;
            let px_end = ((gx + 1) * render_width / gw) as usize;
            let block_w = (px_end - px_start).max(1);

            let mut r_active_sum: u64 = 0;
            let mut g_active_sum: u64 = 0;
            let mut b_active_sum: u64 = 0;
            let mut active_count: u64 = 0;

            let mut r_total_sum: u64 = 0;
            let mut g_total_sum: u64 = 0;
            let mut b_total_sum: u64 = 0;

            for py in py_start..py_end {
                for px in px_start..px_end {
                    let idx = (py * render_width as usize + px) * 4;
                    if idx + 2 < pixels.len() {
                        let r_val = pixels[idx];
                        let g_val = pixels[idx + 1];
                        let b_val = pixels[idx + 2];
                        
                        r_total_sum += r_val as u64;
                        g_total_sum += g_val as u64;
                        b_total_sum += b_val as u64;

                        // Threshold to determine if a pixel is active (non-black)
                        if r_val > 5 || g_val > 5 || b_val > 5 {
                            r_active_sum += r_val as u64;
                            g_active_sum += g_val as u64;
                            b_active_sum += b_val as u64;
                            active_count += 1;
                        }
                    }
                }
            }

            let total_pixels = (block_w * block_h) as u64;
            
            // Calculate color of active pixels
            let (r, g, b) = if active_count > 0 {
                (
                    (r_active_sum / active_count) as u8,
                    (g_active_sum / active_count) as u8,
                    (b_active_sum / active_count) as u8,
                )
            } else {
                (0, 0, 0)
            };

            // Calculate overall average color for luminance
            let r_avg = (r_total_sum / total_pixels) as f32;
            let g_avg = (g_total_sum / total_pixels) as f32;
            let b_avg = (b_total_sum / total_pixels) as f32;
            let avg_luminance = 0.299 * r_avg + 0.587 * g_avg + 0.114 * b_avg;

            // If we have active pixels, we scale/boost the luminance so it is visible.
            let luminance = if active_count > 0 {
                let fill_factor = active_count as f32 / total_pixels as f32;
                let active_luminance = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
                
                // Boost luminance based on square root of fill factor
                let boosted = active_luminance * fill_factor.sqrt();
                // Clamp to a minimum visible threshold (32) if the active luminance itself is visible
                let min_visible = if active_luminance > 10.0 { 32.0 } else { 0.0 };
                boosted.max(min_visible).min(255.0) as u8
            } else {
                avg_luminance.min(255.0) as u8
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
