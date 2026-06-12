# Plan 022: Consolidate effects Mutex to 1 lock per frame

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: LOW
- **Depends on**: 021
- **Category**: perf
- **Finding**: #19

## Why this matters

The effects Mutex is locked 2-3 times per frame in `frame.rs`:
1. Line 298 — `fft_attack_decay` query
2. Line 496 — `is_milkdrop` query
3. Line 627 — `preset_skipped_reason` (dev-mode only)

Locks #1 and #2 each call `get_or_compile_effect()` on the same active
effect. Merging them into one lock acquisition eliminates one
lock/unlock round-trip per frame (60/s).

## Scope

**In scope**:
- `src/engine/frame.rs` — merge the two per-frame locks into one

**Out of scope**:
- The gpu.rs locks (init/resize/preset-switch — infrequent)
- The dev-mode lock #3 (already isolated)

## Steps

### Step 1: Read the current lock sites

Read frame.rs lines 290-310 and 490-510 to understand the exact code.

### Step 2: Create a helper struct

Define a small struct to hold the results of a single lock acquisition:

```rust
struct EffectInfo {
    fft_attack: f32,
    fft_decay: f32,
    is_milkdrop: bool,
}
```

### Step 3: Single lock acquisition

Replace the two separate locks with one:

```rust
let effect_info = {
    let effects = self.gpu_renderer.get_effects_clone();
    let guard = effects.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(registry) = guard.as_ref() {
        if let Ok(effect) = registry.get_or_compile_effect(
            registry.active,
            &self.gpu_renderer.device,
            &self.gpu_renderer.config,
        ) {
            let (fft_attack, fft_decay) = effect.get_fft_attack_decay();
            let is_milkdrop = effect.is_milkdrop();
            Some(EffectInfo { fft_attack, fft_decay, is_milkdrop })
        } else {
            None
        }
    } else {
        None
    }
};
```

Then use `effect_info` for both the FFT tuning and the MilkDrop branching.

### Step 4: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass

## Done criteria

- Only 1 effects Mutex lock per frame (excluding dev-mode)
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated
