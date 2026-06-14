# Plan 011: Reduce heap allocations in info bar rendering

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/transport/info_bar.rs src/engine/frame.rs`

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

Every rendered frame triggers ~12 heap String allocations in the info bar path: `preset_cycling`, `active_preset_name`, `preset_section` (`frame.rs:611-640`), plus `elapsed_str`, `total_str`, `play_indicator`, `audio_indicators`, `preset_suffix`, `audio_suffix` (`info_bar.rs:76-308`). At 60fps, that's 600-900 alloc/dealloc cycles/sec for values that change once per second or never.

## Current state

- `src/engine/frame.rs:611-640` — builds preset section with multiple String allocations
- `src/transport/info_bar.rs:76-107` — `elapsed_str`, `total_str`, `play_indicator` via `format!`
- `src/transport/info_bar.rs:284-308` — `audio_suffix` via `format!`
- `src/transport/info_bar.rs:461-465` — `format_duration()` returns `String`

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/transport/info_bar.rs` — refactor to use `write!` into a shared buffer
- `src/engine/frame.rs` — pass pre-formatted strings where possible

**Out of scope**:
- The visual layout of the info bar
- Adding new info bar fields

## Steps

### Step 1: Cache the formatted duration string

`format_duration()` (`info_bar.rs:461-465`) is called twice per frame (elapsed + total). Cache both strings and only reformat when the second changes:

In the info bar struct or a local cache, store `last_elapsed_secs: u64` and `cached_elapsed_str: String`. Only call `format!` when `total_secs != last_elapsed_secs`.

**Verify**: `cargo check` → exit 0

### Step 2: Replace String allocations with write! into a shared buffer

For the preset section in `frame.rs:611-640`, instead of building intermediate Strings, write directly into a `Vec<u8>` or `String` buffer:

```rust
let mut preset_section = String::with_capacity(128);
use std::fmt::Write;
let _ = write!(&mut preset_section, "{}{} {}", 
    active_preset_name, preset_shuffle_str, preset_cycling);
```

This is already partially done — just needs the `String::new()` / `" R".to_string()` calls replaced with `write!`.

**Verify**: `cargo check` → exit 0

### Step 3: Eliminate guess_codec allocation

Replace `filename.to_lowercase()` in `guess_codec()` (`info_bar.rs:499`) with case-insensitive suffix checking:

```rust
fn guess_codec(filename: &str) -> &'static str {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".mp3") { "MP3" }
    else if lower.ends_with(".flac") { "FLAC" }
    // ...
}
```

`to_ascii_lowercase()` uses a stack buffer for ASCII chars (which filenames are).

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: info bar should display correctly with all info modes (minimal, standard, full)

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "to_lowercase\|to_string\|String::new\|format!" src/transport/info_bar.rs` — count reduced
- [ ] `plans/README.md` status row updated

## STOP conditions

- Info bar display breaks — the layout logic depends on exact string contents.
- The `write!` macro introduces fmt errors.

## Maintenance notes

- If new info bar fields are added, they should follow the same pattern of writing into a shared buffer.
