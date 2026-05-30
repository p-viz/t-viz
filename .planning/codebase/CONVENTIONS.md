# Coding Conventions

**Last updated:** 2026-05-29

## Code Style

**Language:** Rust, edition 2024 (`edition = "2024"` in `Cargo.toml`).

**Formatting:**
- No `rustfmt.toml` or `clippy.toml` found — standard `rustfmt` defaults assumed.
- No linting configuration detected (no `.cargo/config.toml` override).

**Line lengths and structure:**
- Functions range from 1-liners (`src/config/settings.rs`) to very large (`src/main.rs` at 1084 lines, `src/shaders/transpile.rs` at 792 lines, `src/shaders/math_engine.rs` at 1702 lines).
- Large monolithic functions are present in `src/main.rs` (e.g., the main loop and preset loading logic is a single continuous block within `catch_unwind`).
- Complex parsing/transpilation functions use character-level iteration with state machines (`src/shaders/transpile.rs`).

## Naming Conventions

**Files:**
- `snake_case.rs` for all Rust source files. Examples: `eq_bins.rs`, `effect_registry.rs`, `hot_reload.rs`.
- Module files use `mod.rs` pattern (e.g., `src/fft/mod.rs`, `src/vis/mod.rs`).

**Functions:**
- `snake_case` for all function names: `scan_audio_files`, `parse_m3u`, `pixels_to_grid`, `write_error_entry`.

**Types:**
- `PascalCase` for structs, enums, and traits: `EngineState`, `BandEnergy`, `BeatDetector`, `VisualEffect`, `ShaderFormat`, `KeyEvent`.
- Enum variants are `PascalCase`: `AppState::Playing`, `ShaderFormat::GlslShaderToy`, `TransitionSpeed::Standard`.

**Constants:**
- `SCREAMING_SNAKE_CASE`: `FFT_SIZE`, `NUM_EQ_BINS`, `DEFAULT_MUSIC_FOLDER`.

**Variables:**
- `snake_case` for local variables and function parameters.
- Single-letter variables used in shader transpilation loops (`i`, `n`, `idx`).

**Public API:**
- Modules re-export key types via `pub use` in their `mod.rs`. Example in `src/fft/mod.rs`:
  ```rust
  pub use processor::FFTProcessor;
  pub use features::AudioFeatures;
  pub use eq_bins::{EqBinCenters, FFT_SIZE, NUM_EQ_BINS};
  ```
- `src/lib.rs` exports all modules as `pub mod` for test access.

## Design Patterns

### Struct-with-impl Pattern
All major components follow the standard Rust pattern of a struct with an `impl` block containing methods:
```rust
pub struct AudioEngine { ... }
impl AudioEngine {
    pub fn new() -> Self { ... }
    pub fn load(...) -> Result<...> { ... }
}
```

### Default Implementations
Structs that have sensible defaults implement `Default` by delegating to `new()`:
```rust
impl Default for Engine { fn default() -> Self { Self::new() } }
```

### Builder Pattern for AudioFeatures
`AudioFeatures` uses a builder-style chain of `with_*` methods:
```rust
let mut features = AudioFeatures::from_band_energy(&bands_energy)
    .with_bins(bins)
    .with_waveform(waveform)
    .with_i_audio_level(rms_l, rms_r)
    .with_i_date(i_date);
```

### Trait-based Polymorphism
Visual effects use a `VisualEffect` trait (`src/vis/effect_trait.rs`) with implementations in:
- `src/vis/equaliser_bars.rs` — built-in equaliser bars effect
- `src/vis/spectrogram.rs` — built-in spectrogram effect
- `src/vis/glitch.rs` — built-in glitch effect
- `src/vis/dynamic_effect.rs` — wraps externally loaded shaders as effects

### Effect Registry
`EffectRegistry` at `src/vis/effect_registry.rs` manages a cache of effects with LRU eviction (max 10 entries).

### GPU Crossfade
Preset transitions use a crossfade architecture (`src/renderer/gpu.rs` `CrossfadeState`) with configurable speed (Slow/Standard/Fast via `TransitionSpeed`).

### Error Types
Custom error enums with `Display` + `Debug` + `Error` trait implementations:
```rust
pub enum GpuError {
    NoAdapter,
    DeviceRequestFailed(wgpu::RequestDeviceError),
    Other(String),
}
impl std::error::Error for GpuError {}
impl From<wgpu::RequestDeviceError> for GpuError { ... }
```

Other error types: `AudioError`, `PlayerError`, `SeekError`.

### Thread Safety
- `Arc<Mutex<T>>` is used for shared mutable state between threads: `Arc<Mutex<EngineState>>`, `Arc<Mutex<Vec<f32>>>`, `Arc<Mutex<Option<EffectRegistry>>>`.
- The `VisualEffect` trait requires `Send` bounds.
- `catch_unwind(AssertUnwindSafe(...))` wraps the entire main loop.

### Module Organization
Each subsystem follows this structure:
```
src/<subsystem>/
  mod.rs    — re-exports, module declarations, top-level types
  *.rs      — implementation files
```

### Test Module Layout
Tests are co-located in the source file they test, inside `#[cfg(test)] mod tests { ... }`. No separate test files or `tests/` integration test directory.

## Error Handling

**Strategy:** Use `Result<T, E>` with custom error enums for fallible operations. Use `eprintln!` for user-facing errors in `main.rs`, and `tracing::error!` / `tracing::warn!` for diagnostic logging throughout.

**Result Types:** Functions return `Result<_, String>` for convenience in many shader/loader paths. More structured errors use custom enums (`GpuError`, `AudioError`, `PlayerError`, `SeekError`).

**Panics:**
- `unwrap()` is used sparingly but appears in `build.rs`, some test helpers, and places where failure is unexpected.
- `expect()` with descriptive messages is used in `FFTProcessor` pre-allocated buffer access.
- `assert!()` in production code (not just tests) in `src/fft/processor.rs:26` to validate FFT size is power of two.

**Tracing-based Logging:**
- `tracing` crate with `tracing-subscriber` (env-filter) for structured logging.
- Log levels: `error!` for failures, `warn!` for recoverable issues/deprecations, `info!` for state changes.
- Initialized in `main()` via:
  ```rust
  tracing_subscriber::fmt()
      .with_writer(std::io::stderr)
      .with_env_filter(EnvFilter::from_default_env())
      .init();
  ```

**Pattern for fallible operations:**
```rust
match fallible_operation() {
    Ok(value) => { /* use value */ }
    Err(e) => {
        tracing::error!("Descriptive message: {}", e);
        return; // or continue, or break 'running
    }
}
```

**Or-with-else pattern for Optional state:**
```rust
self.player
    .as_mut()
    .ok_or_else(|| PlayerError::Config("no audio loaded".to_string()))?
    .play()
```

**Error file logging:**
- `src/shaders/error_log.rs` writes `shader-errors.log` next to the binary for shader compatibility errors.

## Comments

**Doc comments (`///`):** Used extensively on public structs and methods. Include parameter documentation with `# Arguments` sections and descriptions of return values.

**Regular comments (`//`):** Used for implementation notes, edge case explanations, cross-references to requirements (e.g., `// WR-03`, `// CTRL-03`, `// PRES-01`, `// FIX CR-01`).

**No TODO/FIXME comments** found in the codebase.

## Logging

**Framework:** `tracing` 0.1 with `tracing-subscriber` 0.3.

**Patterns:**
- `tracing::info!(...)` — state transitions, initialization milestones, preset switching
- `tracing::warn!(...)` — deprecated options, recoverable errors, skipped presets
- `tracing::error!(...)` — operation failures, initialization failures
- Logs go to stderr, configured in `main.rs`.

## Imports

**Organization:** Standard library imports first, then external crates, then crate-internal modules. No blank-line separators observed between groups:
```rust
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ringbuf::HeapRb;
use crate::audio::{AudioEngine, AudioFormat};
```

## Module Exports

**Barrel pattern:** Each subsystem's `mod.rs` re-exports key public types with `pub use`. The top-level `src/lib.rs` declares all modules as `pub mod` for test access.

---

*Convention analysis: 2026-05-29*
