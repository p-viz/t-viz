# Plan 017: Eliminate scroll_text heap allocations

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/transport/info_bar.rs`

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

`scroll_text()` (`info_bar.rs:468-496`) allocates a `Vec<char>` and a `String` on every call. It's called twice per info bar render (preset name + audio middle). At 60fps, that's ~240 alloc/dealloc cycles/sec for marquee text that changes position once every 3 frames.

## Current state

- `src/transport/info_bar.rs:472` — `let chars: Vec<char> = text.chars().collect();`
- `src/transport/info_bar.rs:495` — `chars[start..end].iter().collect()` — returns `String`
- `src/transport/info_bar.rs:470` — short-text path also allocates via `.collect()`

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/transport/info_bar.rs` — rewrite `scroll_text()` to avoid heap allocations

**Out of scope**:
- The info bar layout logic
- The marquee scroll algorithm

## Steps

### Step 1: Rewrite scroll_text to write directly into a pre-allocated buffer

Change `scroll_text()` to take a `&mut String` buffer parameter and write into it:

```rust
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
    // ... marquee logic using char_indices() instead of collecting to Vec
    let start_byte = text.char_indices()
        .nth(start)
        .map(|(i, _)| i)
        .unwrap_or(0);
    let end_byte = text.char_indices()
        .nth(end)
        .map(|(i, _)| i)
        .unwrap_or(text.len());
    buf.push_str(&text[start_byte..end_byte]);
}
```

**Verify**: `cargo check` → exit 0

### Step 2: Update callers to pass a reusable buffer

In `render_info_bar()`, create a single `String` buffer outside the scroll calls and reuse it:

```rust
let mut scroll_buf = String::with_capacity(256);
scroll_text(preset_name, max_len, scroll_frame, &mut scroll_buf);
// use &scroll_buf
scroll_text(audio_text, max_len, scroll_frame, &mut scroll_buf);
// use &scroll_buf
```

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: preset name should scroll correctly in the info bar

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "Vec<char>\|chars().collect\|\.collect()" src/transport/info_bar.rs` — reduced
- [ ] `plans/README.md` status row updated

## STOP conditions

- The scroll text is wrong — the byte indexing doesn't align with char boundaries. STOP and report.
- The marquee timing is off — the offset calculation is wrong.

## Maintenance notes

- The `char_indices()` approach is O(n) per call but only runs for texts that actually scroll (longer than max_len). For short texts, the early return avoids the work.
