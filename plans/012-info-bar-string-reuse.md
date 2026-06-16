# Plan 012: Reuse String buffers in info bar to reduce per-frame allocations

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/transport/info_bar.rs src/transport/mod.rs`
> If either file changed, verify the allocation-heavy patterns match the excerpts
> below; on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`render_info_bar()` at `src/transport/info_bar.rs` creates ~10+ new `String` allocations per frame at 60fps. Each of `elapsed_str`, `total_str`, `play_indicator`, `audio_indicators`, `preset_suffix`, `scroll_buf`, `bar`, `audio_suffix`, and second `scroll_buf` creates a heap allocation that is dropped at the end of the function. At 60fps, this allocator churn is measurable for a real-time visualization loop.

## Current state

`src/transport/info_bar.rs`, lines 77–88 and 298–320:

```rust
let mut elapsed_str = String::with_capacity(5);
format_duration(elapsed, &mut elapsed_str);
let mut total_str = String::with_capacity(5);
// ...
let play_indicator = format!("[{}]", play_state);        // new String
let audio_indicators = {
    let mut s = String::new();                            // new String
    // ...
    s
};
let preset_suffix = {                                     // new String
    let mut s = String::with_capacity(4);
    // ...
    s
};
// ...
let mut bar = String::with_capacity(BAR_WIDTH);           // new String
// ...
audio_suffix = format!(" ... ");                          // new String
// ...
let mut scroll_buf = String::with_capacity(256);          // new String
```

Also `src/transport/output.rs:75`:
```rust
let mut row_buf = String::with_capacity(gw * 16);         // new String per render
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/transport/info_bar.rs` — extract buffers into a reusable struct or closure state
- `src/transport/output.rs` — same for `row_buf` if it's created per-call
- `src/transport/mod.rs` or `src/transport/` module — may need a new struct to hold reusable buffers

**Out of scope**:
- Changing any rendering logic or visual output
- `String::with_capacity` → `format!` changes that don't reduce allocations
- Adding crates for string caching

## Git workflow

- Branch: `advisor/012-info-bar-string-reuse`
- Commit message style: `perf: reuse String buffers in info_bar and write_grid to reduce per-frame allocations`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Add a reusable buffer struct

Add a struct to hold pre-allocated buffers. The cleanest place is near the `render_info_bar` function or as a field on the `Transport` struct.

Option A: Thread-local static buffers
```rust
use std::cell::RefCell;
thread_local! {
    static INFO_BAR_BUFS: RefCell<InfoBarBuffers> = const { RefCell::new(InfoBarBuffers::new()) };
}
```

Option B: Pass a mutable `&mut InfoBarBuffers` parameter to `render_info_bar`.

For minimal invasiveness, use Option A (thread-local). The struct:

```rust
struct InfoBarBuffers {
    elapsed_str: String,
    total_str: String,
    bar: String,
    scroll_buf: String,
    audio_prefix: String,
    audio_suffix: String,
}

impl InfoBarBuffers {
    fn new() -> Self {
        Self {
            elapsed_str: String::with_capacity(8),
            total_str: String::with_capacity(8),
            bar: String::with_capacity(64),
            scroll_buf: String::with_capacity(256),
            audio_prefix: String::with_capacity(64),
            audio_suffix: String::with_capacity(128),
        }
    }
}
```

**Verify**: The struct compiles and is accessible from `render_info_bar`.

### Step 2: Replace allocations in `render_info_bar`

Replace each standalone `String::new()` / `String::with_capacity()` / `format!()` that produces a temp String with `clear()` + `write!()` / `push_str()` on the pre-allocated buffer.

For example:
```rust
// BEFORE:
let play_indicator = format!("[{}]", play_state);

// AFTER:
let mut bufs = INFO_BAR_BUFS.borrow_mut();
bufs.audio_suffix.clear();
write!(bufs.audio_suffix, "[{}]", play_state).unwrap();
let play_indicator = &bufs.audio_suffix;
```

For `scroll_buf` (used twice, lines 320 and 324):
```rust
// BEFORE:
let mut scroll_buf = String::with_capacity(256);
audio_scroll_middle!(&mut scroll_buf);
// ...
scroll_buf.clear();
scroll_buf.push_str(msg);

// AFTER:
bufs.scroll_buf.clear();
audio_scroll_middle!(&mut bufs.scroll_buf);
// ...
bufs.scroll_buf.clear();
bufs.scroll_buf.push_str(msg);
```

**Key insight**: The function signature doesn't need to change — the thread-local provides buffers. The caller doesn't need to know.

**Verify**: `grep "String::with_capacity\|String::new()\|format!(" src/transport/info_bar.rs` after changes shows fewer allocations.

### Step 3: Fix `write_grid` in `output.rs`

In `src/transport/output.rs:75`, the `row_buf` is created as a local variable per call. Move it to a thread-local static or make it a parameter:

```rust
thread_local! {
    static ROW_BUF: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::with_capacity(4096)) };
}
```

Then replace `let mut row_buf = String::with_capacity(gw * 16);` with:
```rust
let mut row_buf = ROW_BUF.borrow_mut();
row_buf.clear();
// Ensure capacity:
if row_buf.capacity() < gw * 16 {
    row_buf.reserve(gw * 16 - row_buf.capacity());
}
```

**Verify**: `grep "String::with_capacity\|row_buf" src/transport/output.rs` shows the new thread-local pattern.

### Step 4: Build and test

```
cargo check
cargo test
```
→ Both exit 0.

## Test plan

Run the full test suite to confirm no behavioral changes:
```
cargo test
```
→ All pass. The info bar tests should verify the output is unchanged.

## Done criteria

- [ ] The info bar no longer creates new `String` allocations on the hot path (check via `grep "String::new\|String::with_capacity" src/transport/info_bar.rs` — only the initial buffers remain)
- [ ] `write_grid` in `output.rs` reuses a persistent `row_buf` instead of creating one per call
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `src/transport/` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The allocation-heavy patterns in `info_bar.rs` don't match the excerpts above
- Any visual output changes as a result of the refactor (check by comparing test output)
- Thread-local `RefCell` causes a borrow panic (double-borrow in the same function)

## Maintenance notes

The thread-local approach is the least invasive change. If `render_info_bar` is ever called from multiple threads (it shouldn't be — single-threaded main loop), the `RefCell` will panic. At that point, a `Mutex` wrapper would be needed instead. The total memory saved is ~3KB per frame — at 60fps this saves ~180KB/s of allocation churn.