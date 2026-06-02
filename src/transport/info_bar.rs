// Unicode block characters chosen for cross-terminal compatibility:
//   █ (U+2588 Full Block) — progress bar filled
//   ░ (U+2591 Light Shade) — progress bar empty
//   These render correctly in Windows Terminal, WezTerm, and Alacritty.

use std::time::Duration;

use crossterm::style::Color;

use crate::audio::{AudioFormat, TrackMeta};
use crate::engine::state::{InfoBarMode, PresetRepeatMode, RepeatMode};
use crate::transport::grid::{CharCell, CharGrid};

const BAR_WIDTH: usize = 10;

pub fn render_info_bar(
    grid: &mut CharGrid,
    filename: &str,
    play_state: &str,
    elapsed: Duration,
    total: Option<Duration>,
    info_mode: InfoBarMode,
    format_info: Option<&AudioFormat>,
    track_meta: Option<&TrackMeta>,
    shuffle: bool,
    repeat: RepeatMode,
    _preset_repeat: PresetRepeatMode,
    _preset_shuffle: bool,
    _preset_name: &str,
    scroll_frame: u64,
    preset_section: &str,
    skipped_count: u32,
    skipped_message_frames: u32,
    hot_reload_error: Option<&str>,
    // D-05: preset skip reason surfaced in dev-mode
    preset_skipped_reason: Option<&str>,
) {
    let gh = grid.height();
    let gw = grid.width() as usize;
    if gh == 0 {
        return;
    }

    // Hidden: leave both rows untouched — visualizer content shows through
    if info_mode == InfoBarMode::Hidden {
        return;
    }

    // Determine rows: info at bottom, extended above it
    let info_row = if gh == 1 { 0 } else { gh - 1 };
    let extended_row = if gh >= 2 { Some(gh - 2) } else { None };

    // Minimum text width guard
    let min_text_width = 12usize;
    if gw < min_text_width {
        let short_name: String = filename.chars().take(gw.saturating_sub(1)).collect();
        for (x, ch) in short_name.chars().enumerate() {
            grid.set_cell(x as u32, info_row, CharCell {
                character: ch,
                fg: Color::White,
                bg: Color::Black,
            });
        }
        return;
    }

    // Build the info line (same for Minimal and Full)
    let elapsed_str = format_duration(elapsed);
    let total_str = total.map(format_duration).unwrap_or_else(|| "--:--".to_string());

    let play_indicator = format!("[{}]", play_state);
    // Audio indicators (track-level shuffle and repeat)
    let audio_indicators = {
        let mut s = String::new();
        if shuffle {
            s.push_str(" S");
        }
        match repeat {
            RepeatMode::RepeatAll => s.push_str(" ( )"),
            RepeatMode::RepeatOne => s.push_str(" (1)"),
            RepeatMode::Off => {}
        }
        s
    };

    // Preset section width: 35% of info bar starting from x=100
    let preset_section_width = gw.saturating_sub(100) / 100 * 35;

    // Determine preset section text: hot-reload error takes highest priority,
    // then preset skipped reason (dev-mode), then skipped message, then preset section
    let preset_section_text = if let Some(err) = hot_reload_error {
        format!("[HOT-RELOAD ERROR] {}", err)
    } else if let Some(reason) = preset_skipped_reason {
        // D-05: Surface preset skip reason in dev-mode
        format!("preset skipped: {}", reason)
    } else if skipped_count > 0 && skipped_message_frames > 0 {
        format!("{} incompatible presets, please see shader-errors.log", skipped_count)
    } else {
        preset_section.to_string()
    };

    let info_line = if let Some(total) = total {
        let progress = if total.as_secs_f64() > 0.0 {
            (elapsed.as_secs_f64() / total.as_secs_f64()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let filled = (progress * BAR_WIDTH as f64).round() as usize;
        let mut bar = String::with_capacity(BAR_WIDTH);
        for i in 0..BAR_WIDTH {
            bar.push(if i < filled { '█' } else { '░' });
        }
        let audio_section_width = gw.saturating_sub(preset_section_width);
        let max_name = audio_section_width.saturating_sub(
            play_indicator.len() + audio_indicators.len()
                + elapsed_str.len() + total_str.len() + bar.len() + 6
        );
        let display_name = {
            // Metadata cycling: collect non-empty fields and cycle through them.
            // Only title, album, or artist that are non-empty are included.
            // If none are available, falls back to filename stem (D-03).
            let fields: Vec<&str> = if let Some(tm) = track_meta {
                let mut f = Vec::new();
                if !tm.title.is_empty() { f.push(tm.title.as_str()); }
                if !tm.album.is_empty() { f.push(tm.album.as_str()); }
                if !tm.artist.is_empty() { f.push(tm.artist.as_str()); }
                f
            } else {
                Vec::new()
            };

            let fallback = std::path::Path::new(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("No metadata");

            let text = if fields.is_empty() {
                fallback
            } else {
                let field_index = ((scroll_frame / 180u64) % fields.len() as u64) as usize;
                &fields[field_index]
            };
            scroll_text(text, max_name, scroll_frame)
        };

        let audio_line = format!(
            " {} {}{}  {} / {}  {}",
            display_name, play_indicator, audio_indicators, elapsed_str, total_str, bar
        );

        if preset_section_text.is_empty() {
            audio_line
        } else {
            let padding_len = preset_section_width.saturating_sub(preset_section_text.len());
            let padding = " ".repeat(padding_len);
            format!("{}{}{}", audio_line, padding, preset_section_text)
        }
    } else {
        let audio_section_width = gw.saturating_sub(preset_section_width);
        let max_name = audio_section_width.saturating_sub(
            play_indicator.len() + audio_indicators.len()
                + elapsed_str.len() + 12
        );
        let display_name = {
            // Metadata cycling: collect non-empty fields and cycle through them.
            // Only title, album, or artist that are non-empty are included.
            // If none are available, falls back to filename stem (D-03).
            let fields: Vec<&str> = if let Some(tm) = track_meta {
                let mut f = Vec::new();
                if !tm.title.is_empty() { f.push(tm.title.as_str()); }
                if !tm.album.is_empty() { f.push(tm.album.as_str()); }
                if !tm.artist.is_empty() { f.push(tm.artist.as_str()); }
                f
            } else {
                Vec::new()
            };

            let fallback = std::path::Path::new(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("No metadata");

            let text = if fields.is_empty() {
                fallback
            } else {
                let field_index = ((scroll_frame / 180u64) % fields.len() as u64) as usize;
                &fields[field_index]
            };
            scroll_text(text, max_name, scroll_frame)
        };

        let audio_line = format!(
            " {} {}{}  {} / --:--",
            display_name, play_indicator, audio_indicators, elapsed_str
        );

        if preset_section_text.is_empty() {
            audio_line
        } else {
            let padding_len = preset_section_width.saturating_sub(preset_section_text.len());
            let padding = " ".repeat(padding_len);
            format!("{}{}{}", audio_line, padding, preset_section_text)
        }
    };

    // Write info row (always 1 row)
    clear_grid_row(grid, info_row);
    for (x, ch) in info_line.chars().enumerate() {
        if x >= gw { break; }
        grid.set_cell(x as u32, info_row, CharCell {
            character: ch,
            fg: Color::White,
            bg: Color::Black,
        });
    }

    // Extended metadata row (Full mode only — untouched in Minimal)
    if info_mode == InfoBarMode::Full {
        if let Some(er) = extended_row {
            clear_grid_row(grid, er);
        }
        if let Some(fmt) = format_info {
            let codec = guess_codec(filename);
            let channels_str = format_channels(fmt.channels);
            let meta = format!(
                " {}  |  {} Hz  |  {} ",
                codec, fmt.sample_rate, channels_str
            );
            if let Some(er) = extended_row {
                for (x, ch) in meta.chars().enumerate() {
                    if x >= gw { break; }
                    grid.set_cell(x as u32, er, CharCell {
                        character: ch,
                        fg: Color::White,
                        bg: Color::Black,
                    });
                }
            }
        }
    }
}

fn clear_grid_row(grid: &mut CharGrid, row: u32) {
    let gw = grid.width() as usize;
    for x in 0..gw {
        grid.set_cell(x as u32, row, CharCell {
            character: ' ',
            fg: Color::White,
            bg: Color::Black,
        });
    }
}

fn format_duration(d: Duration) -> String {
    let total_secs = d.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{:02}:{:02}", mins, secs)
}

fn scroll_text(text: &str, max_len: usize, scroll_frame: u64) -> String {
    if max_len < 4 {
        return text.chars().take(max_len.max(1)).collect();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_len {
        return text.to_string();
    }

    // Marquee scroll: pause at each end, scroll 1 char per 3 frames
    let pause_frames = 120u64;
    let scroll_speed = 3u64;
    let scroll_distance = (chars.len() - max_len) as u64;
    let scroll_frames = scroll_distance * scroll_speed;
    let cycle_frames = pause_frames + scroll_frames + pause_frames;
    let phase = scroll_frame % cycle_frames;

    let offset = if phase < pause_frames {
        0
    } else if phase < pause_frames + scroll_frames {
        (phase - pause_frames) / scroll_speed
    } else {
        scroll_distance
    };

    let start = offset as usize;
    let end = start + max_len;
    chars[start..end].iter().collect()
}

fn guess_codec(filename: &str) -> &'static str {
    let lower = filename.to_lowercase();
    if lower.ends_with(".mp3") {
        "MP3"
    } else if lower.ends_with(".flac") {
        "FLAC"
    } else if lower.ends_with(".wav") {
        "WAV"
    } else if lower.ends_with(".ogg") {
        "OGG"
    } else if lower.ends_with(".m4a") || lower.ends_with(".aac") {
        "AAC"
    } else {
        "Audio"
    }
}

fn format_channels(ch: u16) -> &'static str {
    match ch {
        1 => "Mono",
        2 => "Stereo",
        6 => "5.1",
        8 => "7.1",
        _ => "Channels",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scroll_text_truncates_long_text() {
        // "Hello World" is 11 chars, max_len 10 → truncated to 10 chars
        let result = scroll_text("Hello World", 10, 0);
        assert_eq!(result.len(), 10);
        // At frame 0 (pause phase), offset is 0, so we get first 10 chars
        assert_eq!(result, "Hello Worl");
    }

    #[test]
    fn test_scroll_text_returns_full_when_short() {
        // "Short" is 5 chars, max_len 10 → full text fits
        let result = scroll_text("Short", 10, 0);
        assert_eq!(result, "Short");
    }

    #[test]
    fn test_scroll_text_marquee_timing() {
        // "VeryLongTextThatExceedsMax" is 26 chars, max_len 10
        // scroll_distance = 16, scroll_frames = 48, cycle = 120 + 48 + 120 = 288
        let text = "VeryLongTextThatExceedsMax";
        let max_len = 10;

        // Frame 0 — pause phase, offset 0 → first 10 chars
        let r0 = scroll_text(text, max_len, 0);
        assert_eq!(r0, "VeryLongTe");

        // Frame 119 — still pause phase, offset 0
        let r119 = scroll_text(text, max_len, 119);
        assert_eq!(r119, "VeryLongTe");

        // Frame 120 — first scroll frame, offset 0
        let r120 = scroll_text(text, max_len, 120);
        assert_eq!(r120, "VeryLongTe");

        // Frame 123 — 1 char scrolled, offset 1
        let r123 = scroll_text(text, max_len, 123);
        assert_eq!(r123, "eryLongTex");

        // Frame 287 (last frame = cycle - 1) — second pause, offset = scroll_distance = 16
        let r287 = scroll_text(text, max_len, 287);
        assert_eq!(r287, "ExceedsMax");

        // Frame 288 = cycle → wraps to frame 0
        let r288 = scroll_text(text, max_len, 288);
        assert_eq!(r288, "VeryLongTe");
    }
}
