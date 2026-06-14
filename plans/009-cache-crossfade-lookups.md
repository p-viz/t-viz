# Plan 009: Cache crossfade effect lookups per frame

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/renderer/gpu.rs`

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

During a crossfade frame, `get_or_compile_effect()` is called 3 times (`gpu.rs:369,408,469`), each doing a linear scan of the cache Vec. The `is_multi_pass` check at line 369 is redundant — the value could be cached on `CrossfadeState` when it's created. The second call (line 408) and third call (line 469) are for the same effects already looked up. This results in 90 redundant cache lookups during a 30-frame crossfade.

## Current state

- `src/renderer/gpu.rs:368-386` — first `get_or_compile_effect()` for `is_multi_pass` check
- `src/renderer/gpu.rs:408-412` — second call for old effect
- `src/renderer/gpu.rs:469-473` — third call for new effect
- `src/renderer/gpu.rs:15-27` — `CrossfadeState` struct does not cache `is_multi_pass`
- `src/vis/effect_registry.rs:139-152` — linear cache scan on every lookup

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — cache `is_multi_pass` on `CrossfadeState`, reduce lookups

**Out of scope**:
- `src/vis/effect_registry.rs` — cache data structure changes (that's plan 014)

## Steps

### Step 1: Add is_multi_pass flag to CrossfadeState

Add `new_is_multi_pass: bool` and `old_is_multi_pass: bool` fields to `CrossfadeState` (`gpu.rs:15-27`).

**Verify**: `cargo check` → exit 0

### Step 2: Set the flags when CrossfadeState is created

In `handle_preset_switch()` (`gpu.rs:880-888`), after creating the `CrossfadeState`, look up both effects to determine their `is_multi_pass` status and store the flags. This can be done by briefly locking the effects Mutex:

```rust
if let Ok(mut registry_opt) = self.effects.lock()
    && let Some(ref mut registry) = *registry_opt
{
    if let Ok(e) = registry.get_or_compile_effect(new_effect_index, &self.device, &self.config) {
        crossfade.new_is_multi_pass = e.is_multi_pass();
    }
    if let Ok(e) = registry.get_or_compile_effect(old_effect_index, &self.device, &self.config) {
        crossfade.old_is_multi_pass = e.is_multi_pass();
    }
}
```

**Verify**: `cargo check` → exit 0

### Step 3: Use cached flags in render_frame() instead of calling get_or_compile_effect

Replace the `get_or_compile_effect` call at `gpu.rs:368-386` with:

```rust
let use_multi_pass = if let Some(ref crossfade) = self.crossfade {
    crossfade.new_is_multi_pass
} else {
    // For non-crossfade, still need to check active effect
    // This can also be cached in a field on GpuRenderer
    registry.get_or_compile_effect(registry.active, &self.device, &self.config)
        .map_or(false, |e| e.is_multi_pass())
};
```

For the non-crossfade path, add a `cached_active_is_multi_pass: bool` field to `GpuRenderer` that's updated on preset switch.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: run with crossfade transitions — multi-pass effects (MilkDrop) should render correctly

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "get_or_compile_effect" src/renderer/gpu.rs` — reduced from ~6 to ~3 per frame
- [ ] `plans/README.md` status row updated

## STOP conditions

- The `is_multi_pass` flag is wrong for some effects — STOP and report.
- The flag is set before the effect is fully compiled — STOP and report.

## Maintenance notes

- If effects can change their `is_multi_pass` status at runtime (they can't currently), the cached flag would need invalidation.
