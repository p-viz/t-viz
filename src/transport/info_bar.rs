// Unicode block characters chosen for cross-terminal compatibility:
//   █ (U+2588 Full Block) — volume bar filled
//   ░ (U+2591 Light Shade) — volume bar empty
//   These render correctly in Windows Terminal, WezTerm, and Alacritty.

use std::time::Duration;

use crossterm::style::Color;

use crate::audio::{AudioFormat, TrackMeta};
use crate::engine::state::{InfoBarMode, PresetRepeatMode, RepeatMode};
use crate::transport::grid::{CharCell, CharGrid};

const VOL_BAR_WIDTH: usize = 10;

/// Format a 10-character volume bar using full blocks and light shades.
pub fn format_volume_bar(volume: f32) -> String {
    let filled =
        ((volume.clamp(0.0, 1.0) * VOL_BAR_WIDTH as f32).round() as usize).min(VOL_BAR_WIDTH);
    let mut bar = String::with_capacity(VOL_BAR_WIDTH);
    for i in 0..VOL_BAR_WIDTH {
        bar.push(if i < filled { '█' } else { '░' });
    }
    bar
}

#[allow(clippy::too_many_arguments)]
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
    preset_repeat: PresetRepeatMode,
    preset_shuffle: bool,
    preset_name: &str,
    scroll_frame: u64,
    preset_type: &str,
    skipped_count: u32,
    skipped_message_frames: u32,
    hot_reload_error: Option<&str>,
    preset_skipped_reason: Option<&str>,
    is_loopback: bool,
    is_mic: bool,
    is_demo: bool,
    demo_message_frames: u32,
    demo_message_text: Option<&str>,
) {
    let gh = grid.height();
    let gw = grid.width() as usize;
    if gh == 0 {
        return;
    }

    if info_mode == InfoBarMode::Hidden {
        return;
    }

    let info_row = if gh == 1 { 0 } else { gh - 1 };

    let min_text_width = 12usize;
    if gw < min_text_width {
        let short_name: String = filename.chars().take(gw.saturating_sub(1)).collect();
        for (x, ch) in short_name.chars().enumerate() {
            grid.set_cell(
                x as u32,
                info_row,
                CharCell {
                    character: ch,
                    fg: Color::White,
                    bg: Color::Black,
                },
            );
        }
        return;
    }

    // Section layout: preset in left 30%, ` │ ` separator, audio in right remaining
    let preset_section_width = gw * 30 / 100;
    let separator_col = preset_section_width;
    let audio_start_col = separator_col + 2;

    let mut elapsed_str = String::with_capacity(5);
    format_duration(elapsed, &mut elapsed_str);
    let mut total_str = String::with_capacity(5);
    if let Some(d) = total {
        format_duration(d, &mut total_str);
    } else {
        total_str.push_str("--:--");
    }

    let play_indicator = format!("[{}]", play_state);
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

    // Build preset suffix (shuffle/repeat indicators)
    let preset_suffix = {
        let mut s = String::with_capacity(4);
        if preset_shuffle {
            s.push_str(" S");
        }
        match preset_repeat {
            PresetRepeatMode::Off => s.push_str(" R"),
            PresetRepeatMode::Sequential => {}
            PresetRepeatMode::Shuffle => {}
        }
        s
    };

    // Check for special messages that replace normal preset section
    let is_special_message = hot_reload_error.is_some()
        || preset_skipped_reason.is_some()
        || (skipped_count > 0 && skipped_message_frames > 0);

    clear_grid_row(grid, info_row);

    // --- Preset Section: "Preset: " left, suffix right, scrolling middle ---
    if is_special_message {
        let msg = if let Some(err) = hot_reload_error {
            format!("[HOT-RELOAD ERROR] {}", err)
        } else if let Some(reason) = preset_skipped_reason {
            format!("preset skipped: {}", reason)
        } else {
            format!(
                "{} incompatible presets, please see shader-errors.log",
                skipped_count
            )
        };
        for (x, ch) in msg.chars().enumerate() {
            if x >= preset_section_width {
                break;
            }
            grid.set_cell(
                x as u32,
                info_row,
                CharCell {
                    character: ch,
                    fg: Color::White,
                    bg: Color::Black,
                },
            );
        }
    } else if !preset_name.is_empty() || !preset_suffix.is_empty() {
        let preset_prefix = preset_prefix(preset_type);
        let prefix_end = preset_prefix.len();

        // Suffix right-aligned: ends at separator_col - 2 (leaving 1 blank before separator)
        let suffix_len = preset_suffix.len();
        let suffix_start = separator_col.saturating_sub(1 + suffix_len);

        // Middle fills space between prefix and suffix
        let middle_max = suffix_start.saturating_sub(prefix_end).max(1);
        let mut scroll_buf = String::with_capacity(256);
        scroll_text(preset_name, middle_max, scroll_frame, &mut scroll_buf);

        // Write prefix (left)
        for (i, ch) in preset_prefix.chars().enumerate() {
            grid.set_cell(
                i as u32,
                info_row,
                CharCell {
                    character: ch,
                    fg: Color::White,
                    bg: Color::Black,
                },
            );
        }
        // Write middle (scrolling)
        for (i, ch) in scroll_buf.chars().enumerate() {
            let x = prefix_end + i;
            if x >= suffix_start {
                break;
            }
            grid.set_cell(
                x as u32,
                info_row,
                CharCell {
                    character: ch,
                    fg: Color::White,
                    bg: Color::Black,
                },
            );
        }
        // Write suffix (right)
        for (i, ch) in preset_suffix.chars().enumerate() {
            let x = suffix_start + i;
            if x >= separator_col {
                break;
            }
            grid.set_cell(
                x as u32,
                info_row,
                CharCell {
                    character: ch,
                    fg: Color::White,
                    bg: Color::Black,
                },
            );
        }
    }

    // Draw preset/audio separator with 1 blank space padding on each side
    if separator_col < gw {
        grid.set_cell(
            separator_col as u32,
            info_row,
            CharCell {
                character: '│',
                fg: Color::Grey,
                bg: Color::Black,
            },
        );
    }
    // Blank space before separator
    if separator_col > 0 {
        grid.set_cell(
            (separator_col - 1) as u32,
            info_row,
            CharCell {
                character: ' ',
                fg: Color::Grey,
                bg: Color::Black,
            },
        );
    }
    // Blank space after separator
    let space_after = separator_col + 1;
    if space_after < gw {
        grid.set_cell(
            space_after as u32,
            info_row,
            CharCell {
                character: ' ',
                fg: Color::Grey,
                bg: Color::Black,
            },
        );
    }

    let mut audio_prefix = String::from("Audio: ");
    let mut audio_suffix;

    let demo_message = if is_demo && demo_message_frames > 0 {
        Some(
            demo_message_text
                .unwrap_or("Loopback unavailable — no system audio detected, running in demo mode"),
        )
    } else {
        None
    };

    macro_rules! audio_scroll_middle {
        ($buf:expr) => {{
            let labeled_fields: Vec<(&str, &str)> = if let Some(tm) = track_meta {
                let mut f = Vec::new();
                if !tm.title.is_empty() {
                    f.push(("Track: ", tm.title.as_str()));
                }
                if !tm.album.is_empty() {
                    f.push(("Album: ", tm.album.as_str()));
                }
                if !tm.artist.is_empty() {
                    f.push(("Artist: ", tm.artist.as_str()));
                }
                f
            } else {
                Vec::new()
            };

            let fallback = std::path::Path::new(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("No metadata");

            let (active_prefix, text) = if labeled_fields.is_empty() {
                ("Audio: ", fallback)
            } else {
                let idx = ((scroll_frame / 180u64) % labeled_fields.len() as u64) as usize;
                labeled_fields[idx]
            };
            audio_prefix.clear();
            audio_prefix.push_str(active_prefix);
            let prefix_end = audio_start_col + audio_prefix.len();
            let suffix_start = gw.saturating_sub(audio_suffix.chars().count());
            let middle_max = suffix_start.saturating_sub(prefix_end).max(1);
            scroll_text(text, middle_max, scroll_frame, $buf)
        }};
    }

    if is_loopback || is_mic {
        audio_suffix = format!(" {}  PASSTHROUGH", play_indicator);
    } else if total.is_some() {
        audio_suffix = format!(
            " {}{}  {} / {}",
            play_indicator, audio_indicators, elapsed_str, total_str
        );
    } else {
        audio_suffix = format!(
            " {}{}  {} / --:--",
            play_indicator, audio_indicators, elapsed_str
        );
    }

    if is_demo && !is_loopback && demo_message_frames == 0 {
        audio_suffix = format!(" {}  TIME-BASED", play_indicator);
    }

    // Codec, sample rate, and channel readout on main bar's far right — matching g-viz.
    // Appended before suffix sizing so middle truncation accounts for the extra suffix.
    if !is_loopback
        && !is_mic
        && !is_demo
        && let Some(fmt) = format_info
    {
        let codec = if fmt.codec_name == "Audio" {
            guess_codec(filename)
        } else {
            &fmt.codec_name
        };
        let channels = format_channels(fmt.channels);
        let codec_part = format!("  {}  |  {} Hz  |  {} ", codec, fmt.sample_rate, channels);
        audio_suffix.push_str(&codec_part);
    }

    let suffix_len = audio_suffix.chars().count();
    let suffix_start_col = gw.saturating_sub(suffix_len);
    let mut scroll_buf = String::with_capacity(256);
    audio_scroll_middle!(&mut scroll_buf);
    let prefix_end = audio_start_col + audio_prefix.len();

    if let Some(msg) = demo_message {
        scroll_buf.clear();
        scroll_buf.push_str(msg);
    }

    // Write audio prefix (left)
    for (i, ch) in audio_prefix.chars().enumerate() {
        grid.set_cell(
            (audio_start_col + i) as u32,
            info_row,
            CharCell {
                character: ch,
                fg: Color::White,
                bg: Color::Black,
            },
        );
    }
    // Write audio middle (scrolling)
    for (i, ch) in scroll_buf.chars().enumerate() {
        let x = prefix_end + i;
        if x >= suffix_start_col {
            break;
        }
        grid.set_cell(
            x as u32,
            info_row,
            CharCell {
                character: ch,
                fg: Color::White,
                bg: Color::Black,
            },
        );
    }
    // Write audio suffix (right)
    for (i, ch) in audio_suffix.chars().enumerate() {
        let x = suffix_start_col + i;
        if x >= gw {
            break;
        }
        grid.set_cell(
            x as u32,
            info_row,
            CharCell {
                character: ch,
                fg: Color::White,
                bg: Color::Black,
            },
        );
    }
}

fn clear_grid_row(grid: &mut CharGrid, row: u32) {
    let gw = grid.width() as usize;
    for x in 0..gw {
        grid.set_cell(
            x as u32,
            row,
            CharCell {
                character: ' ',
                fg: Color::White,
                bg: Color::Black,
            },
        );
    }
}

fn format_duration(d: Duration, buf: &mut String) {
    let total_secs = d.as_secs();
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    use std::fmt::Write;
    let _ = write!(buf, "{:02}:{:02}", mins, secs);
}

fn scroll_text(text: &str, max_len: usize, scroll_frame: u64, buf: &mut String) {
    buf.clear();
    if max_len < 4 {
        buf.extend(text.chars().take(max_len.max(1)));
        return;
    }
    let char_count = text.chars().count();
    if char_count <= max_len {
        buf.push_str(text);
        return;
    }

    let pause_frames = 120u64;
    let scroll_speed = 3u64;
    let scroll_distance = (char_count - max_len) as u64;
    let scroll_frames = scroll_distance * scroll_speed;
    let cycle_frames = pause_frames + scroll_frames + pause_frames;
    let phase = scroll_frame % cycle_frames;

    let offset = if phase < pause_frames {
        0
    } else if phase < pause_frames + scroll_frames {
        (phase - pause_frames) / scroll_speed
    } else {
        0
    };

    let start = offset as usize;
    let end = start + max_len;
    let start_byte = text.char_indices().nth(start).map(|(i, _)| i).unwrap_or(0);
    let end_byte = text
        .char_indices()
        .nth(end)
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    buf.push_str(&text[start_byte..end_byte]);
}

fn format_channels(channels: u16) -> &'static str {
    match channels {
        1 => "Mono",
        2 => "Stereo",
        6 => "5.1",
        8 => "7.1",
        _ => "Channels",
    }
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
    } else if lower.ends_with(".mod") {
        "MOD"
    } else if lower.ends_with(".xm") {
        "XM"
    } else if lower.ends_with(".s3m") {
        "S3M"
    } else if lower.ends_with(".it") {
        "IT"
    } else if lower.ends_with(".sid") {
        "SID"
    } else {
        "Audio"
    }
}

/// Prefix matching the active shader type: `"ISF: "`, `"MilkDrop: "`,
/// `"ShaderToy: "`, `"WGSL: "`, or fallback `"Preset: "`.
pub fn preset_prefix(shader_type: &str) -> &'static str {
    match shader_type {
        "ISF" => "ISF: ",
        "MilkDrop" => "MilkDrop: ",
        "ShaderToy" => "ShaderToy: ",
        "WGSL" => "WGSL: ",
        _ => "Preset: ",
    }
}

const HELP_ROWS: &[(&str, &str)] = &[
    ("Space / p", "Play / Pause"),
    ("n / b", "Next / Previous Track"),
    ("[ / ]", "Seek -5s / +5s (non-SID)"),
    ("- / =", "Volume Down / Up"),
    ("m", "Mute / Unmute"),
    ("s / r", "Audio Shuffle / Repeat"),
    ("{ / }", "Previous / Next Preset"),
    ("S / R", "Preset Shuffle / Lock"),
    ("i", "Toggle Info Bar"),
    ("f", "Cycle FFT Sensitivity"),
    ("h / ?", "Toggle Help (Esc to close)"),
    ("q / Ctrl-C", "Quit"),
];

/// Render a centered modal keyboard-controls help overlay on top of `grid`.
pub fn render_help_overlay(grid: &mut CharGrid) {
    let gw = grid.width() as usize;
    let gh = grid.height() as usize;
    if gw < 24 || gh < 6 {
        return;
    }

    let box_w = 46usize.min(gw);
    let box_h = (HELP_ROWS.len() + 4).min(gh);
    let left = (gw - box_w) / 2;
    let top = (gh - box_h) / 2;

    // Neon Sunset 5-color default palette:
    // #f7f529 (title), #f79729 (descriptions), #f746d0 (keys),
    // #c400ff (footer hint), #6721ff (border)
    let bg = Color::Rgb {
        r: 16,
        g: 14,
        b: 24,
    };
    let border_fg = Color::Rgb {
        r: 103,
        g: 33,
        b: 255,
    };
    let title_fg = Color::Rgb {
        r: 247,
        g: 245,
        b: 41,
    };
    let key_fg = Color::Rgb {
        r: 247,
        g: 70,
        b: 208,
    };
    let desc_fg = Color::Rgb {
        r: 247,
        g: 151,
        b: 41,
    };
    let footer_fg = Color::Rgb {
        r: 196,
        g: 0,
        b: 255,
    };

    let put = |grid: &mut CharGrid, x: usize, y: usize, ch: char, fg: Color| {
        if x < gw && y < gh {
            grid.set_cell(
                x as u32,
                y as u32,
                CharCell {
                    character: ch,
                    fg,
                    bg,
                },
            );
        }
    };

    // Fill background and draw border
    for dy in 0..box_h {
        let y = top + dy;
        for dx in 0..box_w {
            let x = left + dx;
            let ch = if dy == 0 && dx == 0 {
                '┌'
            } else if dy == 0 && dx == box_w - 1 {
                '┐'
            } else if dy == box_h - 1 && dx == 0 {
                '└'
            } else if dy == box_h - 1 && dx == box_w - 1 {
                '┘'
            } else if dy == 0 || dy == box_h - 1 {
                '─'
            } else if dx == 0 || dx == box_w - 1 {
                '│'
            } else {
                ' '
            };
            let fg = if ch == ' ' { desc_fg } else { border_fg };
            put(grid, x, y, ch, fg);
        }
    }

    // Centered title on top border
    let title = " t-viz Controls ";
    if box_w > title.len() + 2 {
        let tx = left + (box_w - title.len()) / 2;
        for (i, ch) in title.chars().enumerate() {
            put(grid, tx + i, top, ch, title_fg);
        }
    }

    // Key/description rows
    let inner_max_x = left + box_w - 2;
    let key_col = left + 2;
    let desc_col = left + 15;
    let max_entries = box_h.saturating_sub(4);
    for (idx, (keys, desc)) in HELP_ROWS.iter().take(max_entries).enumerate() {
        let y = top + 2 + idx;
        for (i, ch) in keys.chars().enumerate() {
            if key_col + i >= desc_col.saturating_sub(1) || key_col + i > inner_max_x {
                break;
            }
            put(grid, key_col + i, y, ch, key_fg);
        }
        for (i, ch) in desc.chars().enumerate() {
            if desc_col + i > inner_max_x {
                break;
            }
            put(grid, desc_col + i, y, ch, desc_fg);
        }
    }

    // Footer hint on bottom border
    let footer = " Press h or Esc to close ";
    if box_w > footer.len() + 2 {
        let fx = left + (box_w - footer.len()) / 2;
        for (i, ch) in footer.chars().enumerate() {
            put(grid, fx + i, top + box_h - 1, ch, footer_fg);
        }
    }
}

/// Render a centered, g-viz-aligned transient Volume pop-up pill just above the
/// bottom info/retro bar (`bar_rows`).
pub fn render_volume_popup(grid: &mut CharGrid, volume: f32, bar_rows: u32) {
    let gw = grid.width() as usize;
    let gh = grid.height() as usize;
    let bar_h = bar_rows as usize;
    if gw < 28 || gh < bar_h + 5 {
        return;
    }

    let pct = (volume.clamp(0.0, 1.0) * 100.0).round() as u32;
    let bar_str = format_volume_bar(volume);
    let pct_str = if pct == 0 {
        "MUTE".to_string()
    } else {
        format!("{pct:>3}%")
    };
    let inner_len = " Volume: ".len() + VOL_BAR_WIDTH + 2 + pct_str.len() + 1;
    let box_w = (inner_len + 2).min(gw);
    let box_h = 3usize;
    let left = (gw - box_w) / 2;
    let top = gh.saturating_sub(bar_h + box_h + 1);

    let bg = Color::Rgb {
        r: 16,
        g: 14,
        b: 24,
    };
    let border_fg = Color::Rgb {
        r: 103,
        g: 33,
        b: 255,
    };
    let label_fg = Color::Rgb {
        r: 247,
        g: 151,
        b: 41,
    };
    let fill_fg = Color::Rgb {
        r: 247,
        g: 245,
        b: 41,
    };
    let empty_fg = Color::Rgb {
        r: 68,
        g: 52,
        b: 108,
    };
    let pct_fg = Color::Rgb {
        r: 247,
        g: 70,
        b: 208,
    };

    draw_popup_box(grid, left, top, box_w, box_h, bg, border_fg);

    let row = top + 1;
    let mut x = left + 2;
    let max_x = left + box_w - 2;
    for ch in "Volume: ".chars() {
        if x > max_x {
            break;
        }
        grid.set_cell(
            x as u32,
            row as u32,
            CharCell {
                character: ch,
                fg: label_fg,
                bg,
            },
        );
        x += 1;
    }
    for ch in bar_str.chars() {
        if x > max_x {
            break;
        }
        let fg = if ch == '█' { fill_fg } else { empty_fg };
        grid.set_cell(
            x as u32,
            row as u32,
            CharCell {
                character: ch,
                fg,
                bg,
            },
        );
        x += 1;
    }
    x += 2;
    for ch in pct_str.chars() {
        if x > max_x {
            break;
        }
        grid.set_cell(
            x as u32,
            row as u32,
            CharCell {
                character: ch,
                fg: pct_fg,
                bg,
            },
        );
        x += 1;
    }
}

/// Render a centered transient status pop-up pill (e.g. live FFT sensitivity)
/// just above the bottom info/retro bar (`bar_rows`).
pub fn render_status_popup(grid: &mut CharGrid, message: &str, bar_rows: u32) {
    let gw = grid.width() as usize;
    let gh = grid.height() as usize;
    let bar_h = bar_rows as usize;
    if gw < 24 || gh < bar_h + 5 || message.is_empty() {
        return;
    }

    let chars: Vec<char> = message.chars().collect();
    let box_w = (chars.len() + 4).min(gw);
    let box_h = 3usize;
    let left = (gw - box_w) / 2;
    let top = gh.saturating_sub(bar_h + box_h + 1);

    let bg = Color::Rgb {
        r: 16,
        g: 14,
        b: 24,
    };
    let border_fg = Color::Rgb {
        r: 103,
        g: 33,
        b: 255,
    };
    let text_fg = Color::Rgb {
        r: 247,
        g: 245,
        b: 41,
    };

    draw_popup_box(grid, left, top, box_w, box_h, bg, border_fg);

    let row = top + 1;
    let max_x = left + box_w - 2;
    for (i, ch) in chars.into_iter().enumerate() {
        let x = left + 2 + i;
        if x > max_x {
            break;
        }
        grid.set_cell(
            x as u32,
            row as u32,
            CharCell {
                character: ch,
                fg: text_fg,
                bg,
            },
        );
    }
}

fn draw_popup_box(
    grid: &mut CharGrid,
    left: usize,
    top: usize,
    box_w: usize,
    box_h: usize,
    bg: Color,
    border_fg: Color,
) {
    let gw = grid.width() as usize;
    let gh = grid.height() as usize;
    for dy in 0..box_h {
        let y = top + dy;
        if y >= gh {
            break;
        }
        for dx in 0..box_w {
            let x = left + dx;
            if x >= gw {
                break;
            }
            let ch = if dy == 0 && dx == 0 {
                '┌'
            } else if dy == 0 && dx == box_w - 1 {
                '┐'
            } else if dy == box_h - 1 && dx == 0 {
                '└'
            } else if dy == box_h - 1 && dx == box_w - 1 {
                '┘'
            } else if dy == 0 || dy == box_h - 1 {
                '─'
            } else if dx == 0 || dx == box_w - 1 {
                '│'
            } else {
                ' '
            };
            grid.set_cell(
                x as u32,
                y as u32,
                CharCell {
                    character: ch,
                    fg: border_fg,
                    bg,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_volume_bar() {
        assert_eq!(format_volume_bar(0.0), "░░░░░░░░░░");
        assert_eq!(format_volume_bar(0.5), "█████░░░░░");
        assert_eq!(format_volume_bar(1.0), "██████████");
        // Out-of-bounds clamping
        assert_eq!(format_volume_bar(-0.5), "░░░░░░░░░░");
        assert_eq!(format_volume_bar(1.5), "██████████");
    }

    #[test]
    fn test_render_info_bar_with_format_info() {
        let mut grid = CharGrid::new(120, 1);
        let format = AudioFormat {
            sample_rate: 44100,
            channels: 2,
            total_samples: 44100 * 120,
            codec_name: "FLAC".to_string(),
        };
        render_info_bar(
            &mut grid,
            "test.flac",
            ">",
            Duration::from_secs(30),
            Some(Duration::from_secs(120)),
            InfoBarMode::Minimal,
            Some(&format),
            None,
            false,
            RepeatMode::Off,
            PresetRepeatMode::Sequential,
            false,
            "My Preset",
            0,
            "ISF",
            0,
            0,
            None,
            None,
            false,
            false,
            false,
            0,
            None,
        );

        let row_text: String = grid.cells().iter().map(|c| c.character).collect();
        // Check that codec, sample rate, and channels with separators are rendered (g-viz parity)
        assert!(row_text.contains("FLAC  |  44100 Hz  |  Stereo"));
        // Volume bar is now in the pop-up HUD only, not the static info bar
        assert!(!row_text.contains("Vol:"));
        // Check that time without progress bar is rendered
        assert!(row_text.contains("00:30 / 02:00"));
    }

    #[test]
    fn test_render_info_bar_shows_mic_fallback_demo_message() {
        let mut grid = CharGrid::new(140, 1);
        render_info_bar(
            &mut grid,
            "Demo Mode",
            ">",
            Duration::ZERO,
            None,
            InfoBarMode::Minimal,
            None,
            None,
            false,
            RepeatMode::Off,
            PresetRepeatMode::Sequential,
            false,
            "Equaliser Bars",
            0,
            "Built-in",
            0,
            0,
            None,
            None,
            false,
            false,
            true,
            180,
            Some("No microphone / audio input device detected — running in demo mode"),
        );

        let row_text: String = grid.cells().iter().map(|c| c.character).collect();
        assert!(row_text.contains("No microphone / audio input device detected"));
        assert!(!row_text.contains("Loopback capture active"));
    }

    #[test]
    fn test_preset_prefix_mapping() {
        assert_eq!(preset_prefix("ISF"), "ISF: ");
        assert_eq!(preset_prefix("MilkDrop"), "MilkDrop: ");
        assert_eq!(preset_prefix("ShaderToy"), "ShaderToy: ");
        assert_eq!(preset_prefix("WGSL"), "WGSL: ");
        assert_eq!(preset_prefix("Preset"), "Preset: ");
        assert_eq!(preset_prefix(""), "Preset: ");
        assert_eq!(preset_prefix("Unknown"), "Preset: ");
    }

    #[test]
    fn test_scroll_text_truncates_long_text() {
        // "Hello World" is 11 chars, max_len 10 → truncated to 10 chars
        let mut buf = String::new();
        scroll_text("Hello World", 10, 0, &mut buf);
        assert_eq!(buf.len(), 10);
        // At frame 0 (pause phase), offset is 0, so we get first 10 chars
        assert_eq!(buf, "Hello Worl");
    }

    #[test]
    fn test_scroll_text_returns_full_when_short() {
        // "Short" is 5 chars, max_len 10 → full text fits
        let mut buf = String::new();
        scroll_text("Short", 10, 0, &mut buf);
        assert_eq!(buf, "Short");
    }

    #[test]
    fn test_scroll_text_marquee_timing() {
        // "VeryLongTextThatExceedsMax" is 26 chars, max_len 10
        // scroll_distance = 16, scroll_frames = 48, cycle = 120 + 48 + 120 = 288
        let text = "VeryLongTextThatExceedsMax";
        let max_len = 10;
        let mut buf = String::new();

        // Frame 0 — pause phase, offset 0 → first 10 chars
        scroll_text(text, max_len, 0, &mut buf);
        assert_eq!(buf, "VeryLongTe");

        // Frame 119 — still pause phase, offset 0
        scroll_text(text, max_len, 119, &mut buf);
        assert_eq!(buf, "VeryLongTe");

        // Frame 120 — first scroll frame, offset 0
        scroll_text(text, max_len, 120, &mut buf);
        assert_eq!(buf, "VeryLongTe");

        // Frame 123 — 1 char scrolled, offset 1
        scroll_text(text, max_len, 123, &mut buf);
        assert_eq!(buf, "eryLongTex");

        // Frame 287 (last frame of cycle - 1) — second pause phase, snaps back to start
        scroll_text(text, max_len, 287, &mut buf);
        assert_eq!(buf, "VeryLongTe");

        // Frame 288 = cycle → wraps to frame 0
        scroll_text(text, max_len, 288, &mut buf);
        assert_eq!(buf, "VeryLongTe");
    }
}
