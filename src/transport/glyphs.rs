use crate::transport::capabilities::Capabilities;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GlyphSet {
    Ascii,
    BlockElements,
    Braille,
}

pub struct GlyphRenderer {
    pub glyph_set: GlyphSet,
}

impl GlyphRenderer {
    pub fn new(caps: &Capabilities) -> Self {
        let glyph_set = if caps.supports_braille {
            GlyphSet::Braille
        } else if caps.supports_unicode {
            GlyphSet::BlockElements
        } else {
            GlyphSet::Ascii
        };
        Self { glyph_set }
    }

    pub fn char_for_luminance(&self, luminance: u8) -> char {
        match self.glyph_set {
            GlyphSet::Ascii => {
                const GLYPHS: &[char] = &[' ', '.', ':', '-', '=', '+', '*', '#', '%', '@'];
                let idx = (luminance as usize) * (GLYPHS.len() - 1) / 255;
                GLYPHS[idx.min(GLYPHS.len() - 1)]
            }
            GlyphSet::BlockElements => {
                const BLOCKS: &[char] = &[
                    ' ', '\u{2581}', '\u{2582}', '\u{2583}', '\u{2584}', '\u{2585}', '\u{2586}',
                    '\u{2587}', '\u{2588}',
                ];
                let idx = (luminance as usize) * (BLOCKS.len() - 1) / 255;
                BLOCKS[idx.min(BLOCKS.len() - 1)]
            }
            GlyphSet::Braille => self.luminance_to_braille(luminance),
        }
    }

    fn luminance_to_braille(&self, luminance: u8) -> char {
        let scaled = luminance as u16;
        let mut pattern: u16 = 0;

        let thresholds: [u16; 8] = [
            scaled.wrapping_sub(0) / 32,
            scaled.wrapping_sub(32) / 32,
            scaled.wrapping_sub(64) / 32,
            scaled.wrapping_sub(96) / 32,
            scaled.wrapping_sub(128) / 32,
            scaled.wrapping_sub(160) / 32,
            scaled.wrapping_sub(192) / 32,
            scaled.wrapping_sub(224) / 32,
        ];

        let dot_positions: [(u16, u16); 8] = [
            (0, 0x01),
            (1, 0x02),
            (2, 0x04),
            (3, 0x08),
            (4, 0x10),
            (5, 0x20),
            (6, 0x40),
            (7, 0x80),
        ];

        for &(idx, bit) in &dot_positions {
            if thresholds[idx as usize] > 0 {
                pattern |= bit;
            }
        }

        char::from_u32(0x2800 + pattern as u32).unwrap_or('\u{2800}')
    }
}
