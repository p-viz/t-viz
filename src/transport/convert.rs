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

            let mut r_total: u64 = 0;
            let mut g_total: u64 = 0;
            let mut b_total: u64 = 0;

            for py in py_start..py_end {
                for px in px_start..px_end {
                    let idx = (py * render_width as usize + px) * 4;
                    if idx + 2 < pixels.len() {
                        r_total += pixels[idx] as u64;
                        g_total += pixels[idx + 1] as u64;
                        b_total += pixels[idx + 2] as u64;
                    }
                }
            }

            let pixel_count = (block_w * block_h) as u64;
            let r = (r_total / pixel_count) as u8;
            let g = (g_total / pixel_count) as u8;
            let b = (b_total / pixel_count) as u8;

            let luminance = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) as u8;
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
