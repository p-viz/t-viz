# Plan 010: Cache active preset name and eliminate per-frame effects lock

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/renderer/gpu.rs src/engine/frame.rs src/engine/app.rs`

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14
- **Done at**: 2026-06-14

## Why this matters

`active_effect_name()` (`gpu.rs:307-313`) locks the `effects` Mutex and allocates a `String` via `.to_string()` every rendered frame. This is called from `downsample_and_output()` at `frame.rs:621`. The preset name only changes on preset switches — caching it eliminates 120 Mutex acquisitions/sec and 120 String allocations/sec.

## Current state

- `src/renderer/gpu.rs:307-313` — `active_effect_name()` locks Mutex, allocates String
- `src/engine/frame.rs:621` — called every rendered frame
- `src/engine/app.rs:380-395` — `activate_and_cache_effect()` is called on preset switch (good place to update cache)

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — add cached name field, update on preset switch
- `src/engine/frame.rs` — read cached name instead of calling `active_effect_name()`

**Out of scope**:
- Changes to the info bar rendering logic (that's plan 011)

## Steps

### Step 1: Add a cached name field to GpuRenderer

Add `cached_effect_name: String` to `GpuRenderer`.

**Verify**: `cargo check` → exit 0

### Step 2: Update the cache on preset switch

In `activate_and_cache_effect()` (`app.rs:380-395`), after the effect is compiled/cached, update `self.gpu_renderer.cached_effect_name` with the effect's name:

```rust
self.gpu_renderer.cached_effect_name = registry.active_name().to_string();
```

Also update it in `sync_effects_state()` (`frame.rs:126-165`) when effects are reloaded.

**Verify**: `cargo check` → exit 0

### Step 3: Replace active_effect_name() calls with cached read

In `frame.rs:621`, replace:
```rust
let active_preset_name = self.gpu_renderer.active_effect_name();
```
with:
```rust
let active_preset_name = &self.gpu_renderer.cached_effect_name;
```

Remove or deprecate the `active_effect_name()` method if no longer needed.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: switch presets — info bar should show the correct preset name

## Done criteria

- [x] `cargo check` exits 0
- [x] `cargo test` exits 0
- [x] `cargo clippy -- -D warnings` exits 0
- [x] `grep -n "active_effect_name()" src/engine/frame.rs` — no occurrences
- [x] `plans/README.md` status row updated

## STOP conditions

- The cached name is stale after a hot-reload — STOP and report.
- The name is empty when it shouldn't be — STOP and report.

## Maintenance notes

- If the effect name can change at runtime (e.g., from metadata parsing), the cache must be updated in all code paths that change the name.
