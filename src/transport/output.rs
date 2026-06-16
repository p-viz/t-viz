use std::fmt::Write as FmtWrite;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use crossterm::QueueableCommand;
use crossterm::cursor::MoveTo;
use crossterm::style::Color;
use crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};

use crate::transport::grid::CharGrid;

pub fn should_render(last_render: &mut Instant, min_interval: Duration) -> bool {
    let now = Instant::now();
    if now.duration_since(*last_render) < min_interval {
        return false;
    }
    *last_render = now;
    true
}

fn write_term_fg(buf: &mut String, color: Color) {
    match color {
        Color::Rgb { r, g, b } => write!(buf, "\x1b[38;2;{};{};{}m", r, g, b).unwrap(),
        Color::AnsiValue(v) => write!(buf, "\x1b[38;5;{}m", v).unwrap(),
        Color::Reset => buf.push_str("\x1b[39m"),
        Color::Black => buf.push_str("\x1b[30m"),
        Color::DarkGrey | Color::Grey => buf.push_str("\x1b[90m"),
        Color::Red => buf.push_str("\x1b[31m"),
        Color::DarkRed => buf.push_str("\x1b[91m"),
        Color::Green => buf.push_str("\x1b[32m"),
        Color::DarkGreen => buf.push_str("\x1b[92m"),
        Color::Yellow => buf.push_str("\x1b[33m"),
        Color::DarkYellow => buf.push_str("\x1b[93m"),
        Color::Blue => buf.push_str("\x1b[34m"),
        Color::DarkBlue => buf.push_str("\x1b[94m"),
        Color::Magenta => buf.push_str("\x1b[35m"),
        Color::DarkMagenta => buf.push_str("\x1b[95m"),
        Color::Cyan => buf.push_str("\x1b[36m"),
        Color::DarkCyan => buf.push_str("\x1b[96m"),
        Color::White => buf.push_str("\x1b[37m"),
        _ => write!(buf, "\x1b[38;2;{};{};{}m", 255, 255, 255).unwrap(),
    }
}

fn write_term_bg(buf: &mut String, color: Color) {
    match color {
        Color::Rgb { r, g, b } => write!(buf, "\x1b[48;2;{};{};{}m", r, g, b).unwrap(),
        Color::AnsiValue(v) => write!(buf, "\x1b[48;5;{}m", v).unwrap(),
        Color::Reset => buf.push_str("\x1b[49m"),
        Color::Black => buf.push_str("\x1b[40m"),
        Color::DarkGrey | Color::Grey => buf.push_str("\x1b[100m"),
        Color::Red => buf.push_str("\x1b[41m"),
        Color::DarkRed => buf.push_str("\x1b[101m"),
        Color::Green => buf.push_str("\x1b[42m"),
        Color::DarkGreen => buf.push_str("\x1b[102m"),
        Color::Yellow => buf.push_str("\x1b[43m"),
        Color::DarkYellow => buf.push_str("\x1b[103m"),
        Color::Blue => buf.push_str("\x1b[44m"),
        Color::DarkBlue => buf.push_str("\x1b[104m"),
        Color::Magenta => buf.push_str("\x1b[45m"),
        Color::DarkMagenta => buf.push_str("\x1b[105m"),
        Color::Cyan => buf.push_str("\x1b[46m"),
        Color::DarkCyan => buf.push_str("\x1b[106m"),
        Color::White => buf.push_str("\x1b[47m"),
        _ => buf.push_str("\x1b[40m"),
    }
}

pub fn write_grid(
    grid: &CharGrid,
    previous: Option<&CharGrid>,
    stdout: &mut impl Write,
) -> io::Result<()> {
    let gw = grid.width() as usize;
    let gh = grid.height() as usize;
    let mut row_buf = String::with_capacity(gw * 16);

    #[cfg(target_os = "linux")]
    {
        stdout.queue(MoveTo(0, 0))?;
    }

    #[cfg(not(target_os = "linux"))]
    {
        stdout.queue(BeginSynchronizedUpdate)?;
        stdout.queue(MoveTo(0, 0))?;
    }

    for y in 0..gh {
        let row_offset = y * gw;

        if let Some(prev) = previous
            && prev.height() as usize > y
            && prev.width() as usize == gw
        {
            let prev_row = &prev.cells()[row_offset..row_offset + gw];
            let cur_row = &grid.cells()[row_offset..row_offset + gw];
            if prev_row
                .iter()
                .zip(cur_row.iter())
                .all(|(a, b)| a.character == b.character && a.fg == b.fg && a.bg == b.bg)
            {
                continue;
            }
        }

        row_buf.clear();
        write!(&mut row_buf, "\x1b[{}H\x1b[0m", y + 1).unwrap();

        let mut active_fg = None;
        let mut active_bg = None;

        for x in 0..gw {
            let cell = &grid.cells()[row_offset + x];

            if Some(cell.fg) != active_fg {
                write_term_fg(&mut row_buf, cell.fg);
                active_fg = Some(cell.fg);
            }
            if Some(cell.bg) != active_bg {
                write_term_bg(&mut row_buf, cell.bg);
                active_bg = Some(cell.bg);
            }
            row_buf.push(cell.character);
        }

        stdout.write_all(row_buf.as_bytes())?;
    }

    stdout.queue(MoveTo(0, 0))?;

    #[cfg(not(target_os = "linux"))]
    {
        stdout.queue(EndSynchronizedUpdate)?;
    }

    stdout.flush()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_render_first_call_always_renders() {
        let mut last = Instant::now() - Duration::from_secs(1);
        assert!(should_render(&mut last, Duration::from_millis(16)));
    }

    #[test]
    fn should_render_skips_too_soon() {
        let mut last = Instant::now() - Duration::from_secs(1);
        assert!(should_render(&mut last, Duration::from_millis(1000)));
        assert!(!should_render(&mut last, Duration::from_millis(1000)));
    }

    #[test]
    fn should_render_zero_interval_always_renders() {
        let mut last = Instant::now() - Duration::from_secs(1);
        assert!(should_render(&mut last, Duration::ZERO));
        assert!(should_render(&mut last, Duration::ZERO));
        assert!(should_render(&mut last, Duration::ZERO));
    }
}
