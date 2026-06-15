# Plan 005: Terminal Output Batching Optimization

## Problem
`write_grid()` in `src/transport/output.rs:20-73` writes each cell character individually to `stdout` via `write!(stdout, "{}", cell.character)`. With current batching (one `MoveTo` per changed row, color change per cell), this generates many small `write()` calls. On Linux terminals (especially via crossterm's `BeginSynchronizedUpdate`), each syscall has overhead that adds up across 4800 cells/row at 60fps.

The existing per-row diff optimization (lines 37-49) skips unchanged rows, but the per-cell output still issues individual `write!` calls.

## Solution
Buffer each row's output into a local `String` and flush entire rows at once, minimizing `write!` and `QueueableCommand` calls. Also batch consecutive cells with the same foreground/background color into a single ANSI escape.

## Files to Modify
- `src/transport/output.rs` — `write_grid()` function

## Current Code (output.rs:52-66)
```rust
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
```

## Implementation Steps

### 1. Batch row into pre-allocated String buffer
Use a `String` with known capacity to build each row's ANSI escape sequence, then write the entire row at once:

```rust
let mut row_buf = String::with_capacity(gw * 16); // Most rows: ~16 bytes per cell

for y in 0..gh {
    // diff check unchanged
    if row_unchanged { continue; }
    
    row_buf.clear();
    let mut active_fg = None;
    let mut active_bg = None;
    
    // Append cursor positioning
    use std::fmt::Write;
    write!(&mut row_buf, "\x1b[{}H\x1b[0m", y + 1)?; // Goto row y, reset attributes
    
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
```

### 2. Add helper functions for ANSI color sequences
Avoid `crossterm::QueueableCommand` overhead for color setting by writing raw ANSI codes directly:

```rust
fn write_term_fg(buf: &mut String, color: Color) {
    match color {
        Color::Rgb { r, g, b } => write!(buf, "\x1b[38;2;{};{};{}m", r, g, b),
        Color::AnsiValue(v) => write!(buf, "\x1b[38;5;{}m", v),
        Color::Red => buf.push_str("\x1b[31m"),
        Color::Green => buf.push_str("\x1b[32m"),
        Color::Blue => buf.push_str("\x1b[34m"),
        Color::White => buf.push_str("\x1b[37m"),
        Color::Black => buf.push_str("\x1b[30m"),
        Color::Grey => buf.push_str("\x1b[90m"),
        Color::DarkGrey => buf.push_str("\x1b[90m"),
        _ => write!(buf, "\x1b[38;2;{};{};{}m", 255, 255, 255),
    }
}

fn write_term_bg(buf: &mut String, color: Color) {
    match color {
        Color::Rgb { r, g, b } => write!(buf, "\x1b[48;2;{};{};{}m", r, g, b),
        Color::AnsiValue(v) => write!(buf, "\x1b[48;5;{}m", v),
        Color::Black => buf.push_str("\x1b[40m"),
        _ => buf.push_str("\x1b[40m"),
    }
}
```

### 3. Remove `BeginSynchronizedUpdate` / `EndSynchronizedUpdate` wrapping
On Linux, these crossterm APIs use bracketed paste mode sequences which can add latency. Since we now buffer entire rows, the synchronized update wrapper provides less benefit. Test with and without:

```rust
// Option A: Keep but move outside the loop (currently correct)
// Option B: Remove entirely and rely on raw row writes
// Default: Keep but add a cfg-gated removal on Linux
#[cfg(target_os = "linux")]
{
    // No Begin/EndSynchronizedUpdate — raw writes are sufficient
    stdout.queue(MoveTo(0, 0))?;
    // ... write buffered rows ...
    stdout.flush()?;
}

#[cfg(not(target_os = "linux"))]
{
    // Keep synchronized update for Windows terminal
    stdout.queue(BeginSynchronizedUpdate)?;
    stdout.queue(MoveTo(0, 0))?;
    // ... write buffered rows ...
    stdout.queue(EndSynchronizedUpdate)?;
    stdout.flush()?;
}
```

### 4. Benchmark with simple terminal timing
Add a trace-level log for output timing:
```rust
let start = std::time::Instant::now();
// ... write grid ...
let elapsed = start.elapsed();
tracing::trace!("write_grid took {:?}", elapsed);
```

## Acceptance Criteria
- [ ] Build passes: `cargo build --release`
- [ ] All existing tests pass: `cargo test -p t-viz transport::output::tests -- --nocapture`
- [ ] No visible difference in terminal output (same characters, colors, layout)
- [ ] Measurably fewer syscalls (check with `strace -c -e write`)
- [ ] Raw ANSI code helpers produce identical output to crossterm equivalents

## Repo Conventions to Follow
- Use `std::fmt::Write` (already in use at `src/engine/frame.rs:638`)
- Match existing `io::Result<()>` return type
- Use `tracing::trace!` for debug timing (matching existing logging patterns)

## Test Plan
Existing tests in `output.rs:75-99` verify `should_render`. Add one integration-style test that constructs a CharGrid, calls write_grid, and validates the output bytes match expected ANSI sequences.

## Maintenance Note
- If crossterm 0.30 changes `QueueableCommand` or `BeginSynchronizedUpdate`, re-evaluate the raw ANSI approach
- The terminal color ANSI codes for `Color::Rgb` require true-color support. The `pixels_to_grid` caller already checks `caps.supports_true_color` and quantizes if needed — so `write_term_fg` will only see `Color::Rgb` when true color is active, which is safe
- The helpers must handle all `crossterm::style::Color` variants used by the codebase: `Rgb`, `AnsiValue`, `Red`, `Green`, `Blue`, `White`, `Black`, `Grey`, `DarkGrey`
