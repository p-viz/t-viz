# Crossfade Transition Library & Beat-Detection Cuts

## [S1] Problem

The crossfade system currently supports only a linear dissolve (`mix(old, new, progress)`). Preset transitions are visually monotonous. Additionally, the beat detection system only feeds a `beat` uniform to shaders — it has no structural effect on preset cycling. There is no way to trigger beat-synchronized hard cuts or glitch cuts.

## [S2] Solution Overview

Two interconnected features:

1. **Crossfade transition library** — expand the single crossfade shader into an 8-mode transition library (fade, wipe, iris, dissolve, swirl, zoom, pixelate, wipe-down) controlled by a `mode` uniform. A random transition is selected on each preset switch.

2. **Beat-detection cuts** — a `BeatCutController` that monitors beat events and triggers either hard cuts (instant switch to random preset) or glitch cuts (250ms glitch effect display, then instant switch). Controlled by `--hard-cuts` and `--glitch-cuts` CLI flags (mutually exclusive, last wins).

## [S3] Crossfade Transition Library

### Architecture

Single `crossfade.wgsl` shader with a `mode: u32` uniform. No pipeline switching — one pipeline, one bind group layout, mode selected at runtime.

### Uniforms Added

| Field | Type | Purpose |
|-------|------|---------|
| `transition_mode` | `u32` | Selects transition effect (0-7) |
| `resolution` | `vec2<f32>` | Screen dimensions for pixel-aware effects |

Added to `ShaderUniforms` in `src/renderer/uniform.rs`.

### Transition Modes

| Mode | Name | Algorithm |
|------|------|-----------|
| 0 | Fade | `mix(old, new, t)` — current behavior |
| 1 | Wipe Left | Hard edge sweeps L→R: `step(t, uv.x)` |
| 2 | Wipe Down | Hard edge sweeps T→B: `step(t, uv.y)` |
| 3 | Iris | Circular mask from center: `smoothstep(t, t-0.05, dist)` |
| 4 | Dissolve | Noise-threshold dither: `step(noise(uv), t)` |
| 5 | Swirl | Twirl distortion at center during transition |
| 6 | Zoom | Old zooms out, new zooms in |
| 7 | Pixelate | Old pixelates then resolves into new |

### Selection

`rng.gen_range(0..8)` at each `handle_preset_switch()` call. The chosen mode is stored in `CrossfadeState` for the duration of that transition.

### CrossfadeState Changes

New field: `pub transition_mode: u32` — set at construction, passed to the shader uniform each frame.

## [S4] Beat-Detection Cut System

### BeatCutController

New struct in `src/engine/state.rs` (or new file `src/engine/beat_cuts.rs`):

```rust
pub struct BeatCutController {
    pub mode: BeatCutMode,        // Off | HardCut | GlitchCut
    cooldown_timer: Duration,     // counts 0 → 30s
    window_timer: Duration,       // counts 0 → window_target
    window_target: Duration,      // random 0-120s, set when window opens
    in_cooldown: bool,
    glitch_timer: Option<Duration>, // Some(0) during 250ms glitch phase
    pending_preset: Option<usize>,  // random preset selected at cut trigger
}
```

### BeatCutMode

```rust
pub enum BeatCutMode {
    Off,
    HardCut,
    GlitchCut,
}
```

### Per-Frame Logic

1. **Cooldown phase** (`in_cooldown == true`):
   - Increment `cooldown_timer` by `dt`.
   - When `cooldown_timer ≥ 30s`: exit cooldown, reset `window_timer = 0`, pick new `window_target = random(0..120s)`.

2. **Window phase** (`in_cooldown == false`, `glitch_timer.is_none()`):
   - Increment `window_timer` by `dt`.
   - When `window_timer ≥ window_target` AND `features.beat == true`:
     - Pick random preset index.
     - **HardCut:** Call `handle_preset_switch(old, new, 0.0)`. Enter cooldown.
     - **GlitchCut:** Set `glitch_timer = Some(Duration::ZERO)`, store `pending_preset`.

3. **Glitch phase** (`glitch_timer.is_some()`):
   - Increment `glitch_timer` by `dt`.
   - Render `GlitchCutEffect` to output (bypass normal pipeline).
   - When `glitch_timer ≥ 250ms`: clear glitch, call `handle_preset_switch(old, pending, 0.0)`. Enter cooldown.

### CLI Flags

- `--hard-cuts`: `BeatCutMode::HardCut`
- `--glitch-cuts`: `BeatCutMode::GlitchCut`
- Both present: last flag wins (clap override semantics)
- Neither: `BeatCutMode::Off`

### Interaction with Normal Preset Cycling

- Beat cuts operate in `handle_inputs()` alongside auto-advance and manual switching.
- If beat cut fires during an active crossfade, the crossfade is cancelled (replaced by instant switch).
- If auto-advance and beat cut fire in the same frame, beat cut wins and auto-advance timer resets.
- Beat cuts are ignored when only 1-2 presets exist (may re-select same preset — no-op).

## [S5] GlitchCutEffect Integration

### Current State

`GlitchCutEffect` exists in `src/vis/glitch.rs` but is dead code — never registered or instantiated.

### Activation

1. Add `BuiltInGlitch` variant to `PresetSource` enum in `src/shaders/mod.rs`.
2. Register in `EffectRegistry` during init (always, regardless of `--no-builtins`).
3. **Exclude from user-facing preset list** — not counted in `total_presets`, not shown in info bar, not cycled by manual/auto-advance. It is infrastructure, not a visualization preset.
4. `EffectRegistry` gets a method like `get_glitch_effect()` that compiles and caches the glitch effect separately from the main preset cache.

### Rendering Path

During the 250ms glitch phase, `GpuRenderer::render_frame()` checks for an active glitch cut and renders the `GlitchCutEffect` directly to the output texture, bypassing the normal effect pipeline and crossfade system.

## [S6] Files Modified

| File | Changes |
|------|---------|
| `src/vis/shaders/crossfade.wgsl` | Expand from 16 lines to ~120 lines with 8 transition modes |
| `src/renderer/uniform.rs` | Add `transition_mode: u32` and `resolution: vec2<f32>` to `ShaderUniforms` |
| `src/renderer/gpu.rs` | `CrossfadeState` gains `transition_mode` field; `render_frame()` passes mode uniform; `handle_preset_switch()` selects random mode; new `render_glitch_cut()` method |
| `src/config/cli.rs` | Add `--hard-cuts` and `--glitch-cuts` boolean flags |
| `src/engine/state.rs` | Add `BeatCutController` struct and `beat_cuts` field to `EngineState` |
| `src/engine/app.rs` | Initialize `BeatCutController` from CLI flags; integrate beat cut logic into `handle_inputs()` |
| `src/engine/frame.rs` | Beat cut check in `process_frame()` |
| `src/vis/glitch.rs` | Minor: ensure `GlitchCutEffect` works standalone (already does) |
| `src/shaders/mod.rs` | Add `BuiltInGlitch` to `PresetSource` |
| `src/vis/effect_registry.rs` | Register glitch as built-in; add `get_glitch_effect()` or similar |
| `src/renderer/pipeline.rs` | Pass `transition_mode` and `resolution` to crossfade pipeline uniforms |

## [S7] Error Handling

- If crossfade shader compilation fails: fall back to instant switch (duration 0).
- If glitch effect fails to compile: fall back to hard cut behavior (skip glitch phase).
- Beat cut timing is resilient — invalid state (e.g., window_target = 0) defaults to 60s.
- All beat cut state resets on hot-reload (effects_dirty flag).

## [S8] Testing

- Unit tests for `BeatCutController` timing logic (cooldown, window, glitch phase transitions).
- Unit test for random mode selection (统计 distribution check over N calls).
- Integration test: verify `handle_preset_switch()` with duration 0 produces instant switch.
- Manual verification: run with `--hard-cuts` and `--glitch-cuts`, observe beat-synchronized cuts.
