# Plan 014: Replace Vec cache with VecDeque for O(1) eviction

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/vis/effect_registry.rs`

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14

## Why this matters

The effect cache uses `Vec<(String, Box<dyn VisualEffect>)>` with `remove(0)` for eviction (`effect_registry.rs:101,205`). This is O(n) and shifts all remaining elements, moving large effect structs (containing wgpu pipelines, bind groups, buffers). With cache capacity of 15-20 entries, each eviction copies potentially megabytes of heap data. This happens during preset switches when the cache is full.

## Current state

- `src/vis/effect_registry.rs:99-102` — `cache.push()` then `cache.remove(0)` if over capacity
- `src/vis/effect_registry.rs:139-152` — linear scan with `cache.iter().position()` + `cache.remove(pos)` + `cache.push(item)` for MRU reordering
- `src/vis/effect_registry.rs:203-206` — same eviction pattern on compilation
- `src/vis/effect_registry.rs:326,367` — same pattern in prefetch callbacks

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/vis/effect_registry.rs` — change `cache` from `Vec` to `VecDeque`

**Out of scope**:
- Adding a `HashMap` index (that's a separate optimization)
- Changing the cache capacity logic

## Steps

### Step 1: Change cache type to VecDeque

Replace `cache: Vec<(String, Box<dyn VisualEffect>)>` with `cache: VecDeque<(String, Box<dyn VisualEffect>)>` in the `EffectRegistry` struct.

**Verify**: `cargo check` → all compilation errors point to the method changes needed

### Step 2: Update all cache operations

- `cache.push(item)` → `cache.push_back(item)` (lines 99, 203)
- `cache.remove(0)` → `cache.pop_front()` (lines 101, 205, 326, 367)
- `cache.remove(pos)` for MRU move → `cache.remove(pos)` (VecDeque supports this)
- `cache.last_mut()` → `cache.back_mut()`
- `cache.iter().position()` → same (VecDeque supports this)

**Verify**: `cargo check` → exit 0

### Step 3: Update imports

Add `use std::collections::VecDeque;` to the file.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: switch through many presets — cache should evict correctly (no panics, no stale effects)

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "VecDeque" src/vis/effect_registry.rs` — at least 1
- [ ] `grep -c "remove(0)" src/vis/effect_registry.rs` — 0
- [ ] `plans/README.md` status row updated

## STOP conditions

- MRU reordering is broken — the effect served is stale. STOP and report.
- Cache eviction panics — the VecDeque is empty. STOP and report.

## Maintenance notes

- The `VecDeque::remove(pos)` is O(n) for MRU reordering, but this is fine since it only happens on cache hits (not eviction). The eviction path is now O(1).
- If a HashMap index is added later, MRU reordering becomes O(1) as well.
