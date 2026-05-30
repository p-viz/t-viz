# Testing

**Last updated:** 2026-05-29

## Test Framework

**Runner:** Cargo's built-in `#[test]` framework (no external test runner dependency).

**Assertion Library:** Standard Rust `assert!`, `assert_eq!`, `assert_ne!` macros.

**Configuration:** No `tests/` directory — all tests are inline `#[cfg(test)] mod tests { }` blocks.

**Run Commands:**
```bash
cargo test              # Run all tests
cargo test -- --nocapture  # Run with stdout visible
cargo test <name>       # Run a specific test by name filter
cargo test --release    # Run tests in release mode (used for GPU-dependent tests)
```

## Test File Organization

**Location:** Tests are co-located with the source file they test, inside `#[cfg(test)] mod tests { use super::*; }`.

**No integration test directory** (`tests/`) exists. All testing is unit-test style.

**Test Module Structure:**
```
src/shaders/shadertoy.rs     → #[cfg(test)] mod tests { ... }
src/shaders/milkdrop.rs      → #[cfg(test)] mod tests { ... }
src/shaders/math_engine.rs   → #[cfg(test)] mod tests { ... }
src/shaders/hot_reload.rs    → #[cfg(test)] mod tests { ... }
src/shaders/isf.rs           → #[cfg(test)] mod tests { ... }
src/shaders/loader.rs        → #[cfg(test)] mod tests { ... }
src/shaders/error_log.rs     → #[cfg(test)] mod tests { ... }
src/fft/bands.rs             → #[cfg(test)] mod tests { ... }
src/renderer/texture.rs      → #[cfg(test)] mod tests { ... }
src/transport/info_bar.rs    → #[cfg(test)] mod tests { ... }
src/vis/effect_registry.rs   → #[cfg(test)] mod tests { ... }
```

**Files with no tests:** `src/main.rs`, `src/lib.rs`, `src/config/settings.rs`, `src/config/mod.rs`, `src/controls/mod.rs`, `src/controls/input.rs`, `src/audio/mod.rs`, `src/audio/player.rs`, `src/audio/loader.rs`, `src/audio/seek.rs`, `src/engine/mod.rs`, `src/engine/state.rs`, `src/fft/mod.rs`, `src/fft/processor.rs`, `src/fft/eq_bins.rs`, `src/fft/features.rs`, `src/renderer/mod.rs`, `src/renderer/gpu.rs`, `src/renderer/pipeline.rs`, `src/renderer/uniform.rs`, `src/transport/mod.rs`, `src/transport/convert.rs`, `src/transport/grid.rs`, `src/transport/glyphs.rs`, `src/transport/output.rs`, `src/transport/capabilities.rs`, `src/vis/mod.rs`, `src/vis/equaliser_bars.rs`, `src/vis/spectrogram.rs`, `src/vis/glitch.rs`, `src/vis/dynamic_effect.rs`, `src/vis/effect_trait.rs`.

## Test Count

**Total test functions:** 66 across 11 test modules.

| Module | Test Count | File |
|--------|-----------|------|
| shaders/shadertoy.rs | 27 | `src/shaders/shadertoy.rs` |
| shaders/isf.rs | 9 | `src/shaders/isf.rs` |
| shaders/hot_reload.rs | 7 | `src/shaders/hot_reload.rs` |
| shaders/milkdrop.rs | 6 | `src/shaders/milkdrop.rs` |
| shaders/math_engine.rs | 4 | `src/shaders/math_engine.rs` |
| shaders/error_log.rs | 4 | `src/shaders/error_log.rs` |
| vis/effect_registry.rs | 3 | `src/vis/effect_registry.rs` |
| transport/info_bar.rs | 3 | `src/transport/info_bar.rs` |
| shaders/loader.rs | 1 | `src/shaders/loader.rs` |
| fft/bands.rs | 1 | `src/fft/bands.rs` |
| renderer/texture.rs | 1 | `src/renderer/texture.rs` |

## Test Structure

**Suite Organization:**
Each test module follows the same pattern:
```rust
#[cfg(test)]
mod tests {
    use super::*;   // Import parent module items

    #[test]
    fn test_feature_x() {
        // Setup
        // Execute
        // Assert
    }
}
```

**Naming Convention:**
- Test function names are `snake_case` prefixed with `test_`.
- Names describe what's being tested: `test_is_preset_file`, `test_compute_band_energy_decoupled`, `test_scroll_text_truncates_long_text`.

**Pattern:**
- Most tests follow Arrange-Act-Assert.
- Inline test data is defined as `const` strings or literals at the top of the test module.
- No test fixtures, setup/teardown functions, or test parameterization.

## Mocking

**Mocking Framework:** None. The codebase does not use mock objects.

**What happens instead:**
- Pure functions are tested in isolation with crafted inputs (e.g., `test_is_preset_file` passes path objects).
- GPU-dependent tests use conditional execution: they check for GPU availability at runtime and skip if unavailable.
  ```rust
  if !has_gpu { return; }
  ```
- State-based tests operate on structs directly without mocking (e.g., `test_error_state_management` in `hot_reload.rs` creates an `EngineState` directly).

**Minimal mock structs:**
- `effect_registry.rs` defines a private `DummyEffect` struct implementing `VisualEffect` with no-op methods.
  ```rust
  struct DummyEffect { name: String }
  impl VisualEffect for DummyEffect { ... }
  ```

## Fixtures and Factories

**No fixture files or factory functions** are used. Test data is defined inline using:
- String literals for GLSL shader code
- Direct struct construction for state objects
- Temporary directories (e.g., `std::env::temp_dir()`) for filesystem tests

**Location:** All test data is in the test module itself, not in external files.

## Coverage

**Requirements:** No coverage tool or threshold is configured. No `.codecov.yml`, `tarpaulin` config, or similar found.

**View Coverage:**
```bash
cargo tarpaulin           # If installed, coverage report
```

## Test Types

**Unit Tests (66 tests):**
- Pure logic tests for shader transpilation, parsing, and compatibility checking.
- State management tests for `EngineState` error handling, effect registry LRU behavior.
- Scrolling text rendering math.

**Integration Tests:**
- Some tests are hybrid unit/integration — they invoke the full shader compilation pipeline (GPU-requiring tests in `loader.rs` and `milkdrop.rs`).
- These tests either skip if no GPU is available or test via `pollster::block_on` with an actual `wgpu` device.

**E2E Tests:** Not used.

## Common Patterns

**Pure Function Tests:**
```rust
#[test]
fn test_is_preset_file() {
    assert!(is_preset_file(Path::new("shader.glsl")));
    assert!(!is_preset_file(Path::new("shader.rs")));
    assert!(!is_preset_file(Path::new("no_extension")));
}
```

**State Mutation Tests:**
```rust
#[test]
fn test_error_state_management() {
    let state = test_state();
    {
        let mut s = state.lock().unwrap();
        s.last_hot_reload_error = Some("test error".to_string());
        s.hot_reload_error_frames_remaining = 120;
        assert_eq!(s.last_hot_reload_error, Some("test error".to_string()));
    }
}
```

**GPU-conditional Tests:**
```rust
#[test]
fn test_milk_presets_compilation() {
    let dir = Path::new("presets/milk");
    if !dir.exists() { return; }
    let (device, queue, has_gpu) = pollster::block_on(async { ... });
    if !has_gpu { return; }
    // ... actual test logic
}
```

**Floating Point Comparison:**
```rust
assert!((aspectx - 0.75).abs() < 1e-6);
assert_eq!(energies.bass_rel, 1.6); // Uses exact f32 comparison in some cases
```

**String Contains Assertion:**
```rust
assert!(wgsl.contains("fn fs_main("));
assert!(!preamble.contains("uniform sampler2D"));
```

**Result Assertion:**
```rust
let result = transpile_preset(GLSL_SHADER);
assert!(result.is_ok(), "Transpile failed: {:?}", result.err());
```

## Testing Gaps

- **Core audio engine** (`src/audio/player.rs`, `src/audio/loader.rs`, `src/audio/seek.rs`, `src/audio/mod.rs`) has no tests.
- **Engine orchestration** (`src/engine/state.rs`, `src/engine/mod.rs`) has no tests, though state logic is exercised via shader/reload tests.
- **GPU renderer** (`src/renderer/gpu.rs`, `src/renderer/pipeline.rs`, `src/renderer/uniform.rs`, `src/renderer/mod.rs`) has no dedicated tests (only `texture.rs` has one).
- **Transport/terminal output** (`src/transport/*.rs` except `info_bar.rs`) has no tests.
- **FFT processing** (`src/fft/processor.rs`, `src/fft/eq_bins.rs`, `src/fft/features.rs`) has no tests.
- **All config, controls, visual effects** (`equaliser_bars.rs`, `spectrogram.rs`, `glitch.rs`, `dynamic_effect.rs`) have no tests.

---

*Testing analysis: 2026-05-29*
