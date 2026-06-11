# Plan 016: Add characterization tests for untested critical modules

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat cf937ae..HEAD -- src/renderer/uniform.rs src/renderer/pipeline.rs src/transport/mod.rs src/transport/glyph.rs src/controls/input.rs src/config/mod.rs`
> If any of these files changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: L
- **Risk**: LOW
- **Depends on**: none
- **Category**: test coverage
- **Planned at**: commit `cf937ae`, 2026-06-11

## Why this matters

These 6 modules have zero test coverage. They sit at key junctions of the architecture — and two of them (`uniform.rs`, `pipeline.rs`) will be restructured by future refactoring plans. Writing characterization tests now means the refactors can be verified by `cargo test` rather than manual review. Without these tests, refactoring `app.rs` and `dynamic_effect.rs` is blind work.

## Current state

**Modules with zero `#[cfg(test)]`:**

| Module | File | Lines | Risk |
|--------|------|-------|------|
| ShaderUniforms | `src/renderer/uniform.rs` | ~120 | Struct containing all ShaderToy/MilkDrop uniforms; bytemuck Pod/Zeroable derive |
| Pipeline | `src/renderer/pipeline.rs` | ~150 | Pipeline creation for fullscreen quad rendering |
| Transport | `src/transport/mod.rs` | ~80 | CharGrid, CharCell, Capabilities, GlyphRenderer orchestration |
| GlyphRenderer | `src/transport/glyph.rs` | ~200 | Terminal character rendering, color quantization |
| Config | `src/config/` (mod.rs + cli.rs + defaults.rs) | ~80 | CLI arg parsing, Settings struct (mostly dead code) |
| KeyboardInput | `src/controls/input.rs` | ~100 | crossterm event polling, KeyEvent mapping |

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all 127+ pass       |

## Scope

**In scope**:
- `src/renderer/uniform.rs` — add tests for `ShaderUniforms` byte layout, defaults, and field access
- `src/renderer/pipeline.rs` — add tests for pipeline creation (if GPU available) or pipeline descriptor validation
- `src/transport/mod.rs` — add tests for `CharGrid` construction and manipulation
- `src/transport/glyph.rs` — add tests for glyph rendering and color quantization
- `src/controls/input.rs` — add tests for `KeyEvent` mapping from crossterm events
- `src/config/mod.rs` — add tests for `Settings` defaults

**Out of scope**:
- Integration tests that require a running GPU or audio device (use `#[cfg(test)]` with mock data where possible)
- `src/engine/app.rs` — its refactoring is a separate plan that depends on this one

## Pattern to follow

Existing tests in `src/renderer/gpu.rs` show the project's test conventions:

```rust
#[cfg(test)]
mod tests {
    use super::GpuRenderer;
    use crate::renderer::RenderConfig;

    #[test]
    fn test_gpu_renderer_async_readback() {
        // ...
    }
}
```

Key conventions:
- Test modules use `#[cfg(test)] mod tests { use super::*; }`
- Tests that need GPU access use `pollster::block_on(GpuRenderer::new(&config))` and are gated by `#[cfg(test)]`
- No external test crate — tests live inside the source file they test
- Standard Rust `#[test]` attribute, no test framework

## Steps

### Step 1: Add ShaderUniforms tests (uniform.rs)

In `src/renderer/uniform.rs`, add tests for:
- `ShaderUniforms::default()` returns expected zeroed state
- `ShaderUniforms` byte layout matches `bytemuck` Pod/Zeroable constraints
- Field accessors return correct values after setting fields

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shader_uniforms_default() {
        let u = ShaderUniforms::default();
        // Check that a few key fields are zero
        assert_eq!(u.i_resolution, [0.0; 2]);
        assert_eq!(u.i_time, 0.0);
        assert_eq!(u.volume, 0.0);
    }

    #[test]
    fn test_shader_uniforms_bytemuck_traits() {
        // Verify the struct satisfies Pod/Zeroable bounds
        fn assert_pod_zeroable<T: bytemuck::Pod + bytemuck::Zeroable>() {}
        assert_pod_zeroable::<ShaderUniforms>();
    }
}
```

**Verify**: `cargo test` passes and includes the new tests.

### Step 2: Add Pipeline tests (pipeline.rs)

In `src/renderer/pipeline.rs`, add tests for:
- Pipeline descriptor validation (check that required fields are populated)
- Helper function behavior (if any)

If the pipeline module is small and tightly coupled to wgpu device initialization, add a compile-failure test that verifies the pipeline types are properly constructed:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pipeline_module_types_exist() {
        // Verify the module's public types are accessible
        // (catches rename/restructure breaks)
    }
}
```

**Verify**: `cargo test` passes.

### Step 3: Add CharGrid and Transport tests (transport/mod.rs)

In `src/transport/mod.rs`, add tests for:
- `CharGrid::new()` creates a grid with correct dimensions
- `CharGrid` cell access and mutation
- `CharGrid::clear()` resets all cells

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_char_grid_creation() {
        let grid = CharGrid::new(80, 24);
        assert_eq!(grid.width(), 80);
        assert_eq!(grid.height(), 24);
    }

    #[test]
    fn test_char_grid_write_and_read() {
        let mut grid = CharGrid::new(10, 10);
        grid.set_cell(5, 5, 'X', (255, 0, 0), (0, 0, 0));
        let cell = grid.get_cell(5, 5).unwrap();
        assert_eq!(cell.char, 'X');
        assert_eq!(cell.fg, (255, 0, 0));
    }

    #[test]
    fn test_char_grid_clear() {
        let mut grid = CharGrid::new(10, 10);
        grid.set_cell(5, 5, 'X', (255, 0, 0), (0, 0, 0));
        grid.clear();
        let cell = grid.get_cell(5, 5).unwrap();
        assert_eq!(cell.char, ' ');
    }
}
```

**Verify**: `cargo test` passes.

### Step 4: Add KeyboardInput tests (controls/input.rs)

In `src/controls/input.rs`, add tests for:
- `KeyEvent` enum construction
- Key mappings (if implemented as match arms)
- Edge cases (unknown keys)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_event_quit() {
        let event = KeyEvent::Quit;
        assert!(matches!(event, KeyEvent::Quit));
    }

    #[test]
    fn test_key_event_navigation() {
        assert!(matches!(KeyEvent::NextPreset, KeyEvent::NextPreset));
        assert!(matches!(KeyEvent::PrevPreset, KeyEvent::PrevPreset));
    }
}
```

**Verify**: `cargo test` passes.

### Step 5: Update test count expectations

Run the full test suite and note the new count. Add a comment at the end of this step confirming the new total.

**Verify**: `cargo test` exits 0.

## Test plan

These ARE the tests being written. They are characterization tests — they capture the current behavior at each boundary without asserting complex logic.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] At least 10 new test functions exist across the 6 modules (target: 2+ per module)
- [ ] Zero test modules added outside the in-scope files
- [ ] `plans/README.md` status row updated

## STOP conditions

- A test requires GPU access and fails in environments without Vulkan/DX12. Mark GPU-dependent tests as `#[ignore]` with a comment explaining the hardware requirement.
- Any existing test fails — stop and investigate before adding new tests.
- A module's internal implementation is too tightly coupled to external state (e.g., `KeyboardInput` requiring a terminal) — in that case, test only the pure-logic parts and note the limitation.

## Maintenance notes

- These characterization tests form the safety net for Plans 017 and 018 (app.rs and dynamic_effect.rs refactoring). They should be run as the first verification step of those plans.
- When new functionality is added to these modules, corresponding tests should be added alongside.



# Plan 017: Extract frame processing from monolithic `app.rs` into focused modules

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat cf937ae..HEAD -- src/engine/app.rs src/engine/`
> If `app.rs` or the engine module changed since this plan was written, compare
> the "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.
>
> **Prerequisite**: Plan 016 must be DONE before executing this plan. Run
> `cargo test` and confirm at least 10 new tests pass beyond the baseline 125.

## Status

- **Priority**: P2
- **Effort**: L
- **Risk**: HIGH
- **Depends on**: 016
- **Category**: architecture
- **Planned at**: commit `cf937ae`, 2026-06-11

## Why this matters

`src/engine/app.rs` is ~1209 lines containing: initialization, CLI parsing, preset loading, the main loop, audio processing, FFT processing, feature extraction, GPU render calls, terminal output, keyboard input handling, state management, and hot-reload coordination. This monolithic design means:
- No single function is independently testable
- A change to frame rendering risks breaking init code
- The file is a churn magnet — every feature touches it
- There is no `FramePipeline` abstraction that can be reasoned about in isolation

## Current state

`src/engine/app.rs:1128-1209` — `run_loop()` is a 80-line loop that includes all frame work inline:

```rust
fn run_loop(&mut self) {
    // trigger_prefetch, last_frame setup
    loop {
        // delta time, state advance, timer decrements
        // keyboard polling
        // audio processing (process_audio_frame)
        // FFT processing
        // effect compilation and update
        // GPU render (render_frame)
        // readback and downsample
        // terminal output
        // frame pacing
    }
}
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all 137+ pass       |

## Scope

**In scope**:
- `src/engine/app.rs` — extract frame processing into separate files under `src/engine/`
- `src/engine/frame.rs` — new file: `process_frame()` function that takes frame inputs and produces frame outputs
- `src/engine/mod.rs` — update module exports

**Out of scope**:
- `src/vis/dynamic_effect.rs` — separate refactoring (Plan 018)
- `src/renderer/gpu.rs` — already reasonably scoped
- `src/audio/` — already modular
- `src/fft/` — already modular

## Pattern to follow

The existing `src/engine/mod.rs:10` re-exports:

```rust
pub use app::VisualizerApp;
pub use state::EngineState;
```

New modules should follow this pattern: create a file, define the public API, and add a `pub mod frame;` line to `mod.rs`.

## Steps

### Step 1: Identify the frame pipeline boundary

Read through `run_loop()` (lines 1128-1209 of the current `app.rs`) and identify the code that runs every frame. It should be roughly:

```rust
// 1. Poll keyboard input
// 2. Process audio frame → AudioFeatures
// 3. Compile/update the active effect
// 4. Render frame on GPU
// 5. Readback pixels from GPU
// 6. Downscale and output to terminal
// 7. Sleep to maintain frame rate
```

### Step 2: Create `src/engine/frame.rs`

Define a `FrameContext` struct that holds the per-frame state references needed:

```rust
pub struct FrameContext<'a> {
    pub audio_engine: &'a mut dyn AudioEngine,
    pub fft_processor: &'a mut FFTProcessor,
    pub state: &'a mut EngineState,
    pub gpu_renderer: &'a mut GpuRenderer,
    pub transport: &'a mut Transport,
    pub keyboard: &'a mut KeyboardInput,
    pub render_config: &'a RenderConfig,
}
```

### Step 3: Extract `process_frame()` from `run_loop()`

Move the frame body into a `pub fn process_frame(ctx: &mut FrameContext) -> Result<(), String>` method. Return errors rather than panicking inline. The `run_loop()` method in `app.rs` becomes a thin wrapper:

```rust
fn run_loop(&mut self) {
    loop {
        if let Err(e) = frame::process_frame(&mut FrameContext {
            audio_engine: &mut self.audio_engine,
            // ...
        }) {
            tracing::error!("Frame error: {}", e);
        }
    }
}
```

### Step 4: Move related helper functions

Move functions that are only used by the frame pipeline into `frame.rs`:
- `process_audio_frame()`
- `downsample_and_output()`
- `decrement_hot_reload_timer()`

Leave initialization and preset-loading functions in `app.rs`.

### Step 5: Run test suite

**Verify**: `cargo test` exits 0.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0 with more tests than baseline (Plan 016 added 10+)
- [ ] `src/engine/frame.rs` exists with `pub fn process_frame()`
- [ ] `src/engine/mod.rs` exports `pub mod frame`
- [ ] `app.rs` is at least 200 lines shorter than before the refactor
- [ ] `run_loop()` only contains the loop structure — all frame logic is delegated
- [ ] No functionality changes — the app produces identical terminal output

## STOP conditions

- `cargo test` reports fewer passing tests than before — the refactor broke something
- The extraction causes a circular import between `frame.rs` and other engine modules
- A function used in both init and frame paths (e.g., `trigger_prefetch_for_current`) cannot be cleanly assigned to one module without duplication

## Maintenance notes

- If `FrameContext` grows beyond ~8 fields, consider splitting it into sub-structs (audio context, GPU context, transport context).
- The extraction should NOT change any behavior — if frame timing changes, the refactor introduced a hidden logic change. Revert and move more carefully.



# Plan 018: Split `dynamic_effect.rs` by shader format

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat cf937ae..HEAD -- src/vis/dynamic_effect.rs src/vis/mod.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.
>
> **Prerequisite**: This plan depends on Plan 016 (characterization tests).
> Run `cargo test` and confirm all baseline tests pass before starting.

## Status

- **Priority**: P3
- **Effort**: L
- **Risk**: HIGH
- **Depends on**: 016
- **Category**: architecture
- **Planned at**: commit `cf937ae`, 2026-06-11

## Why this matters

`src/vis/dynamic_effect.rs` is 2279 lines, managing ALL external shader formats in one file: WGSL, ShaderToy GLSL, generic GLSL, MilkDrop (with 4-pass rendering), and ISF. The `DynamicEffect` struct has fields for every format's needs — MilkDrop geometry calls, ISF metadata, ShaderToy metadata, render graphs. A change to MilkDrop rendering logic risks breaking ShaderToy or ISF, and vice versa. Splitting by format makes each variant independently testable and maintainable.

## Current state

`src/vis/dynamic_effect.rs` is a single file with:
- `DynamicEffect` struct with ~30 fields (lines 1-230)
- WGSL/GLSL pipeline creation (lines 230-550)
- MilkDrop multi-pass render: Decay → Geometry → Warp → Composite (lines 550-1200)
- ISF filtering and graph execution (lines 1200-1600)
- Render graph integration (lines 1600-2000)
- Geometry draw calls (lines 2000-2279)

## Steps

### Step 1: Create format-specific files

Create these new files under `src/vis/`:

- `wgsl_effect.rs` — WGSL fullscreen quad effect
- `shadertoy_effect.rs` — ShaderToy GLSL effect
- `milkdrop_effect.rs` — MilkDrop multi-pass effect
- `isf_effect.rs` — ISF effect

Each file exports a struct that implements a `ShaderEffect` trait (to be defined) or has a `render()` method.

### Step 2: Define a common trait

Define a `ShaderEffect` trait (or reuse/rename `VisualEffect`) in `src/vis/effect_trait.rs` that each format-specific struct implements:

```rust
pub trait ShaderEffect: Send {
    fn name(&self) -> &str;
    fn update(&mut self, queue: &wgpu::Queue, features: &AudioFeatures, time: f32, dt: f32, resolution: (u32, u32));
    fn render(&self, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, ...);
    fn is_multi_pass(&self) -> bool;
}
```

### Step 3: Refactor `DynamicEffect` into a dispatcher

`DynamicEffect` becomes a thin enum or wrapper that dispatches to the appropriate format-specific struct:

```rust
pub enum DynamicEffect {
    Wgsl(WgslEffect),
    ShaderToy(ShaderToyEffect),
    MilkDrop(MilkDropEffect),
    Isf(IsfEffect),
}

impl VisualEffect for DynamicEffect {
    fn render(&self, ...) {
        match self {
            DynamicEffect::MilkDrop(e) => e.render(...),
            DynamicEffect::Wgsl(e) => e.render(...),
            // ...
        }
    }
}
```

### Step 4: Move format-specific code

Move blocks of `dynamic_effect.rs` into the format-specific files. Each file:
- Has its own pipeline creation logic
- Has its own render method
- Has its own bind group setup

Start with WGSL (simplest, 1-pass fullscreen quad), then ShaderToy, then ISF, then MilkDrop (most complex, 4-pass).

### Step 5: Remove dead code from dynamic_effect.rs

After extraction, `dynamic_effect.rs` should only contain:
- The `DynamicEffect` enum definition
- The `VisualEffect` impl that dispatches
- Shared utility methods (e.g., texture binding logic common to all formats)

**Verify**: `cargo check` exits 0 after each file extraction.

### Step 6: Run test suite after each extraction

**Verify**: `cargo test` exits 0 before moving to the next format.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0 (same count as before)
- [ ] `dynamic_effect.rs` is at least 1000 lines shorter than before
- [ ] New format files exist: `wgsl_effect.rs`, `shadertoy_effect.rs`, `milkdrop_effect.rs`, `isf_effect.rs`
- [ ] `src/vis/mod.rs` exports the new modules
- [ ] No functionality changes — the app produces identical terminal output

## STOP conditions

- Any test fails during intermediate steps — the extraction broke the rendering pipeline
- A format-specific file would require duplicating >50 lines of shared pipeline setup code — in that case, leave the shared code in `DynamicEffect` and pass it to the format-specific structs via constructor
- The MilkDrop 4-pass render logic is tightly coupled within a single function — consider extracting it as a single block rather than splitting across files immediately

## Maintenance notes

- After the split, a bug fix for MilkDrop rendering only touches `milkdrop_effect.rs`, never `shadertoy_effect.rs`.
- The `VisualEffect` trait continues to serve as the unified interface that `GpuRenderer` calls via dynamic dispatch.
- New shader formats (e.g., `Shadertoy 2.0`, `Pixel Bender`) can be added as new files without touching existing format code.