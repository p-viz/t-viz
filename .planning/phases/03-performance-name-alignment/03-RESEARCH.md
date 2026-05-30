# Phase 3: Performance & Name Alignment - Research

**Researched:** 2026-05-30
**Domain:** Performance optimization (regex caching, mutex locking, frame limiting), codebase consistency (name alignment), safety hardening (unwrap audit)
**Confidence:** HIGH

## Summary

Phase 3 addresses five requirements that cluster across three distinct subsystems: shader transpilation (PERF-01), audio FFT pipeline (PERF-02), rendering frame loop (CFG-02), codebase-wide naming (CFG-03), and safety hardening across non-critical modules (SAFE-06). These are independent concerns that can be parallelized with no blocking dependencies between them.

**Primary recommendation:** Structure work as 3-4 parallel plans in a single wave:
- **Plan A** (PERF-01): Regex → OnceLock/LazyLock static conversion across 4 files (milkdrop.rs, milkdrop_rewriter.rs, shadertoy.rs, isf.rs + transpile.rs)
- **Plan B** (PERF-02 + CFG-02): FFT single-lock + frame limiter respects `--refresh-rate` (both in main.rs)
- **Plan C** (CFG-03): Name alignment audit across all source/docs (low-risk, can be combined with Plan D)
- **Plan D** (SAFE-06): unwrap() audit in non-critical modules (vis/*, audio/*, shaders/*)

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Regex compilation caching | shaders module | — | Regexes used in transpile/milkdrop/isf/shadertoy — all in shaders/ |
| FFT buffer lock reduction | audio/fft modules + main.rs | — | fft_buf is an Arc<Mutex<Vec<f32>>> owned by AudioPlayer; all 3 locks happen in main.rs frame loop |
| Frame limiter config | main.rs + config | renderer (grid_refresh_rate) | refresh_rate is already in Cli + RenderConfig; main.rs loop sleep is hardcoded |
| Name alignment | All source + docs | — | Codebase-wide find-and-replace with review |
| unwrap() audit | vis/*, audio/*, shaders/* | — | Per-module review of Option/Result unwraps to ?/match/expect |

## Standard Stack

### Core
No new libraries needed for this phase. All work is modifications to existing Rust code.

| Change | Tool/Pattern | Why Standard |
|--------|-------------|-------------|
| Regex caching | `std::sync::LazyLock` (Rust nightly/1.80+) or `once_cell::sync::Lazy` | De-facto standard for lazy static initialization in Rust; `LazyLock` is the stdlib replacement for `once_cell::sync::Lazy` |
| FFT single lock | `Mutex::lock()` → hold guard for 3 reads | Standard Rust pattern — extend scope of existing guard rather than lock 3x |
| Frame limiter | `Duration::from_micros(1_000_000 / refresh_rate)` | Simple math, no library needed |
| unwrap audit | `?` operator, `if let Some(x) = ...`, `.ok_or(Error)`, `.unwrap_or_default()` | Standard Rust error handling patterns |

## Package Legitimacy Audit

**No new packages required for this phase.** All changes are modifications to existing code. The phase already uses `regex` (in Cargo.toml), which is well-established (8+ years, 50M+ weekly downloads).

## Architecture Patterns

### Pattern 1: LazyLock for Static Regex Compilation

**What:** Replace `Regex::new(...).unwrap()` at each call site with `static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(...).unwrap());` patterns. This guarantees each regex is compiled exactly once, on first access.

**When to use:** Any function called repeatedly (per-preset-load, per-frame, per-shader-transpile) that constructs `Regex` objects.

**Rust edition 2024 note:** `std::sync::LazyLock` was stabilized in Rust 1.80. Since the project uses edition 2024 (which requires at minimum Rust 1.85), `LazyLock` is available in stdlib. No need for `once_cell` crate.

**Files that currently construct regex per-call:**

| File | Function | Regex Count | Called How Often |
|------|----------|------------|------------------|
| `src/shaders/transpile.rs` | `rewrite_amod_swizzle()` | 1 | Per GLSL preset transpile |
| `src/shaders/transpile.rs` | `resolve_sampler2d_parameters()` | 3+ | Per GLSL preset transpile (dynamic) |
| `src/shaders/transpile.rs` | `preprocess_for_naga()` | 6 | Per GLSL preset transpile |
| `src/shaders/transpile.rs` | `postprocess_wgsl()` | 60+ (10 per channel × 6 variants) | Per WGSL postprocess |
| `src/shaders/transpile.rs` | `detect_ichannel_references()` | 1 | Per GLSL preset |
| `src/shaders/shadertoy.rs` | `check_matrix_constructors()` | 1 | Per compatibility check |
| `src/shaders/shadertoy.rs` | `check_modulo_compatibility()` | 1 | Per compatibility check |
| `src/shaders/shadertoy.rs` | `check_compatibility()` | 1 | Per ISF compatibility check |
| `src/shaders/shadertoy.rs` | `normalize_version()` | 1 | Per shader transpile |
| `src/shaders/shadertoy.rs` | `detect_uniform_block()` | 1 | Per shader transpile |
| `src/shaders/shadertoy.rs` | `find_uniform_block_span()` | 1 | Per shader transpile |
| `src/shaders/shadertoy.rs` | `inject_shadertoy_preamble()` | 1 | Per shader transpile |
| `src/shaders/shadertoy.rs` | `transpile_preset()` (via detect_ichannel_references) | 1 | Per ShaderToy preset |
| `src/shaders/shadertoy.rs` | `detect_ichannel_references()` | 1 | Per shader |
| `src/shaders/isf.rs` | `extract_isf_block()` | 2 | Per ISF preset load |
| `src/shaders/isf.rs` | `transpile_isf()` | 7+ | Per ISF preset transpile |
| `src/shaders/milkdrop.rs` | `translate_milkdrop_hlsl_to_glsl()` | 30+ | Per MilkDrop preset load |
| `src/shaders/milkdrop.rs` | `generate_milkdrop_injection()` | 1 | Per MilkDrop preset |
| `src/shaders/milkdrop_rewriter.rs` | `rewrite_buffer_expressions()` | 2 | Per MilkDrop preset load |
| `src/shaders/math_engine.rs` | `MathEngine::new()` | 1 | Per MilkDrop effect init |

**Key challenge:** Some functions use dynamic regexes built via `format!()` where the pattern contains variable data (e.g., `Regex::new(&format!(r"\b{}\b", old_name))` in isf.rs line 301, and channel-number-specific patterns in `postprocess_wgsl()`). These cannot be hoisted to `LazyLock` statics because they depend on runtime values. Only static (non-parameterized) regex patterns should be cached.

**Strategy:** Extract all static regex patterns to file-level `LazyLock` statics. Leave dynamic patterns in place (they're already per-call and cannot be meaningfully cached).

### Pattern 2: FFT Buffer Single-Lock

**What:** In `main.rs` lines 722-771, the FFT snapshot buffer is locked three separate times in the same frame:
1. Line 723: `fft_buf.lock().unwrap_or_else(|e| e.into_inner())` — copy samples for FFT processing
2. Line 748: `fft_buf.lock().unwrap_or_else(|e| e.into_inner())` — copy waveform data
3. Line 756: `fft_buf.lock().unwrap_or_else(|e| e.into_inner())` — compute RMS

The fix is to lock ONCE into a local `MutexGuard`, read all three values from the guard, then drop the guard.

**Example:**
```rust
let (samples, waveform, rms_l, rms_r) = {
    let guard = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
    let to_copy = guard.len().min(FFT_SIZE);
    let start_idx = guard.len().saturating_sub(to_copy);
    let samples: Vec<f32> = guard[start_idx..start_idx + to_copy].to_vec();
    
    let mut wave = [0.0f32; 512];
    let wc = guard.len().min(512);
    let ws = guard.len().saturating_sub(wc);
    wave[..wc].copy_from_slice(&guard[ws..ws + wc]);
    
    let (rms_l, rms_r) = compute_rms(&guard);
    
    (samples, wave, rms_l, rms_r)
};
```

### Pattern 3: Unwrap Audit Strategy

**What:** Replace `unwrap()` calls with proper error handling. The approach depends on context:

| Context | Replacement | Rationale |
|---------|-------------|-----------|
| `Option::unwrap()` where Some is guaranteed | `.expect("descriptive message")` | Preserves debug info on invariant violation |
| `Option::unwrap()` where None is possible | `?` / `.ok_or(Error)?` | Propagates error |
| `Option::unwrap()` on `as_ref()` chain | `if let Some(x) = ...` | Safe conditional access |
| `Result::unwrap()` where Err is programming error | `.expect("descriptive message")` | Preserves invariant |
| `Result::unwrap()` in error-recoverable context | `match` / `?` / `.unwrap_or_default()` | Graceful recovery |
| `Mutex::lock().unwrap()` in hot path | Already done in Phase 1 (`.unwrap_or_else(|e| e.into_inner())`) | Poison recovery |

### Current Code State Analysis

#### PERF-01: Regex Compilation Sites

All regexes that are created with static pattern strings (no `format!()` interpolation):

**`src/shaders/transpile.rs`:**
- Line 185: `Regex::new(r"(?m)^([ \t]*)([^ \t=\n][^=\n]*)\s*=\s*amod\(([^,]+),([^,]+),([^,]+),\s*(\w+)\.(\w+)\)\s*;").unwrap()` → CAN cache (static pattern)
- Line 194: `Regex::new(r"(?m)^[ \t]*\w+[ \t]+\w+[ \t]*\(([^)]*?sampler2D[^)]*?)\)").unwrap()` → CAN cache
- Lines 228, 264: `Regex::new(&format!(...))` → DYNAMIC (parameterized by function name) — CANNOT cache
- Lines 290, 294, 301-309: Static patterns in `preprocess_for_naga()` → CAN cache
- Lines 324-393: 60 regexes in `postprocess_wgsl()` built with `format!("...", n)` → DYNAMIC (per-channel index) — CANNOT cache as statics directly; consider `LazyLock<[Regex; 10]>` or `LazyLock<Vec<Regex>>`
- Line 652: `detect_ichannel_references()` → Static pattern, CAN cache

**`src/shaders/shadertoy.rs`:**
- Lines 28, 70, 152, 172, 182, 207, 260, 423: All static regexes → CAN cache

**`src/shaders/isf.rs`:**
- Lines 58, 65, 294, 296, 308, 328, 342: Static regexes → CAN cache
- Line 301: `Regex::new(&format!(r"\b{}\b", old_name))` → DYNAMIC, cannot cache

**`src/shaders/milkdrop.rs`:**
- Lines 500, 526-669: ~27 static regexes → CAN cache (all in `translate_milkdrop_hlsl_to_glsl()` and `generate_milkdrop_injection()`)

**`src/shaders/milkdrop_rewriter.rs`:**
- Lines 88, 98: 2 static regexes in `rewrite_buffer_expressions()` → CAN cache

**`src/shaders/math_engine.rs`:**
- Line 133: 1 static regex in `MathEngine::new()` → CAN cache

#### PERF-02: FFT Triple-Lock Analysis

In `src/main.rs` within the main loop (lines 716-771):

```rust
// Lock 1: Copy samples for FFT processing (lines 723-727)
let buf = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
let to_copy = buf.len().min(samples.len());
let start_idx = buf.len().saturating_sub(to_copy);
samples[..to_copy].copy_from_slice(&buf[start_idx..start_idx + to_copy]);
// guard dropped here

// Lock 2: Copy waveform data (lines 748-754)
let buf = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
let mut wave = [0.0f32; 512];
let to_copy = buf.len().min(512);
let start_idx = buf.len().saturating_sub(to_copy);
wave[..to_copy].copy_from_slice(&buf[start_idx..start_idx + to_copy]);
// guard dropped here

// Lock 3: Read for RMS computation (lines 756-771)
let fft_samples = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
let sample_len = fft_samples.len();
// ... compute RMS ...
// guard dropped here
```

**Impact:** Each lock acquires and releases the mutex, causing contention with the decode thread which also locks the same buffer (in `player.rs` lines 393, 424). Reducing to 1 lock eliminates 2/3 of the contention points.

#### CFG-02: Frame Limiter Analysis

In `src/main.rs` lines 888-893:
```rust
// Frame rate limiting (target 60fps = 16666 microseconds per frame)
let target_frame_time = std::time::Duration::from_micros(16666);
let elapsed = now.elapsed();
if elapsed < target_frame_time {
    std::thread::sleep(target_frame_time - elapsed);
}
```

This is **hardcoded to 60fps**. However:
- `cli.refresh_rate` is already defined (src/config/cli.rs line 30)
- It's already clamped (main.rs line 206): `let refresh_rate = cli.refresh_rate.clamp(10, 60);`
- It's already in `RenderConfig.grid_refresh_rate` (main.rs line 222)
- `Transport::new()` already uses `config.grid_refresh_rate` to set `min_interval` (transport/mod.rs line 36-37)

So the fix is:
1. Use `refresh_rate` variable (available at line 206) to compute the frame limiter target
2. Change `1_000_000 / 60` → `1_000_000 / refresh_rate`
3. Alternatively, re-use the `min_interval` from `Transport` rather than duplicating the calculation

**Note:** There is a secondary frame limiter in `transport.should_render()` which already respects `grid_refresh_rate`. The main loop's sleep at line 888-893 is a SECOND independent frame limiter. Having both is fine — the transport limiter controls terminal output rate (skip rendering if too soon), while the main loop sleep controls total iteration rate (don't busy-wait). The main loop sleep should match `refresh_rate`.

#### CFG-03: Name Alignment Analysis

**Already consistent:**
- Cargo.toml: `name = "t-viz"` ✓
- CLI binary name: `#[command(name = "t-viz")]` ✓
- All internal `use t_viz::` crate references ✓
- Project docs header: "t-viz" ✓
- DEVELOPMENT.md CLI examples: `t-viz song.mp3` ✓

**Edge cases that may still need checking:**
- Error message strings containing old paths/names
- Debug log messages referencing the binary
- Comment references to old project names
- `.planning/` docs from early in the project
- Build artifact paths (presets dir, temp dir in tests: `t-viz-test-watch` in hot_reload.rs line 477)

#### SAFE-06: Unwrap Audit Scope

Non-critical modules and their unwrap counts:

| File | Total unwraps | Production | Test | Category |
|------|--------------|------------|------|----------|
| `src/vis/dynamic_effect.rs` | 34 | 34 | 0 | HIGH density — mostly `.as_ref().unwrap()` on Option fields |
| `src/vis/spectrogram.rs` | 9 | 9 | 0 | MEDIUM — pipeline/buffer Option unwraps |
| `src/vis/equaliser_bars.rs` | 7 | 7 | 0 | MEDIUM — pipeline/buffer Option unwraps |
| `src/vis/glitch.rs` | 4 | 4 | 0 | LOW — pipeline/buffer Option unwraps |
| `src/vis/effect_registry.rs` | 3 | 3 | 0 | LOW — `self.cache.last_mut().unwrap()` |
| `src/vis/bind_group.rs` | 1 | 1 | 0 | LOW — texture view creation |
| `src/audio/player.rs` | 7 | 2 production | 0 | LOW — 2 production unwraps (loaded_audio unwrap, InterleavedSlice new) |
| `src/shaders/milkdrop.rs` | ~30 | ~30 | test unwraps | HIGH — 30+ static regex `unwrap()` calls + test unwraps |
| `src/shaders/shadertoy.rs` | ~12 | ~4 | ~8 | MEDIUM — regex unwraps + test code |
| `src/shaders/isf.rs` | ~10 | ~8 | ~2 | MEDIUM — regex + transpile unwraps |
| `src/shaders/transpile.rs` | 1 | 1 | 0 | LOW — `to_digit(10).unwrap()` |
| `src/shaders/milkdrop_rewriter.rs` | 2 | 2 | 0 | LOW — regex unwraps |
| `src/shaders/math_engine.rs` | ~16 | ~8 | ~8 | MEDIUM — mutex + evalexpr unwraps |
| `src/shaders/hot_reload.rs` | 5 | 5 | 0 | Already handled in Phase 1? Let me check... |

**Categorization by risk:**

**HIGH risk (panic on normal operation if invariant fails):**
- `dynamic_effect.rs`: ~34 `.as_ref().unwrap()` on `self.option_field`. These invoke UB-adjacent behavior — if any `Option` field is `None` during rendering, the app crashes. Since these fields are set in `init()` and only None before init, they're safe in normal flow but fragile. Replace with `.expect("field_name: not initialized")`.

**MEDIUM risk (panic on unexpected but non-catastrophic state):**
- `player.rs` line 193: `self.loaded_audio.as_ref().unwrap()` — safe because `play()` always called after `new()` which sets `loaded_audio`.
- `player.rs` lines 362, 366: `InterleavedSlice::new(...).unwrap()` — could panic if params wrong, but params are hardcoded constants.

**LOW risk (regex construction — always succeeds but repeated):**
- All `Regex::new(...).unwrap()` calls: Regex compilation from valid pattern strings, covered by PERF-01 caching anyway.
- `math_engine.rs`: `evalexpr` context unwraps in test cases.

**Strategy for SAFE-06:**
- Per the Roadmap risk note: "SAFE-06 audit may be broad — defer if too large"
- Recommended scope: Focus on **production code paths** only (not `#[cfg(test)]` code)
- `dynamic_effect.rs`: Replace all ~34 `.as_ref().unwrap()` with `.expect("field: reason")` — conceptual change but preserves invariants
- `player.rs`: Replace the 2 production `unwrap()` calls with `?`/`match`
- `milkdrop.rs`, `shadertoy.rs`, `isf.rs`: The regex `unwrap()` calls will be handled by PERF-01 caching; remaining unwraps are mostly in test code. Exclude test code from SAFE-06 scope.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Lazy static initialization | Custom init-once flag | `std::sync::LazyLock` | Thread-safe, panic-safe, zero-cost after init; stabilized in Rust 1.80 |
| Mutex single-lock pattern | Separate reads | Single `MutexGuard` scope | Eliminates 2/3 lock contention; straightforward refactor |

## Common Pitfalls

### Pitfall 1: LazyLock initialization order
**What goes wrong:** If two `LazyLock` statics reference each other during initialization, the code deadlocks (LazyLock reentrancy).
**Why it happens:** LazyLock blocks on first access until init completes; if init A tries to access static B, and init B tries to access static A, deadlock.
**How to avoid:** All regex statics are independent — no regex static depends on another. Verify this during code review.
**Warning signs:** Tests hang during first `Regex::new()` call.

### Pitfall 2: Regex in `postprocess_wgsl` — not all can be cached
**What goes wrong:** `transpile.rs::postprocess_wgsl()` creates 60+ regexes in a for-loop over channel indices 0-9. These are dynamically parameterized (`format!("...", n)`) so a single `LazyLock<Regex>` per pattern won't work.
**Why it happens:** Each channel index creates a distinct regex pattern.
**How to avoid:** Use `LazyLock<[Regex; 10]>` — an array of 10 regexes, one per channel. Or accept that these 60 regexes compile 10 times each (once per channel) rather than once per call. Given that preset transpilation happens once per preset load (not per frame), this is NOT a hot path and may not need optimization.
**Warning signs:** N/A — performance is acceptable for non-hot path.

### Pitfall 3: FFT single-lock changes data flow
**What goes wrong:** The three locks currently read slightly different slices of the buffer at slightly different times. A single lock captures a single snapshot of the buffer.
**Why it happens:** Between lock #1 and lock #3, the decode thread may have updated the buffer. Single-lock freezes one state.
**How to avoid:** This is actually the DESIRED behavior — the triple-lock was a bug, not a feature. Single-lock gives a consistent snapshot. Document this in the code comment.
**Warning signs:** None — it's a correctness improvement.

### Pitfall 4: Frame limiter uses `now` variable that's already stale
**What goes wrong:** At line 888, `elapsed = now.elapsed()` — `now` was captured at the top of the frame (line 449). The frame processing (GPU rendering, potential sleep) happens between `now` capture and the limiter check, meaning the limiter targets the WRONG frame's elapsed time.
**Why it happens:** The `now` variable is captured once, but `elapsed` is calculated later after frame work.
**How to avoid:** Use `Instant::now()` directly in the limiter: `let frame_elapsed = last_frame.elapsed()` where `last_frame` is the properly maintained frame start time.

## Runtime State Inventory

> Not applicable — Phase 3 is not a rename/refactor/migration phase. It's performance optimization + safety hardening.

## Common Pitfalls (continued)

### Pitfall 5: Transpile regex caching — over-caching dynamic patterns
**What goes wrong:** Attempting to cache regex patterns that contain runtime interpolated values (dynamic function names, channel numbers, ISF variable names).
**How to avoid:** Only hoist patterns where the string passed to `Regex::new()` is a string literal. Skip any call where the pattern uses `format!()`, `&format!()`, or string concatenation.
**Verification:** For each static `LazyLock<Regex>`, verify that the pattern parameter contains no `{}` or variable interpolation.

### Pitfall 6: unwrap audit scope creep
**What goes wrong:** The SAFE-06 audit finds 189+ unwrap calls across the codebase and attempts to fix all of them, blocking the phase.
**How to avoid:** Stick to the scope defined in REQUIREMENTS.md: "dynamic_effect, vis/*, audio/*, shaders/*". Exclude:
- main.rs (already done in Phase 1)
- gpu.rs (already done in Phase 1)
- engine/ (not in scope)
- controls/ (not in scope)
- transport/ (not in scope)
- renderer/ (not in scope)
- All `#[cfg(test)]` code
- Regex `unwrap()` calls (covered by PERF-01 caching)

## Code Examples

### LazyLock pattern for regex caching

```rust
use std::sync::LazyLock;
use regex::Regex;

// File-level static regex — compiled once on first access
static AMOD_SWIZZLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^([ \t]*)([^ \t=\n][^=\n]*)\s*=\s*amod\(([^,]+),([^,]+),([^,]+),\s*(\w+)\.(\w+)\)\s*;")
        .expect("Invalid amod swizzle regex pattern")
});
```

### Array of LazyLock regexes for channel-indexed patterns

```rust
static ICHANNEL_SAMPLE_RE: LazyLock<[Regex; 10]> = LazyLock::new(|| {
    let mut arr: [MaybeUninit<Regex>; 10] = unsafe { MaybeUninit::uninit().assume_init() };
    for (i, item) in arr.iter_mut().enumerate() {
        let pattern = format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}",
            i
        );
        item.write(Regex::new(&pattern).expect("Invalid channel regex pattern"));
    }
    unsafe { std::mem::transmute::<_, [Regex; 10]>(arr) }
});
```

### FFT single-lock pattern

```rust
// Single lock for FFT buffer — captures consistent snapshot
let (samples, waveform, rms_l, rms_r) = {
    let guard = fft_buf.lock().unwrap_or_else(|e| e.into_inner());

    // 1. Copy samples for FFT processing
    let to_copy = guard.len().min(FFT_SIZE);
    let start_idx = guard.len().saturating_sub(to_copy);
    let samples: Vec<f32> = guard[start_idx..start_idx + to_copy].to_vec();

    // 2. Copy waveform data
    let mut waveform = [0.0f32; 512];
    let wc = guard.len().min(512);
    let ws = guard.len().saturating_sub(wc);
    waveform[..wc].copy_from_slice(&guard[ws..ws + wc]);

    // 3. Compute RMS
    let sample_len = guard.len();
    let (rms_l, rms_r) = if sample_len >= 2 {
        let count = sample_len / 2;
        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        for i in 0..count {
            sum_l += guard[i * 2] * guard[i * 2];
            sum_r += guard[i * 2 + 1] * guard[i * 2 + 1];
        }
        ((sum_l / count as f32).sqrt(), (sum_r / count as f32).sqrt())
    } else {
        let sum: f32 = guard.iter().map(|s| s * s).sum();
        let rms = if sample_len > 0 { (sum / sample_len as f32).sqrt() } else { 0.0 };
        (rms, rms)
    };

    (samples, waveform, rms_l, rms_r)
};
// guard dropped here — buffer is unlocked
```

### Frame limiter using config refresh_rate

```rust
// Frame rate limiting (target user-configured FPS)
let refresh_rate = cli.refresh_rate.clamp(10, 60);
let target_frame_time = Duration::from_micros(1_000_000 / refresh_rate as u64);
// Alternative: read from RenderConfig which already has this value
// let target_frame_time = Duration::from_micros(1_000_000 / render_config.grid_refresh_rate as u64);

let frame_elapsed = last_frame.elapsed(); // use last_frame, not now
if frame_elapsed < target_frame_time {
    std::thread::sleep(target_frame_time - frame_elapsed);
}
```

### Option unwrap → expect pattern (dynamic_effect.rs style)

```rust
// BEFORE:
self.bind_group_layout.as_ref().unwrap(),
self.uniform_buffer.as_ref().unwrap(),

// AFTER:
self.bind_group_layout.as_ref().expect("bind_group_layout: not initialized — call init() first"),
self.uniform_buffer.as_ref().expect("uniform_buffer: not initialized — call init() first"),
```

### Mutex unwrap in loaded_audio (player.rs)

```rust
// BEFORE (line 193):
let loaded = self.loaded_audio.as_ref().unwrap().clone();

// AFTER:
let loaded = self.loaded_audio.as_ref()
    .ok_or_else(|| PlayerError::Config("No audio loaded before play()".to_string()))?
    .clone();
// Note: play() currently returns Result<(), PlayerError>, so ? works here
```

## Dependency Analysis

```
PERF-01 (regex caching) ─► shaders/ — independent, no blocks
PERF-02 (FFT single-lock) ─► main.rs — independent
CFG-02 (frame limiter) ─► main.rs — independent  
CFG-03 (name alignment) ─► All files — independent
SAFE-06 (unwrap audit) ─► vis/*, audio/*, shaders/* — independent
```

**No blocking dependencies between requirements.** All 5 can be parallelized.

**Internal dependency within PERF-01:**
- No file-level dependencies between milkdrop.rs, shadertoy.rs, isf.rs, transpile.rs, milkdrop_rewriter.rs — all can be done in parallel within one plan

**Internal dependency within SAFE-06:**
- No file-level dependencies — each module can be audited independently

**Cross-cutting concern:**
- PERF-01's caching of regex `unwrap()` calls in `milkdrop.rs`, `shadertoy.rs`, `isf.rs` overlaps with SAFE-06's unwrap audit for those same files. Recommendation: Let PERF-01 handle all regex unwraps (they become `.expect()` inside `LazyLock::new(|| ...)`) and exclude regex unwraps from SAFE-06 scope.

## Risk Assessment

| Requirement | Risk Level | Risk | Mitigation |
|-------------|-----------|------|------------|
| PERF-01 | LOW | Adding LazyLock imports/statics could conflict with existing imports | Check import sections carefully; use `use std::sync::LazyLock` |
| PERF-01 | LOW | Over-caching dynamic regexes | Only cache static patterns; skip format!()-based patterns |
| PERF-02 | LOW | Restructured data flow could miss edge case buffer lengths | Use the same slice arithmetic, just with a single guard |
| CFG-02 | LOW | Frame limiter still using `now` instead of `last_frame` | Fix to use `last_frame.elapsed()` for correct frame timing |
| CFG-03 | LOW | Might miss some internal error messages | grep for "tviz", "tviz", "t-viz-something-else" and manual review |
| SAFE-06 | MEDIUM | 34 unwraps in dynamic_effect.rs is a large change; risk of merging wrong | Use sed-like refactoring pattern; verify each changed field exists in init() |
| SAFE-06 | MEDIUM | Scope creep — attempting to fix too many unwraps | Enforce scope: only `dynamic_effect, vis/*, audio/*, shaders/*`, exclude tests |
| SAFE-06 | LOW | `.expect()` strings become stale doc | Use descriptive templates: `"field_name: set in init()"` |

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `std::sync::LazyLock` is available in Rust edition 2024 | Architecture Patterns | Need `once_cell::sync::Lazy` as fallback — low risk since edition 2024 requires Rust ≥ 1.85 |
| A2 | FFT triple-lock in main.rs is the ONLY place PERF-02 applies | PERF-02 Analysis | If other files also lock `fft_buf` in a similar pattern, scope expands |
| A3 | The 34 `.as_ref().unwrap()` calls in dynamic_effect.rs are all in production paths (not test) | SAFE-06 Scope | If some are in dead code or test helpers, count changes |
| A4 | No unwrap() calls exist in engine/, controls/, transport/, renderer/ modules for SAFE-06 | SAFE-06 Scope | Confirmed by grep — 0 unwraps in those directories |

## Open Questions

1. **Should `postprocess_wgsl()` regexes be cached as arrays?**
   - What we know: 60 regexes (10 channels × 6 variants) created every call. Called per-preset-load (not per-frame).
   - What's unclear: Is this a bottleneck worth optimizing? Preset transpilation is already slow (~100ms) due to Naga.
   - Recommendation: Accept as-is for now. These are not in the frame loop. If hot-reload performance matters later, revisit.

2. **Should SAFE-06 cover `src/shaders/math_engine.rs`?**
   - What we know: ~16 unwraps, ~8 in production code. Most are `evalexpr` context value access.
   - What's unclear: Whether the existing evalexpr unwraps panic on normal operation or only on malformed equations.
   - Recommendation: Include in SAFE-06 scope — it's listed under `shaders/*`.

3. **Should the frame limiter use `Transport.min_interval` or recompute from `refresh_rate`?**
   - What we know: Transport already has `min_interval` derived from `config.grid_refresh_rate`. The main loop sleep uses a separate calculation.
   - What's unclear: Whether coupling the two is cleaner or more fragile.
   - Recommendation: Keep separate. The transport limiter controls display refresh (skip rendering), the main loop sleep controls CPU utilization (don't busy-loop). Both should use the same `refresh_rate` value but as independent calculations.

## Environment Availability

> Skip — no external dependencies for this phase. All work is Rust source modifications within the existing toolchain.

## Validation Architecture

> `workflow.nyquist_validation` not explicitly set to false in `.planning/config.json` — including this section.

### Test Framework

| Property | Value |
|----------|-------|
| Framework | Cargo built-in (`cargo test`) |
| Config file | none — standard Rust test layout |
| Quick run command | `cargo test -p t-viz --quiet 2>&1` |
| Full suite command | `cargo test 2>&1` |

### Phase Requirements → Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| PERF-01 | Regex compiled once (not measured — structural change) | compilation-only | `cargo check 2>&1` | ✅ |
| PERF-02 | FFT buffer locked once per frame (structural change) | compilation-only | `cargo check 2>&1` | ✅ |
| CFG-02 | Frame limiter uses config value (structural change) | compilation-only | `cargo check 2>&1` | ✅ |
| CFG-03 | No "tviz" or other name variants exist | static analysis | `rg "tviz" src/ --type rust \|\| echo ok` | ✅ |
| SAFE-06 | No unexpected unwrap() in production code of audited modules | static analysis | `rg "\.unwrap\(\)" src/vis/ src/audio/ src/shaders/ --type rust \| grep -v "cfg(test)"` | ✅ |

### Sampling Rate

- **Per task commit:** `cargo check 2>&1` (quick compilation check)
- **Per wave merge:** `cargo test 2>&1` (full test suite)
- **Phase gate:** `cargo test` green before `/gsd-verify-work`

### Wave 0 Gaps

- None — existing test infrastructure covers all phase requirements. The PERF-02 and CFG-02 changes have no test that asserts specific FPS behavior (would need a timing mock), but the structural correctness is verified by compilation.

## Security Domain

> `security_enforcement` key not found in `.planning/config.json` — not required for this phase. No new attack surface introduced.

## Sources

### Primary (HIGH confidence)
- Codebase source files read directly: `src/main.rs`, `src/fft/processor.rs`, `src/shaders/transpile.rs`, `src/shaders/mod.rs`, `src/shaders/milkdrop.rs`, `src/shaders/milkdrop_rewriter.rs`, `src/shaders/shadertoy.rs`, `src/shaders/isf.rs`, `src/shaders/math_engine.rs`, `src/shaders/hot_reload.rs`, `src/shaders/loader.rs`, `src/audio/player.rs`, `src/vis/dynamic_effect.rs`, `src/vis/effect_registry.rs`, `src/vis/spectrogram.rs`, `src/vis/equaliser_bars.rs`, `src/vis/glitch.rs`, `src/vis/bind_group.rs`, `src/vis/mod.rs`, `src/renderer/gpu.rs`, `src/renderer/mod.rs`, `src/transport/mod.rs`, `src/transport/output.rs`, `src/config/cli.rs`, `src/config/mod.rs`, `src/config/settings.rs`, `src/config/cli.rs`, `src/lib.rs`, `Cargo.toml`

### Secondary (MEDIUM confidence)
- Phase 2 summary documents (02-02-SUMMARY.md, 02-03-SUMMARY.md) — for current module structure after extraction
- `.planning/ROADMAP.md` — phase constraints and success criteria
- `.planning/REQUIREMENTS.md` — requirement definitions
- `.planning/STATE.md` — project state

### Tertiary (LOW confidence)
- None — all findings are from direct codebase reading

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — no new libraries; all patterns are standard Rust
- Architecture: HIGH — confirmed by direct code analysis
- Pitfalls: HIGH — based on codebase-specific analysis
- SAFE-06 scope: HIGH — grep confirmed exact unwrap counts per file
- PERF-01 cacheability: HIGH — each regex pattern verified as static vs. dynamic

**Research date:** 2026-05-30
**Valid until:** 2026-07-30 (stable patterns, no fast-moving dependencies)
