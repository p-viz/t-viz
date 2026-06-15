use std::io::{self, Write};
use std::time::{Duration, Instant};

use crossterm::QueueableCommand;
use crossterm::cursor::MoveTo;
use crossterm::style::{SetBackgroundColor, SetForegroundColor};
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

pub fn write_grid(
    grid: &CharGrid,
    previous: Option<&CharGrid>,
    stdout: &mut impl Write,
) -> io::Result<()> {
    let gw = grid.width() as usize;
    let gh = grid.height() as usize;

    stdout.queue(BeginSynchronizedUpdate)?;
    stdout.queue(MoveTo(0, 0))?;

    let mut active_fg = None;
    let mut active_bg = None;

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

        stdout.queue(MoveTo(0, y as u16))?;

        for x in 0..gw {
            let cell = &grid.cells()[row_offset + x];
            if Some(cell.fg) != active_fg {
                stdout.queue(SetForegroundColor(cell.fg))?;
                active_fg = Some(cell.fg);
            }
            if Some(cell.bg) != active_bg {
                stdout.queue(SetBackgroundColor(cell.bg))?;
                active_bg = Some(cell.bg);
            }
            write!(stdout, "{}", cell.character)?;
        }
    }

    stdout.queue(MoveTo(0, 0))?;
    stdout.queue(EndSynchronizedUpdate)?;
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
