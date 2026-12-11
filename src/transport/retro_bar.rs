//! Demoscene copper raster deck for `t-viz --retro`.
//!
//! Layout (4 rows when terminal height >= 12):
//! - Row 0 (`▀` upper half-block): flush-top animated Neon Sunset copper raster bar
//! - Row 1 & Row 2: mirrored live audio VU wings, deep-violet twinkling starfield,
//!   and a 2-line centered metadata/preset deck
//! - Row 3 (`▄` lower half-block): flush-bottom counter-scrolling copper raster bar
//!
//! Text effect rotates every 60 seconds after the startup intro completes:
//! 0. Glowing centered Neon Sunset sheen (smooth marquee when overflowing)
//! 1. Accelerating right-to-left fly-in ("gather")
//! 2. Accelerating left-to-right fly-in
//! 3. Dual-side pincer fly-in meeting in the middle
//!
//! Palette: official p-viz Neon Sunset 5-color ramp
//! (`#f7f529`, `#f79729`, `#f746d0`, `#c400ff`, `#6721ff`).

use std::time::Duration;

use crossterm::style::Color;

use crate::audio::TrackMeta;
use crate::engine::state::{InfoBarMode, PresetRepeatMode, RepeatMode};
use crate::transport::grid::{CharCell, CharGrid};

/// Embedded single-pattern (Order 0 / Pattern 9) Amiga ProTracker Fairlight
/// cracktro intro sound (2.2 KB, 7.72s).
pub const FAIRLIGHT_INTRO_MOD: &[u8] = include_bytes!("../../assets/fairlight.mod");

/// Total duration (in seconds) of the startup greets sequence, timed directly
/// to the embedded Fairlight intro MOD (~7.72s).
pub const RETRO_GREETS_SECS: f32 = 7.72;

/// Duration (in seconds) that each of the 3 intro greets lines displays.
const GREETS_SEGMENT_SECS: f32 = RETRO_GREETS_SECS / 3.0;

/// Duration (in seconds) that the startup glitch shader runs in `--retro` mode:
/// stays active throughout the entire intro greets & Fairlight sound sequence.
pub const RETRO_INTRO_GLITCH_SECS: f32 = RETRO_GREETS_SECS;

/// Interval (in seconds) between automatic text-effect switches.
pub const RETRO_TEXT_MODE_SECS: f32 = 60.0;

const GREETS_SEGMENTS: &[&str] = &[
    "WELCOME TO T-VIZ -- RELEASED BY TEAM P-VIZ",
    "THANKS TO PROJECTM, MILKDROP, SHADERTOY, ISF, XMRS & SIDERA",
    "GREETS TO FAIRLIGHT, RED SECTOR AND THE ENTIRE DEMOSCENE",
];

/// Text animation mode cycling every 60s on the top inner metadata line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetroTextMode {
    /// Smooth Neon Sunset color-wave sheen (centered / marquee).
    GlowBanner,
    /// Accelerating right-to-left character fly-in.
    FlyInRightToLeft,
    /// Accelerating left-to-right character fly-in.
    FlyInLeftToRight,
    /// Accelerating dual-side pincer fly-in meeting in the middle.
    FlyInMeetMiddle,
}

impl RetroTextMode {
    /// Select the active text mode for a given `retro_time` (seconds since launch).
    pub fn for_time(retro_time: f32) -> Self {
        let elapsed = (retro_time - RETRO_GREETS_SECS).max(0.0);
        match ((elapsed / RETRO_TEXT_MODE_SECS).floor() as usize) % 4 {
            0 => Self::GlowBanner,
            1 => Self::FlyInRightToLeft,
            2 => Self::FlyInLeftToRight,
            _ => Self::FlyInMeetMiddle,
        }
    }
}

/// Compute how many bottom rows the retro bar reserves for a terminal of
/// height `grid_height`. Returns `0` when hidden so the visualizer gets 100%
/// of the terminal height.
pub fn retro_bar_height(grid_height: u32, info_mode: InfoBarMode) -> u32 {
    if info_mode == InfoBarMode::Hidden || grid_height <= 1 {
        return 0;
    }
    if grid_height >= 12 {
        4
    } else if grid_height >= 8 {
        3
    } else {
        1
    }
}

fn retro_preset_prefix(shader_type: &str) -> &'static str {
    match shader_type {
        "MilkDrop" => "MILKDROP: ",
        "ISF" => "ISF: ",
        "ShaderToy" => "SHADERTOY: ",
        "WGSL" => "WGSL: ",
        _ => "PRESET: ",
    }
}

/// Build the cycling metadata lines for the top inner row (Track / Artist / Album).
pub fn build_retro_meta_lines(
    filename: &str,
    track_meta: Option<&TrackMeta>,
    is_loopback: bool,
    is_mic: bool,
    is_demo: bool,
) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    if is_loopback {
        lines.push("AUDIO: LOOPBACK PASSTHROUGH".to_string());
    } else if is_mic {
        lines.push("AUDIO: MIC INPUT".to_string());
    } else if is_demo {
        lines.push("MODE: DEMO".to_string());
    } else if let Some(tm) = track_meta {
        if !tm.title.is_empty() {
            lines.push(format!("TRACK: {}", tm.title.to_uppercase()));
        }
        if !tm.artist.is_empty() {
            lines.push(format!("ARTIST: {}", tm.artist.to_uppercase()));
        }
        if !tm.album.is_empty() {
            lines.push(format!("ALBUM: {}", tm.album.to_uppercase()));
        }
    }
    if lines.is_empty() {
        let stem = std::path::Path::new(filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(filename);
        lines.push(format!("TRACK: {}", stem.to_uppercase()));
    }
    lines
}

/// Build the second inner row:
/// `<SHADER_TYPE>: <NAME>[ S][ R]  *  [play][ S][ ( )/(1)] MM:SS/MM:SS`
#[allow(clippy::too_many_arguments)]
pub fn build_retro_status_line(
    preset_name: &str,
    preset_type: &str,
    preset_shuffle: bool,
    preset_repeat: PresetRepeatMode,
    play_state: &str,
    audio_shuffle: bool,
    audio_repeat: RepeatMode,
    elapsed: Duration,
    total: Option<Duration>,
    is_loopback: bool,
    is_mic: bool,
    is_demo: bool,
) -> String {
    let prefix = retro_preset_prefix(preset_type);
    let mut preset_part = format!("{}{}", prefix, preset_name.to_uppercase());
    if preset_shuffle {
        preset_part.push_str(" S");
    }
    if preset_repeat == PresetRepeatMode::Off {
        preset_part.push_str(" R");
    }

    if is_loopback || is_mic || is_demo {
        return preset_part;
    }

    let mut audio_ind = String::new();
    if audio_shuffle {
        audio_ind.push_str(" S");
    }
    match audio_repeat {
        RepeatMode::RepeatAll => audio_ind.push_str(" ( )"),
        RepeatMode::RepeatOne => audio_ind.push_str(" (1)"),
        RepeatMode::Off => {}
    }

    let el = format_mmss(elapsed);
    let tot = total
        .map(format_mmss)
        .unwrap_or_else(|| "--:--".to_string());
    format!("{preset_part}  *  [{play_state}]{audio_ind} {el}/{tot}")
}

fn format_mmss(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// Official p-viz Neon Sunset 5-color palette:
/// `#f7f529` -> `#f79729` -> `#f746d0` -> `#c400ff` -> `#6721ff`
const NEON_SUNSET: [(f32, f32, f32); 5] = [
    (247.0, 245.0, 41.0), // #f7f529
    (247.0, 151.0, 41.0), // #f79729
    (247.0, 70.0, 208.0), // #f746d0
    (196.0, 0.0, 255.0),  // #c400ff
    (103.0, 33.0, 255.0), // #6721ff
];

/// Smoothly interpolate across the 5-stop Neon Sunset palette (ping-pong cycle).
fn copper_color(phase: f32) -> Color {
    let p = phase.rem_euclid(1.0) * 8.0;
    let t = if p <= 4.0 { p } else { 8.0 - p };
    let idx = (t.floor() as usize).min(3);
    let frac = t - idx as f32;
    let (r0, g0, b0) = NEON_SUNSET[idx];
    let (r1, g1, b1) = NEON_SUNSET[idx + 1];
    Color::Rgb {
        r: (r0 + (r1 - r0) * frac).round() as u8,
        g: (g0 + (g1 - g0) * frac).round() as u8,
        b: (b0 + (b1 - b0) * frac).round() as u8,
    }
}

fn draw_copper_row(
    grid: &mut CharGrid,
    row: u32,
    glyph: char,
    retro_time: f32,
    speed: f32,
    phase_offset: f32,
    bg: Color,
) {
    let gw = grid.width();
    for x in 0..gw {
        let phase = x as f32 * 0.014 + retro_time * speed + phase_offset;
        grid.set_cell(
            x,
            row,
            CharCell {
                character: glyph,
                fg: copper_color(phase),
                bg,
            },
        );
    }
}

/// Launch time (seconds from segment start) for character step `idx` in the
/// accelerating fly-in text modes. Starts at 1000ms for the first gap and
/// decays exponentially down to 35ms.
pub fn fly_in_launch_time(idx: usize) -> f32 {
    let mut t = 0.0f32;
    let mut gap = 1.0f32;
    for _ in 0..idx {
        t += gap;
        gap = (gap * 0.72).max(0.035);
    }
    t
}

/// Render the unified demoscene retro deck into the bottom `bar_height` rows of `grid`.
#[allow(clippy::too_many_arguments)]
pub fn render_retro_scroller(
    grid: &mut CharGrid,
    filename: &str,
    play_state: &str,
    elapsed: Duration,
    total: Option<Duration>,
    info_mode: InfoBarMode,
    track_meta: Option<&TrackMeta>,
    audio_shuffle: bool,
    audio_repeat: RepeatMode,
    preset_name: &str,
    preset_type: &str,
    preset_shuffle: bool,
    preset_repeat: PresetRepeatMode,
    is_loopback: bool,
    is_mic: bool,
    is_demo: bool,
    is_decrunching: bool,
    retro_time: f32,
    audio_levels: [f32; 4],
) {
    let gh = grid.height();
    let gw = grid.width();
    let bar_h = retro_bar_height(gh, info_mode);
    if bar_h == 0 || gw == 0 {
        return;
    }

    let top_row = gh - bar_h;
    let bg = Color::Rgb { r: 8, g: 8, b: 18 };

    // Clear the reserved strip.
    for y in top_row..gh {
        for x in 0..gw {
            grid.set_cell(
                x,
                y,
                CharCell {
                    character: ' ',
                    fg: Color::White,
                    bg,
                },
            );
        }
    }

    let is_intro = retro_time < RETRO_GREETS_SECS;

    // Compact 1-row fallback on tiny terminals.
    if bar_h < 3 {
        let line = if is_intro {
            let idx = ((retro_time / GREETS_SEGMENT_SECS).floor() as usize) % GREETS_SEGMENTS.len();
            GREETS_SEGMENTS[idx].to_string()
        } else if is_decrunching {
            ">>> DECRUNCHING... <<<".to_string()
        } else {
            build_retro_status_line(
                preset_name,
                preset_type,
                preset_shuffle,
                preset_repeat,
                play_state,
                audio_shuffle,
                audio_repeat,
                elapsed,
                total,
                is_loopback,
                is_mic,
                is_demo,
            )
        };
        draw_centered_glow_line(
            grid,
            top_row,
            0,
            gw as usize,
            &line,
            retro_time,
            0.0,
            is_decrunching && !is_intro,
            bg,
        );
        return;
    }

    // Flush-top (`▀`) and flush-bottom (`▄`) half-block copper raster bars give
    // symmetric 1/2-cell inner breathing room with zero dead margin at the bottom edge.
    let bass_boost = audio_levels[0].clamp(0.0, 1.5) * 0.08;
    draw_copper_row(grid, top_row, '▀', retro_time, -0.26, bass_boost, bg);
    draw_copper_row(grid, gh - 1, '▄', retro_time, 0.26, 0.5 + bass_boost, bg);

    let inner_top = top_row + 1;
    let inner_rows = bar_h.saturating_sub(2);
    if inner_rows == 0 {
        return;
    }

    // Subtle twinkling demoscene starfield in deep violet across inner rows.
    let star_color = Color::Rgb {
        r: 72,
        g: 42,
        b: 140,
    };
    let star_bright = Color::Rgb {
        r: 150,
        g: 95,
        b: 240,
    };
    for y in inner_top..(inner_top + inner_rows) {
        for x in 0..gw {
            let h =
                (x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263)).wrapping_mul(1274126177);
            if h % 29 == 0 {
                let twinkle = ((retro_time * 3.0 + (h & 255) as f32 * 0.1).sin() + 1.0) * 0.5;
                let (ch, fg) = if twinkle > 0.65 {
                    ('∙', star_bright)
                } else {
                    ('·', star_color)
                };
                grid.set_cell(
                    x,
                    y,
                    CharCell {
                        character: ch,
                        fg,
                        bg,
                    },
                );
            }
        }
    }

    // Mirrored live audio VU wings on left & right.
    let vu_w: u32 = if gw >= 52 {
        10
    } else if gw >= 36 {
        6
    } else {
        0
    };
    if vu_w > 0 {
        let levels = [
            (audio_levels[0] * 1.15).clamp(0.0, 1.0),
            ((audio_levels[1] + audio_levels[2]) * 0.75).clamp(0.0, 1.0),
        ];
        for r in 0..inner_rows.min(2) {
            let y = inner_top + r;
            let lvl = levels[r as usize];
            let filled = (lvl * vu_w as f32).round() as u32;
            for i in 0..vu_w {
                let frac = i as f32 / vu_w.max(1) as f32;
                let glyph = if i < filled {
                    '█'
                } else if i == filled && lvl > 0.05 {
                    '▓'
                } else {
                    '░'
                };
                let fg = if i < filled || (i == filled && lvl > 0.05) {
                    copper_color(frac * 0.5 + r as f32 * 0.15)
                } else {
                    Color::Rgb {
                        r: 36,
                        g: 24,
                        b: 64,
                    }
                };
                let lx = 1 + i;
                let rx = gw.saturating_sub(2 + i);
                if lx < gw {
                    grid.set_cell(
                        lx,
                        y,
                        CharCell {
                            character: glyph,
                            fg,
                            bg,
                        },
                    );
                }
                if rx < gw {
                    grid.set_cell(
                        rx,
                        y,
                        CharCell {
                            character: glyph,
                            fg,
                            bg,
                        },
                    );
                }
            }
        }
    }

    let stage_left = if vu_w > 0 { vu_w + 3 } else { 1 };
    let stage_right = gw.saturating_sub(if vu_w > 0 { vu_w + 3 } else { 1 });
    let stage_w = stage_right.saturating_sub(stage_left) as usize;
    if stage_w < 6 {
        return;
    }

    // Intro sequence: greets on Row 1 + pulsing DECRUNCHING on Row 2 while glitch runs.
    if is_intro {
        let g_idx = ((retro_time / GREETS_SEGMENT_SECS).floor() as usize) % GREETS_SEGMENTS.len();
        draw_centered_glow_line(
            grid,
            inner_top,
            stage_left,
            stage_w,
            GREETS_SEGMENTS[g_idx],
            retro_time,
            0.0,
            false,
            bg,
        );
        if inner_rows >= 2 {
            draw_centered_glow_line(
                grid,
                inner_top + 1,
                stage_left,
                stage_w,
                ">>> DECRUNCHING... <<<",
                retro_time,
                0.35,
                true,
                bg,
            );
        }
        return;
    }

    // Mid-session beat glitch-cut decrunching banner.
    if is_decrunching {
        draw_centered_glow_line(
            grid,
            inner_top,
            stage_left,
            stage_w,
            ">>> DECRUNCHING... <<<",
            retro_time,
            0.0,
            true,
            bg,
        );
        if inner_rows >= 2 {
            draw_centered_glow_line(
                grid,
                inner_top + 1,
                stage_left,
                stage_w,
                "LOADING NEXT EFFECT...",
                retro_time,
                0.35,
                true,
                bg,
            );
        }
        return;
    }

    // Regular playback: Row 1 rotates text effects every 60 seconds;
    // Row 2 displays shader-typed preset + indicators + transport + clock.
    let meta_lines = build_retro_meta_lines(filename, track_meta, is_loopback, is_mic, is_demo);
    let text_mode = RetroTextMode::for_time(retro_time);
    let mode_elapsed = (retro_time - RETRO_GREETS_SECS).max(0.0) % RETRO_TEXT_MODE_SECS;

    match text_mode {
        RetroTextMode::GlowBanner => {
            let m_idx = ((mode_elapsed / 4.0).floor() as usize) % meta_lines.len();
            draw_centered_glow_line(
                grid,
                inner_top,
                stage_left,
                stage_w,
                &meta_lines[m_idx],
                retro_time,
                0.0,
                false,
                bg,
            );
        }
        RetroTextMode::FlyInRightToLeft
        | RetroTextMode::FlyInLeftToRight
        | RetroTextMode::FlyInMeetMiddle => {
            draw_fly_in_line(
                grid,
                inner_top,
                stage_left,
                stage_w,
                &meta_lines,
                text_mode,
                mode_elapsed,
                retro_time,
                bg,
            );
        }
    }

    if inner_rows >= 2 {
        let status_line = build_retro_status_line(
            preset_name,
            preset_type,
            preset_shuffle,
            preset_repeat,
            play_state,
            audio_shuffle,
            audio_repeat,
            elapsed,
            total,
            is_loopback,
            is_mic,
            is_demo,
        );
        draw_centered_glow_line(
            grid,
            inner_top + 1,
            stage_left,
            stage_w,
            &status_line,
            retro_time,
            0.35,
            false,
            bg,
        );
    }
}

/// Render an accelerating fly-in text effect inside `[stage_left .. stage_left + stage_w)`:
/// - `FlyInRightToLeft`: characters launch from right edge toward center
/// - `FlyInLeftToRight`: characters launch from left edge toward center
/// - `FlyInMeetMiddle`: left & right halves launch simultaneously from opposite edges and lock in the middle
#[allow(clippy::too_many_arguments)]
fn draw_fly_in_line(
    grid: &mut CharGrid,
    row: u32,
    stage_left: u32,
    stage_w: usize,
    segments: &[String],
    mode: RetroTextMode,
    mode_elapsed: f32,
    retro_time: f32,
    bg: Color,
) {
    if segments.is_empty() || stage_w == 0 {
        return;
    }

    const FLY_SPEED_CPS: f32 = 120.0;
    const HOLD_SECS: f32 = 3.0;
    let max_chars = stage_w;

    let step_count_for = |s: &str| -> usize {
        let chars: Vec<char> = s.chars().take(max_chars).collect();
        let non_space = chars.iter().filter(|c| !c.is_whitespace()).count();
        match mode {
            RetroTextMode::FlyInMeetMiddle => non_space.div_ceil(2),
            _ => non_space,
        }
    };

    let seg_durations: Vec<f32> = segments
        .iter()
        .map(|s| {
            let steps = step_count_for(s);
            let last_launch = fly_in_launch_time(steps.saturating_sub(1));
            let travel = (stage_w as f32 / FLY_SPEED_CPS).max(0.25);
            last_launch + travel + HOLD_SECS
        })
        .collect();
    let total_cycle: f32 = seg_durations.iter().sum::<f32>().max(1.0);
    let mut local_t = mode_elapsed.max(0.0) % total_cycle;

    let mut active_idx = 0usize;
    for (idx, &dur) in seg_durations.iter().enumerate() {
        if local_t < dur {
            active_idx = idx;
            break;
        }
        local_t -= dur;
    }

    let chars: Vec<char> = segments[active_idx].chars().take(max_chars).collect();
    let len = chars.len();
    let base_x = stage_left as usize + stage_w.saturating_sub(len) / 2;
    let left_edge = stage_left as f32;
    let right_edge = (stage_left as usize + stage_w.saturating_sub(1)) as f32;

    match mode {
        RetroTextMode::FlyInRightToLeft => {
            let mut order = 0usize;
            for (i, &ch) in chars.iter().enumerate() {
                if ch == ' ' {
                    continue;
                }
                let launch_t = fly_in_launch_time(order);
                order += 1;
                if local_t < launch_t {
                    continue;
                }
                let target_x = (base_x + i) as f32;
                let cur_x = (right_edge - (local_t - launch_t) * FLY_SPEED_CPS).max(target_x);
                let x = cur_x.round() as u32;
                if x >= stage_left && (x as usize) < stage_left as usize + stage_w {
                    let fg = copper_color(x as f32 * 0.015 + retro_time * 0.35);
                    grid.set_cell(
                        x,
                        row,
                        CharCell {
                            character: ch,
                            fg,
                            bg,
                        },
                    );
                }
            }
        }
        RetroTextMode::FlyInLeftToRight => {
            // Launch rightmost characters first from the left edge so each letter
            // glides past into its slot cleanly without overtaking earlier letters.
            let mut order = 0usize;
            for i in (0..len).rev() {
                let ch = chars[i];
                if ch == ' ' {
                    continue;
                }
                let launch_t = fly_in_launch_time(order);
                order += 1;
                if local_t < launch_t {
                    continue;
                }
                let target_x = (base_x + i) as f32;
                let cur_x = (left_edge + (local_t - launch_t) * FLY_SPEED_CPS).min(target_x);
                let x = cur_x.round() as u32;
                if x >= stage_left && (x as usize) < stage_left as usize + stage_w {
                    let fg = copper_color(x as f32 * 0.015 + retro_time * 0.35);
                    grid.set_cell(
                        x,
                        row,
                        CharCell {
                            character: ch,
                            fg,
                            bg,
                        },
                    );
                }
            }
        }
        RetroTextMode::FlyInMeetMiddle => {
            // Left half enters from left edge (center-outward so inner letters lead),
            // right half enters from right edge (center-outward), locking together in the middle.
            let mid = len / 2;
            let left_indices: Vec<usize> = (0..mid).rev().filter(|&i| chars[i] != ' ').collect();
            let right_indices: Vec<usize> = (mid..len).filter(|&i| chars[i] != ' ').collect();
            let max_steps = left_indices.len().max(right_indices.len());
            for step in 0..max_steps {
                let launch_t = fly_in_launch_time(step);
                if local_t < launch_t {
                    continue;
                }
                let dist = (local_t - launch_t) * FLY_SPEED_CPS;
                if let Some(li) = left_indices.get(step).copied() {
                    let target_x = (base_x + li) as f32;
                    let cur_x = (left_edge + dist).min(target_x);
                    let x = cur_x.round() as u32;
                    if x >= stage_left && (x as usize) < stage_left as usize + stage_w {
                        let fg = copper_color(x as f32 * 0.015 + retro_time * 0.35);
                        grid.set_cell(
                            x,
                            row,
                            CharCell {
                                character: chars[li],
                                fg,
                                bg,
                            },
                        );
                    }
                }
                if let Some(ri) = right_indices.get(step).copied() {
                    let target_x = (base_x + ri) as f32;
                    let cur_x = (right_edge - dist).max(target_x);
                    let x = cur_x.round() as u32;
                    if x >= stage_left && (x as usize) < stage_left as usize + stage_w {
                        let fg = copper_color(x as f32 * 0.015 + retro_time * 0.35);
                        grid.set_cell(
                            x,
                            row,
                            CharCell {
                                character: chars[ri],
                                fg,
                                bg,
                            },
                        );
                    }
                }
            }
        }
        RetroTextMode::GlowBanner => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_glow_line(
    grid: &mut CharGrid,
    row: u32,
    stage_left: u32,
    stage_w: usize,
    text: &str,
    retro_time: f32,
    phase_offset: f32,
    is_decrunching: bool,
    bg: Color,
) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() || stage_w == 0 {
        return;
    }

    let (visible, draw_start): (Vec<char>, usize) = if chars.len() > stage_w {
        let padded: Vec<char> = format!("{text}   *   ").chars().collect();
        let offset = (retro_time.max(0.0) * 8.0).floor() as usize;
        let slice = (0..stage_w)
            .map(|i| padded[(i + offset) % padded.len()])
            .collect();
        (slice, stage_left as usize)
    } else {
        let slack = stage_w - chars.len();
        let base = stage_left as usize + slack / 2;
        (chars, base)
    };

    for (i, ch) in visible.into_iter().enumerate() {
        let x = (draw_start + i) as u32;
        if x >= grid.width() {
            break;
        }
        let fg = if is_decrunching {
            decrunch_fg(x, retro_time)
        } else {
            copper_color(x as f32 * 0.016 - retro_time * 0.25 + phase_offset)
        };
        grid.set_cell(
            x,
            row,
            CharCell {
                character: ch,
                fg,
                bg,
            },
        );
    }
}

fn decrunch_fg(x: u32, retro_time: f32) -> Color {
    if ((x as f32 * 0.25 + retro_time * 10.0).sin()) >= 0.0 {
        Color::Rgb {
            r: 247,
            g: 70,
            b: 208,
        }
    } else {
        Color::Rgb {
            r: 247,
            g: 245,
            b: 41,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retro_bar_height_scales_with_terminal_and_hides() {
        assert_eq!(retro_bar_height(40, InfoBarMode::Hidden), 0);
        assert_eq!(retro_bar_height(40, InfoBarMode::Minimal), 4);
        assert_eq!(retro_bar_height(10, InfoBarMode::Minimal), 3);
        assert_eq!(retro_bar_height(6, InfoBarMode::Minimal), 1);
        assert_eq!(retro_bar_height(1, InfoBarMode::Minimal), 0);
    }

    #[test]
    fn intro_glitch_matches_full_greets_duration() {
        assert!((RETRO_INTRO_GLITCH_SECS - RETRO_GREETS_SECS).abs() < 1e-5);
    }

    #[test]
    fn text_mode_rotates_every_60_seconds() {
        let base = RETRO_GREETS_SECS + 1.0;
        assert_eq!(RetroTextMode::for_time(base), RetroTextMode::GlowBanner);
        assert_eq!(
            RetroTextMode::for_time(base + 60.0),
            RetroTextMode::FlyInRightToLeft
        );
        assert_eq!(
            RetroTextMode::for_time(base + 120.0),
            RetroTextMode::FlyInLeftToRight
        );
        assert_eq!(
            RetroTextMode::for_time(base + 180.0),
            RetroTextMode::FlyInMeetMiddle
        );
        assert_eq!(
            RetroTextMode::for_time(base + 240.0),
            RetroTextMode::GlowBanner
        );
    }

    #[test]
    fn fly_in_delays_start_at_1000ms_and_decrease() {
        let t0 = fly_in_launch_time(0);
        let t1 = fly_in_launch_time(1);
        let t2 = fly_in_launch_time(2);
        let t3 = fly_in_launch_time(3);
        assert!((t0 - 0.0).abs() < 1e-6);
        assert!(((t1 - t0) - 1.0).abs() < 1e-5);
        assert!(t2 - t1 < t1 - t0);
        assert!(t3 - t2 < t2 - t1);
    }

    #[test]
    fn status_line_uses_shader_type_prefix_and_indicators() {
        let line = build_retro_status_line(
            "Geiss - Swirl",
            "MilkDrop",
            true,
            PresetRepeatMode::Off,
            ">",
            true,
            RepeatMode::RepeatAll,
            Duration::from_secs(75),
            Some(Duration::from_secs(240)),
            false,
            false,
            false,
        );
        assert_eq!(
            line,
            "MILKDROP: GEISS - SWIRL S R  *  [>] S ( ) 01:15/04:00"
        );

        let builtin = build_retro_status_line(
            "Equaliser Bars",
            "Preset",
            false,
            PresetRepeatMode::Sequential,
            "||",
            false,
            RepeatMode::RepeatOne,
            Duration::from_secs(5),
            None,
            false,
            false,
            false,
        );
        assert_eq!(builtin, "PRESET: EQUALISER BARS  *  [||] (1) 00:05/--:--");
    }

    #[test]
    fn render_retro_deck_draws_aligned_copper_bars_and_intro_decrunch() {
        let mut grid = CharGrid::new(90, 24);
        // During intro: top bar is flush-top `▀`, bottom bar is flush-bottom `▄`,
        // row 2 shows DECRUNCHING instead of preset name.
        render_retro_scroller(
            &mut grid,
            "tune.sid",
            ">",
            Duration::from_secs(1),
            Some(Duration::from_secs(90)),
            InfoBarMode::Minimal,
            None,
            false,
            RepeatMode::Off,
            "Milk Preset",
            "MilkDrop",
            false,
            PresetRepeatMode::Sequential,
            false,
            false,
            false,
            false,
            2.0,
            [0.8, 0.5, 0.4, 0.7],
        );
        assert_eq!(grid.get_mut(10, 20).unwrap().character, '▀');
        assert_eq!(grid.get_mut(10, 23).unwrap().character, '▄');
        let row2: String = (0..90)
            .map(|x| grid.get_mut(x, 22).unwrap().character)
            .collect();
        assert!(row2.contains("DECRUNCHING"), "intro row 2: {row2}");
        assert!(
            !row2.contains("MILK PRESET"),
            "must hide pending preset during intro"
        );

        // Exercise all 4 post-intro text modes cleanly.
        for offset in [5.0f32, 65.0, 125.0, 185.0] {
            render_retro_scroller(
                &mut grid,
                "tune.sid",
                ">",
                Duration::from_secs(30),
                Some(Duration::from_secs(90)),
                InfoBarMode::Minimal,
                None,
                true,
                RepeatMode::RepeatAll,
                "Plasma",
                "ShaderToy",
                true,
                PresetRepeatMode::Off,
                false,
                false,
                false,
                false,
                RETRO_GREETS_SECS + offset,
                [0.6, 0.4, 0.3, 0.5],
            );
            let row2: String = (0..90)
                .map(|x| grid.get_mut(x, 22).unwrap().character)
                .collect();
            assert!(
                row2.contains("SHADERTOY: PLASMA S R"),
                "row 2 at +{offset}s: {row2}"
            );
            assert!(
                row2.contains("[>] S ( )"),
                "audio indicators at +{offset}s: {row2}"
            );
        }
    }
}
