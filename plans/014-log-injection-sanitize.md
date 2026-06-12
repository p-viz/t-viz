# Plan 014: Sanitize newlines in shader-errors.log to prevent log injection

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: 007 (log_shader_error wrapper)
- **Category**: security
- **Finding**: #17

## Why this matters

`entry_line` at `src/shaders/error_log.rs:25-27` formats the message with
`format!("{} -> {}", preset_name, reason)` — neither the preset name nor the
reason is sanitized for newlines. A shader whose name contains `\n` (rare but
possible for ISF JSON presets with multiline names) splits the log entry across
multiple lines, breaking the `preset -> reason` format. An attacker with write
access to the preset directory could poison the log with arbitrary content.

Additionally, the log file grows without bound — no rotation or size cap exists.

## Current state

`src/shaders/error_log.rs:25-27`:
```rust
fn entry_line(preset_name: &str, reason: &str) -> String {
    format!("{} -> {}", preset_name, reason)
}
```

## Scope

**In scope**:
- `src/shaders/error_log.rs` — sanitize newlines in `entry_line`, add size cap

**Out of scope**:
- Log file location (next to binary) — separate decision
- `clear_error_log` call sites — follow-up

## Steps

### Step 1: Sanitize newlines in `entry_line`

Replace the function to strip `\n` and `\r` from both inputs:

```rust
fn entry_line(preset_name: &str, reason: &str) -> String {
    let clean_name: String = preset_name.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    let clean_reason: String = reason.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    format!("{} -> {}", clean_name, clean_reason)
}
```

### Step 2: Add a size cap to `write_error_entry`

Before opening the file for append, check the file size. If it exceeds 1 MB,
truncate and start fresh. This prevents silent disk fill:

```rust
if log_path.exists() {
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() > 1_024_1024 {
            fs::OpenOptions::new().write(true).truncate(true).open(&log_path)?;
        }
    }
}
```

### Step 3: Add tests

Add tests to the existing `#[cfg(test)] mod tests` block:

```rust
#[test]
fn test_entry_line_strips_newlines() {
    let line = entry_line("shader\ninjected", "reason\ncrossed");
    assert_eq!(line, "shaderinjected -> reasoncrossed");
}

#[test]
fn test_entry_line_strips_carriage_returns() {
    let line = entry_line("shader\r", "reason\r\nnext");
    assert_eq!(line, "shader -> reasonnext");
}
```

### Step 4: Verify

- `cargo check` — exit 0
- `cargo test --lib shaders::error_log` — all tests pass (existing + new)
- `cargo test --lib` — all tests pass

## Done criteria

- `entry_line` strips `\n` and `\r` from inputs
- `write_error_entry` truncates log at 1 MB
- New tests pass
- plans/README.md row updated
