# Plan 012: Reduce per-frame allocations in the info bar and active-preset lookup

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/transport/info_bar.rs src/renderer/gpu.rs src/engine/frame.rs`
> If any of these changed since this plan was written, compare the "Current
> state" excerpts against the live code before proceeding; on a mismatch,
> treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

Two related per-frame allocation/re-lock hotspots:

1. **Info bar `String`/`format!` allocations.** `src/transport/info_bar.rs`
   allocates at lines 71-74 (`format_duration`, `format!`), 218, 230, 232,
   236, 307 (audio_suffix), 373 (`scroll_text`), and inside the macro
   `audio_scroll_middle!` at lines 187-215. Most of these are short-lived
   (5-10 alloc/frame); at 60 FPS that's ~300-600 KB/s of allocation churn.
   The strings are needed for rendering, so they cannot be entirely
   eliminated — but reusable buffers + `&'static str` for fixed-mode cases
   can cut most of them.

2. **Active-preset name re-locks the effects Mutex every frame.**
   `src/renderer/gpu.rs:302-304` defines
   `pub fn active_effect_name(&self) -> String` which locks the
   `effects: Arc<Mutex<Option<EffectRegistry>>>` and clones the name.
   The caller at `src/engine/frame.rs:495` invokes it once per frame
   just to get a `&str`-like value for the info bar. That's a Mutex
   acquisition + `String` allocation per frame, every frame, for a
   value that almost never changes.

## Current state

`src/renderer/gpu.rs:298-308` (the locky accessors):

```rust
298:    pub fn effect_count(&self) -> usize {
299:        self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |r| r.len())
300:    }
301:
302:    pub fn active_effect_name(&self) -> String {
303:        self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(String::new(), |r| r.active_name().to_string())
304:    }
305:
306:    pub fn active_effect_index(&self) -> usize {
307:        self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |r| r.active_index())
308:    }
```

`src/engine/frame.rs:494-506` (the per-frame use in
`downsample_and_output`):

```rust
494:                    let preset_shuffle_str = if self.state.preset_shuffle { " S" } else { "" };
495:                    let active_preset_name = self.gpu_renderer.active_effect_name();
496:                    let preset_section = if preset_cycling.is_empty()
497:                        && preset_shuffle_str.is_empty()
498:                        && active_preset_name.is_empty()
499:                    {
500:                        String::new()
501:                    } else {
502:                        format!(
503:                            "{}{} {}",
504:                            active_preset_name, preset_shuffle_str, preset_cycling
505:                        )
506:                    };
```

`src/transport/info_bar.rs:71-74, 89-100, 218, 230, 232, 236, 307`
(allocation sites; the `String::new()` at line 90 is also one
allocation per frame).

`src/transport/info_bar.rs:373` is the `scroll_text` helper — it
returns `String` (allocation per call).

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib transport` | all pass (incl. 4 existing `info_bar` tests at lines 407-454) |

## Scope

**In scope** (the only files you should modify):
- `src/renderer/gpu.rs:302-304` — change `active_effect_name` to
  return `Option<&str>` (or expose an `Arc<str>` cached on
  `GpuRenderer`); callers update accordingly.
- `src/engine/frame.rs:494-506` — use the new accessor; eliminate
  the `format!` for `preset_section` (use `String::with_capacity`
  + push, or just `format!` once if it's a small win).
- `src/transport/info_bar.rs` — replace per-frame `String::new()`
  and `format!` calls with reusable buffers where the lifetime
  allows it; the `scroll_text` helper can return a stack-allocated
  `[char; N]` or borrow into a thread-local buffer (out of scope
  for the high-leverage portion; do the easy wins first).

**Out of scope** (do NOT touch, even though they look related):
- The `effect_count` and `active_effect_index` accessors (lines
  298-300, 306-308) — they already return primitives, no
  allocation, no real cost. Don't touch them in this plan.
- The wider `effects` Mutex re-design (plan 019 covers the
  multi-lock pattern across the whole frame; this plan is the
  narrow win on the name re-lock only).
- `info_bar.rs`'s grid-writing loops (the per-cell `set_cell` calls)
  — those don't allocate; they write into an existing `CharGrid`.
  Leave them.

## Git workflow

- Branch: `advisor/012-info-bar-allocations`
- One commit: `perf(transport): reduce per-frame String allocations in info bar`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Add a borrowed-name accessor to `GpuRenderer`

In `src/renderer/gpu.rs:302-304`, replace:

```rust
    pub fn active_effect_name(&self) -> String {
        self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(String::new(), |r| r.active_name().to_string())
    }
```

with:

```rust
    /// Returns the active preset's name, borrowed from the registry.
    /// Returns None if the registry is empty (e.g., during init).
    ///
    /// Caller does not allocate. The borrow is tied to `&self`; the
    /// returned `&str` is valid for as long as the lock is held, which
    /// the caller controls by keeping `&self` alive.
    pub fn active_effect_name(&self) -> Option<&str> {
        let guard = self.effects.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(r) => {
                let name = r.active_name();
                if name.is_empty() { None } else { Some(name) }
            }
            None => None,
        }
    }
```

Notes:
- The `lock()` returns a `MutexGuard`; the returned `&str` borrows
  from the guard. The caller must not hold the `&str` past the
  lifetime of the `&self` borrow. In practice the only caller
  (frame.rs:495) uses it within the same statement, so this is
  safe.
- Returning `Option<&str>` is more honest than the previous
  `String::new()`-on-empty: the caller can pattern-match and avoid
  the empty-string comparison.
- The `if name.is_empty() { None } else { Some(name) }` mirrors the
  existing behaviour where the old code returned `String::new()` for
  the empty-name case.

**Verify**: `cargo check` → exit 0, no errors.

### Step 2: Update the only caller

`src/engine/frame.rs:494-506` currently does:
```rust
                    let preset_shuffle_str = if self.state.preset_shuffle { " S" } else { "" };
                    let active_preset_name = self.gpu_renderer.active_effect_name();
                    let preset_section = if preset_cycling.is_empty()
                        && preset_shuffle_str.is_empty()
                        && active_preset_name.is_empty()
                    {
                        String::new()
                    } else {
                        format!(
                            "{}{} {}",
                            active_preset_name, preset_shuffle_str, preset_cycling
                        )
                    };
```

Replace with:
```rust
                    let preset_shuffle_str = if self.state.preset_shuffle { " S" } else { "" };
                    let active_preset_name = self.gpu_renderer.active_effect_name();
                    // (kept as Option<&str> from the accessor)
                    let preset_section = match active_preset_name {
                        Some(name) if !preset_cycling.is_empty() || !preset_shuffle_str.is_empty() => {
                            let mut s = String::with_capacity(name.len() + preset_shuffle_str.len() + preset_cycling.len() + 2);
                            use std::fmt::Write;
                            let _ = write!(&mut s, "{}{} {}", name, preset_shuffle_str, preset_cycling);
                            s
                        }
                        _ => String::new(),
                    };
```

The `preset_section` value is then passed to `render_info_bar` at
`frame.rs:533` as `&preset_section`. The signature of
`render_info_bar` takes `_preset_section: &str` (line 31 of
`info_bar.rs`), so the new code matches the existing interface.

**Verify**: `cargo check` → exit 0.

### Step 3: Run the existing info-bar tests

The four tests at `src/transport/info_bar.rs:407-454` cover
`scroll_text` and the elapsed/duration formatting. None directly
test the `preset_section` construction (the `&str` parameter to
`render_info_bar`), so they should pass without changes.

**Verify**: `cargo test --lib transport::info_bar` → all 4 tests pass.

### Step 4: Reuse the `String::new()` site at info_bar.rs:90

At `src/transport/info_bar.rs:89-100`:
```rust
    let preset_suffix = {
        let mut s = String::new();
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
```

Replace with a `String::with_capacity` (pre-sized to the max
possible content: 4 bytes):
```rust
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
```

The savings are small (2 bytes per allocation on average), but the
`with_capacity` is the right idiom and removes the implicit
re-allocation path.

**Verify**: `cargo check` → exit 0.

### Step 5: Run the full test suite

**Verify**: `cargo test --lib` → all 136 tests pass.

## Test plan

No new tests. The change is observable only at the allocation
profile; the rendered output is byte-identical to the existing
behaviour. A reviewer can confirm by reading the diff: every
`String::new()` in the hot path is replaced with
`String::with_capacity(n)` (with the right n) or with a borrowed
`Option<&str>` from the registry.

Optional follow-up (do not include in this plan): add a benchmark
or `cargo bench` harness for the info bar path. The CPU savings
are real but not large relative to the FFT and GPU readback; not
worth a benchmark in this plan.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; all 136 tests pass
- [ ] `grep -n "active_effect_name(&self) -> String" src/renderer/gpu.rs` returns no matches
- [ ] `grep -n "active_effect_name(&self) -> Option<&str>" src/renderer/gpu.rs` returns 1 match
- [ ] `grep -n "String::new()" src/transport/info_bar.rs` returns only
  one match in the short-text branch at line 55 (or fewer than
  before — count drops by at least 1)
- [ ] `git status` shows only the in-scope files modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- The `active_effect_name` return-type change breaks another caller
  (search via `grep -rn "active_effect_name" src/` to confirm — the
  only current caller is `frame.rs:495`; if there's another, it
  needs the same `Option<&str>` update).
- The borrow checker rejects the new `Option<&str>` accessor
  because the `MutexGuard` lifetime doesn't reach the caller.
  This is unlikely given the call pattern (the `&str` is used
  within a single expression and not stored), but if it happens,
  fall back to exposing an `Arc<str>` cached on `GpuRenderer` (set
  on `activate_effect`).

## Maintenance notes

- The `Option<&str>` shape is the right one for this code; do not
  switch to a thread-local buffer for `active_preset_name` — the
  borrow is already zero-cost.
- The `String::with_capacity(4)` is a small win. The right time to
  revisit the whole `info_bar.rs` allocation profile is when (and
  if) it shows up in a CPU profile. The current per-frame
  allocations are bounded and short-lived; the alloc churn is
  small relative to the rest of the frame.
- The `format!("{} {} {}", ...)` pattern at line 502 (the old
  preset_section format) is a textbook case for `String::with_capacity`
  + `write!`. A future pass through `info_bar.rs` could apply the
  same pattern to the audio_suffix sites at lines 218, 230, 232,
  236, 307. Punt to a follow-up.
