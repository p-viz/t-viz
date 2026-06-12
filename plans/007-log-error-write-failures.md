# Plan 007: Log and surface failures of `write_error_entry` (shader-errors.log writes)

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/shaders/error_log.rs`
> If `src/shaders/error_log.rs` changed since this plan was written, compare
> the "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`write_error_entry` at `src/shaders/error_log.rs:7-22` returns
`std::io::Result<()>`, but every call site discards the result with
`let _ = write_error_entry(...)`:

| Call site | File:line |
|---|---|
| App preset-load loop | `src/engine/app.rs:295` |
| App hot-reload error entry | `src/engine/app.rs:318` |
| GpuRenderer presets update | `src/renderer/gpu.rs:404` |
| GpuRenderer presets update (other) | `src/renderer/gpu.rs:483` |
| GpuRenderer presets update (other) | `src/renderer/gpu.rs:558` |
| EffectRegistry prefetch | `src/vis/effect_registry.rs:295` |
| Hot-reload error logger | `src/shaders/hot_reload.rs:250` |

The log file is written to `current_exe().parent().join("shader-errors.log")`
— on a system-installed binary (e.g. `C:\Program Files\t-viz\`) this is
typically not user-writable. The user sees the on-screen "preset skipped"
count in the info bar increment, but the actual log write silently failed.
This is a real signal-loss bug. Additionally, `entry_line` at line 25-27
formats the message with `format!("{} -> {}", preset_name, reason)` —
neither the preset name nor the reason is sanitized for newlines, so a
shader whose name contains `\n` (rare but possible for ISF JSON presets
with multiline names) splits the log entry across multiple lines. See
plan 017 for the log-injection aspect (deferred to a follow-up).

## Current state

`src/shaders/error_log.rs:1-44`:

```rust
1: use std::fs;
2: use std::io::Write;
3:
4: /// Write a single error entry to shader-errors.log next to the binary.
5: /// Format: "preset_name -> reason"
6: /// Creates the file if it doesn't exist.
7: pub fn write_error_entry(preset_name: &str, reason: &str) -> std::io::Result<()> {
8:     let exe_dir = std::env::current_exe()
9:         .ok()
10:         .and_then(|p| p.parent().map(|p| p.to_path_buf()))
11:         .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "Cannot determine binary directory"))?;
12:
13:     let log_path = exe_dir.join("shader-errors.log");
14:     let entry = format!("{}\n", entry_line(preset_name, reason));
15:     fs::OpenOptions::new()
16:         .create(true)
17:         .append(true)
18:         .open(&log_path)?
19:         .write_all(entry.as_bytes())?;
20:
21:     Ok(())
22: }
23:
24: /// Format a single error entry line.
25: fn entry_line(preset_name: &str, reason: &str) -> String {
26:     format!("{} -> {}", preset_name, reason)
27: }
28:
29: /// Truncate the error log file next to the binary, creating it if it doesn't exist.
30: /// Call this at the start of each run to get a fresh log.
31: pub fn clear_error_log() -> std::io::Result<()> {
32:     ...
33: }
```

Call sites (one example, the others are identical pattern):

`src/engine/app.rs:294-296`:
```rust
294:        for (name, reason) in &skipped_presets {
295:            let _ = write_error_entry(name, reason);
296:        }
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass (incl. existing 4 in `error_log.rs:46-78`) |

## Scope

**In scope** (the only files you should modify):
- `src/shaders/error_log.rs` — add a small wrapper that calls
  `write_error_entry` and emits a `tracing::warn!` on failure.
- `src/engine/app.rs:295, 318` — switch from `let _ = write_error_entry(...)`
  to the wrapper.
- `src/renderer/gpu.rs:404, 483, 558` — same.
- `src/vis/effect_registry.rs:295` — same.
- `src/shaders/hot_reload.rs:250` — same.

**Out of scope** (do NOT touch, even though they look related):
- The `entry_line` newline-sanitization fix is plan 017's territory.
  Don't preempt it here; doing both in one plan would be confusing
  to review.
- The log file *location* (next to the binary) — that's a real
  question, but changing it would alter the user-visible contract
  and should be a separate decision. (Consider falling back to
  `std::env::temp_dir()` if the binary directory is not writable —
  but that's also plan 017's territory.)
- `clear_error_log`'s call sites — those also discard the result,
  but the equivalent fix is more invasive (it runs once at startup
  and a failure means we lose the entire prior log; the wrapper
  would be the same shape, but the user-impact is different).
  Treat as a follow-up; not in scope for this plan.

## Git workflow

- Branch: `advisor/007-log-error-write-failures`
- One commit: `fix(shaders): warn on write_error_entry failures`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Add the wrapper in `error_log.rs`

Add a new public function right after `write_error_entry` (after line
22). The wrapper does the same thing but logs on failure instead of
silently dropping the error:

```rust
/// Write a shader error entry; on failure, emit a tracing::warn so the
/// user gets a signal that shader-errors.log is unwritable (e.g. when
/// the binary directory is not user-writable).
///
/// This is the preferred call site for production code paths.
pub fn log_shader_error(preset_name: &str, reason: &str) {
    if let Err(e) = write_error_entry(preset_name, reason) {
        tracing::warn!(
            "Failed to write shader-errors.log entry for '{}': {}",
            preset_name,
            e
        );
    }
}
```

**Verify**: `cargo check` → exit 0.

### Step 2: Switch call sites to the wrapper

For each of the 7 call sites listed in the table above, replace
`let _ = write_error_entry(name, reason);` (or whatever the
specific args are) with `log_shader_error(name, reason);`.

`grep -n "let _ = write_error_entry" src/` will find all 7 sites
(unless the structure has drifted). If you find a call site that
uses a different discard pattern (e.g. `.ok();`), convert it too.

**Verify**:
- `grep -rn "let _ = write_error_entry\|.ok();.*write_error_entry" src/` returns no matches.
- `grep -rn "log_shader_error" src/` returns 7+ matches (1
  definition + 7 call sites, but if any of the call sites use the
  same argument names the grep may dedup — manually count).

### Step 3: Run all tests

The existing `error_log` tests at `src/shaders/error_log.rs:46-78`
test `write_error_entry` and `entry_line` directly. They should
still pass because the wrapper calls into the same function.

**Verify**: `cargo test --lib` → all 136+ tests pass.

## Test plan

Add one new test in `src/shaders/error_log.rs`'s `#[cfg(test)] mod tests`
block, after the existing four:

```rust
    #[test]
    fn test_log_shader_error_does_not_panic_on_failure() {
        // log_shader_error never panics even if the write fails.
        // We can't easily force a write failure without a custom exe
        // path, but calling it twice on a real binary directory must
        // not panic. (Existence of entry is implicit — clear_error_log
        // resets the file before the test suite runs, but order is
        // not guaranteed; this test asserts the function shape only.)
        log_shader_error("test.preset", "test reason");
        // No assertion on file contents (other tests may have run first);
        // the contract is "no panic".
    }
```

**Verify**: `cargo test --lib shaders::error_log` → all 5 tests pass
(4 existing + 1 new).

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; 137+ tests pass (136 + 1 new)
- [ ] `grep -n "let _ = write_error_entry" src/` returns no matches
- [ ] `grep -n "log_shader_error" src/shaders/error_log.rs` returns 1 (definition) + 1 (test) = 2
- [ ] `git status` shows only the in-scope files modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- A call site passes different argument names (e.g. a `&str`
  interpolation that doesn't trivially map to `(name, reason)`).
  The wrapper takes positional `(preset_name, reason)`; if the
  caller has a different shape (e.g. a single `String` it built
  upstream), pass it as the reason and use a derived name — don't
  invent a different signature.
- `clear_error_log`'s call site (e.g. `src/engine/app.rs:291`) also
  needs the same treatment — note it as a follow-up in the
  executor report; do not fix it under this plan.

## Maintenance notes

- The wrapper is a stopgap. The real fix is for `write_error_entry`
  to fall back to `std::env::temp_dir()` when the binary directory
  is not writable. Plan 017 may cover this in the same scope as the
  log-injection fix.
- The tracing warn message is at WARN level, which means the
  default `RUST_LOG=warn` user will see it in stderr. With the
  default `RUST_LOG=info`, the warn will appear once per failed
  write. That's appropriate: a user who can't write to the binary
  directory has a configuration problem and should know.
- If a future refactor makes `write_error_entry` infallible
  (e.g., it uses a memory buffer that gets flushed at shutdown),
  the wrapper can be deleted. Until then, it's a real call.
