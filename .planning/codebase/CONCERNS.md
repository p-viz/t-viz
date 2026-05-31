# Codebase Concerns

**Analysis Date:** 2026-05-29

## Technical Debt

### 1. Excessive `unwrap()` Usage in Production Code

- **Issue:** Hundreds of `.unwrap()` calls throughout the production codebase (not limited to tests). These will cause runtime panics if any `Result` or `Option` returns an unexpected value.
- **Files:**
  - `src/main.rs` — 18+ `.unwrap()` calls (lines 469, 495, 903, 928, 936, etc.)
  - `src/renderer/gpu.rs` — 6+ `.unwrap()` calls (lines 219, 247, 259, 263, 267, 271, etc.)
  - `src/vis/dynamic_effect.rs` — 50+ `.unwrap()` calls in production methods
  - `src/vis/spectrogram.rs` — 9+ `.unwrap()` calls
  - `src/vis/equaliser_bars.rs` — 6+ `.unwrap()` calls
  - `src/shaders/hot_reload.rs` — 5+ `.unwrap()` calls (lines 435, 444, 457, 466, 489)
  - `src/shaders/loader.rs` — `.unwrap()` in test code (388-389)
  - `src/audio/player.rs` — 8+ `.unwrap()` calls in production code
  - `src/vis/effect_registry.rs` — line 252: `.unwrap()` on thread spawn
  - `src/vis/glitch.rs` — 4+ `.unwrap()` calls
- **Impact:** Any unexpected error (e.g., GPU device lost, mutex poisoned, missing texture) triggers a panic instead of a graceful error. This can leave the terminal in a broken state (alternate screen not restored).
- **Fix approach:** Replace with `?` propagation, `.unwrap_or_else()`, or `match` statements. Add proper error context. Focus first on GPU and mutex operations where failure modes are most likely.

### 2. Mutex Poisoning Risk

- **Issue:** `self.effects.lock().unwrap()` is called in many places without handling mutex poisoning. If any code panics while holding any of these mutexes, all subsequent `lock()` calls will panic.
- **Files:**
  - `src/renderer/gpu.rs` — all `self.effects.lock()` calls use `.unwrap()`
  - `src/main.rs` — all `fft_buf.lock()` and `shared_state.lock()` calls use `.unwrap()`
  - `src/audio/player.rs` — all `loaded.lock()` and `rb.lock()` calls use `.unwrap()`
  - `src/shaders/hot_reload.rs` — `self.state.lock()` and `self.effects.lock()` use `.unwrap()`
- **Impact:** A single panic in any thread holding a mutex permanently disables that mutex, crashing the application on the next access.
- **Fix approach:** Use `.lock().unwrap_or_else(|e| e.into_inner())` (poison recovery) or handle the error gracefully via `?` or `map_err`.

### 3. Build Script Path Traversal Fragility

- **Issue:** `build.rs` uses `.parent().unwrap().and_then(|p| p.parent()).and_then(|p| p.parent()).unwrap()` to compute the output directory for presets. This chain is extremely brittle and assumes a specific directory depth that may break with different build systems or `--out-dir` specifications.
- **File:** `build.rs` lines 6-11
- **Impact:** Fails silently (the `.unwrap()` panics) if the out-dir structure doesn't match expectations. New contributors or CI environments may fail with an unhelpful error.
- **Fix approach:** Use `std::env::var("CARGO_MANIFEST_DIR")` to compute relative paths directly, or use `std::path::Path::join()` from a known base.

### 4. `.gitignore` Ignores `presets/` Directory

- **Issue:** The `.gitignore` contains an entry for `presets`, which matches the `presets/` directory containing all ShaderToy, MilkDrop, and ISF presets. If a new clone is made, the presets may not be included (depending on initial commit timing). However, the file tree shows they are currently committed, suggesting they were tracked before the gitignore rule was added.
- **File:** `.gitignore` line 3
- **Impact:** New preset files added to `presets/` will not be tracked by git. Contributors may add presets that don't get committed, or the `build.rs` copy step may fail because the directory doesn't exist.
- **Fix approach:** Change `.gitignore` entry from `presets` to `/music` or `music/` (keep ignoring music files) and remove the presets exclusion, or add `!/presets/*` after the ignore rule.

### 5. Massive Monolithic Files with High Complexity

- **Issue:** Several files exceed 500 lines and contain deeply nested logic, making them hard to maintain and test.
- **Files:**
  - `src/shaders/math_engine.rs` — 1702 lines (expression evaluator, MilkDrop math)
  - `src/vis/dynamic_effect.rs` — 1231 lines (GPU pipeline creation, bind groups, rendering)
  - `src/shaders/milkdrop.rs` — 974 lines (HLSL→GLSL translation, preset parsing)
  - `src/shaders/transpile.rs` — 792 lines (GLSL→WGSL transpilation pipeline)
  - `src/shaders/shadertoy.rs` — 789 lines (ShaderToy transpilation, preamble injection)
  - `src/shaders/isf.rs` — 635 lines (ISF format support)
  - `src/shaders/loader.rs` — 447 lines (shader discovery and loading)
  - `src/renderer/gpu.rs` — 618 lines (GPU rendering orchestration)
  - `src/main.rs` — 1084 lines (application entry point and main loop)
- **Impact:** High cognitive load for changes, difficulty understanding control flow, increased risk of regression.
- **Fix approach:** Extract independent subsystems (e.g., `main.rs` main loop into a separate loop module, `dynamic_effect.rs` pipeline creation into helpers, `math_engine.rs` into smaller evaluator modules).

### 6. Regex Compiled at Every Function Call

- **Issue:** Many functions compile `regex::Regex` instances on every invocation instead of using `lazy_static!` or `OnceLock`.
- **Files:**
  - `src/shaders/milkdrop.rs` — ~30 Regex instances created per call (lines 500-669)
  - `src/shaders/transpile.rs` — Regex created inside `preprocess_for_naga()`, `replace_texture_calls()`, `postprocess_wgsl()`, `resolve_sampler2d_parameters()`
  - `src/shaders/isf.rs` — Regex created inside `extract_isf_block()`, `inject_isf_uniforms()` (lines 58, 65, etc.)
  - `src/shaders/shadertoy.rs` — ~5 Regex instances created per call
- **Impact:** Each shader file load or hot-reload event incurs unnecessary regex compilation overhead. For presets with complex shaders, this adds measurable latency.
- **Fix approach:** Move regex to `OnceLock` or `std::sync::LazyLock` statics.

### 7. Redundant Mutex Locking on FFT Buffer

- **Issue:** In `src/main.rs` lines 903, 928, and 936, the FFT buffer (`fft_buf`) is locked three separate times within a single frame, each time acquiring and releasing the mutex. This is wasteful and creates unnecessary contention.
- **File:** `src/main.rs` lines 900-936
- **Impact:** Small but avoidable performance overhead. On slower systems, triple-locking may accumulate latency.
- **Fix approach:** Lock once, extract all needed data, then drop the guard.

### 8. No Tests for Audio Engine/Player Core Logic

- **Issue:** The `src/audio/` module (loader + player + seek, totaling ~1042 lines) has no unit tests. The decode thread, resampling logic, and seek operations are entirely untested.
- **Files:** `src/audio/player.rs` (633 lines), `src/audio/loader.rs` (237 lines), `src/audio/seek.rs` (34 lines)
- **Impact:** Audio playback failures (decode errors, seek misses, buffer underruns) are caught only at runtime. No regression safety net.
- **Fix approach:** Add unit tests for `decode_packet_to_f32()`, `SeekTarget` logic, and resampler initialization. Add integration tests with small WAV test fixtures.

### 9. Hardcoded 60fps Frame Limiter

- **Issue:** Frame time limiter in `src/main.rs` line 1069 uses hardcoded `16666` microseconds (60fps), ignoring the CLI `--refresh-rate` setting.
- **File:** `src/main.rs` line 1069
- **Impact:** Setting `--refresh-rate 30` does not actually change the render loop speed. The GPU renderer runs at 60fps regardless.
- **Fix approach:** Compute `target_frame_time` from the parsed `refresh_rate` CLI value.

### 10. Preset Cache Limited to 10 Entries

- **Issue:** The `EffectRegistry` cache (LRU) has a hard limit of 10 compiled effects. Users with more than 10 presets experience repeated on-demand compilation when cycling through them.
- **Files:**
  - `src/vis/effect_registry.rs` lines 84-86, 154-156, 234-236, 271-273 (all use hardcoded `> 10` limit)
- **Impact:** Preset switching beyond the cache size causes GPU pipeline recompilation, introducing visual stutter and frame drops.
- **Fix approach:** Make cache size configurable or dynamically sized based on total preset count.

## Known Bugs

### 1. Preset Directory in `.gitignore` But Required at Runtime

- **Symptoms:** If the `presets/` directory is missing (e.g., fresh clone with `.gitignore` blocking it), the application silently skips loading external presets (line 500) and runs with only built-in ones. User gets no visible error.
- **Files:** `.gitignore` line 3; `src/main.rs` lines 499-501
- **Trigger:** Cloning the repo without presets tracked.
- **Workaround:** Manually copy presets or create the directory.
- **Severity:** Medium — degrades experience silently.

### 2. Terminal Not Restored on Panic

- **Symptoms:** If any `unwrap()` panics inside the `catch_unwind` block in `main.rs`, the panic is caught and `KeyboardInput::cleanup()` runs. But if a panic occurs **outside** `catch_unwind` (e.g., in mutex operations before the main loop), the terminal alternate screen is left active, requiring `reset` command.
- **Files:** `src/main.rs` lines 573-1075, 1078-1080
- **Trigger:** GPU device lost, file I/O errors during initialization, mutex poisoning before main loop.
- **Workaround:** Run `reset` in terminal.
- **Severity:** Medium — user-facing UX problem.

### 3. Seek Operations Do Not Reset Frame Timer

- **Symptoms:** When seeking forward/backward via keyboard (lines 742-760), `state.elapsed` is updated but the GPU elapsed time (`time_secs` in `render_frame`) is derived from `state.elapsed` which uses frame delta accumulation, not actual audio position. After seek, visual time jumps discontinuously.
- **Files:** `src/main.rs` lines 748-760
- **Trigger:** Seeking during playback.
- **Workaround:** None, minor visual glitch.
- **Severity:** Low — cosmetic only for time-dependent shaders.

### 4. `previous_track()` Double-Tap Logic Skips First Track

- **Symptoms:** The `previous_track()` method (line 347) requires a double-tap within 500ms to actually go to the previous track. A single tap always returns the current track. When already at index 0, double-tap wraps to last track, which may not be intuitive.
- **File:** `src/engine/state.rs` lines 347-368
- **Trigger:** User presses "previous track" key once expecting to go to previous track.
- **Workaround:** Double-tap quickly.
- **Severity:** Low — design choice but surprising UX.

## Security Considerations

### 1. Expression Evaluator Exposes Arbitrary Computation

- **Issue:** The `MathEngine` uses `evalexpr` crate to evaluate MilkDrop expressions. The expressions come from `.milk` preset files which are user-provided third-party content. `evalexpr` supports function calls that could be abused to create denial-of-service (infinite loops, excessive memory allocation) via carefully crafted preset files.
- **Files:** `src/shaders/math_engine.rs` — uses `evalexpr::*` throughout
- **Current mitigation:** None. Expressions are evaluated as-is from preset files.
- **Recommendations:** Add expression complexity limits (max operations, recursion depth, etc.). Validate expression length before evaluation.

### 2. No Input Sanitization for Shader Source Files

- **Issue:** Shader source files (`.glsl`, `.wgsl`, `.fs`, `.milk`) are read and transpiled/compiled without any validation for potentially malicious content. A crafted shader could exploit Naga compiler bugs or cause GPU timeouts.
- **Files:** `src/shaders/loader.rs` (all), `src/shaders/transpile.rs` (all)
- **Current mitigation:** `catch_unwind` wraps effect initialization to catch panics. Shader compilation errors are caught by wgpu.
- **Recommendations:** Add file size limits. Consider sandboxing shader compilation. Monitor for GPU timeout errors.

### 3. Global Mutable State via `OnceLock<Mutex<HashMap>>`

- **Issue:** `get_gmegabuf()` in `src/shaders/math_engine.rs` (lines 5-9) provides a global, mutable singleton map accessible to all preset evaluations simultaneously. There is no isolation between presets — a malicious preset could read/write another preset's state.
- **File:** `src/shaders/math_engine.rs` lines 5-9
- **Current mitigation:** The Mutex prevents data races but not data corruption between presets.
- **Recommendations:** Clear or namespace the global buffer per preset session. Consider thread-local storage instead.

## Performance Issues

### 1. GPU Readback Synchronization Blocks Main Loop

- **Issue:** `readback_pixels()` in `src/renderer/gpu.rs` (lines 592-617) calls `device.poll(wgpu::Maintain::Wait)` which blocks the main thread until GPU readback completes. This creates a synchronous stall on every frame.
- **File:** `src/renderer/gpu.rs` lines 592-617
- **Impact:** Terminal framerate is coupled to GPU readback latency. At low GPU performance, the entire rendering pipeline stalls.
- **Fix approach:** Use double-buffered readback with async mapping, or separate readback into a background thread.

### 2. Full Resolution Rendering for Terminal Output

- **Issue:** GPU renders at the configured `--resolution` (default 320x240) which is then downsampled to the terminal grid. For low terminal character counts (e.g., 80x24), rendering 320x240 pixels and downsampling is wasteful.
- **File:** `src/main.rs` lines 395-403
- **Impact:** GPU memory bandwidth and compute cycles wasted on pixels that are discarded during grid conversion.
- **Fix approach:** Remove --resolution and --grid launch flags and auto-scale render resolution to terminal grid size whilst maintaining correct scaling and aspect ratios. Use smaller render targets for small terminals.

### 3. `EqBinCenters::process()` Allocates Per-Frame

- **Issue:** The EQ bin processing pipeline in `src/fft/eq_bins.rs` may allocate intermediate data per-frame. The 512-bin Gaussian-weighted averaging is called once per visual frame.
- **Impact:** CPU-side audio processing adds overhead to each frame, competing with GPU command encoding.
- **Fix approach:** Profile and pre-allocate all intermediate buffers. Consider moving EQ processing to GPU compute shader.

### 4. Repeated Shader File I/O on Each Preset Switch

- **Issue:** `get_or_compile_effect()` in `effect_registry.rs` reads shader source files from disk on every cache miss. For presets not in the 10-entry cache, this involves file I/O + Naga GLSL parsing + WGSL generation + GPU pipeline compilation.
- **File:** `src/vis/effect_registry.rs` lines 111-159
- **Impact:** Preset switching latency spikes from O(1) (cache hit) to O(seconds) (cache miss) with disk I/O and shader compilation.
- **Fix approach:** Increase cache size proportionally to total presets. Cache compiled WGSL intermediate output to skip Naga transpilation on re-read.

## Fragile Areas

### 1. GLSL→WGSL Transpilation Pipeline

- **Why fragile:** Uses a multi-stage pipeline (regex preprocessing → Naga GLSL parsing → WGSL generation → string post-processing) that depends on Naga's GLSL frontend (which is experimental) and dozens of regex transformations. Any Naga API change or edge case in GLSL shader syntax can break the entire pipeline.
- **Files:**
  - `src/shaders/transpile.rs` — regex-based preprocessing (792 lines)
  - `src/shaders/shadertoy.rs` — preamble injection and compatibility checks (789 lines)
  - `src/shaders/isf.rs` — ISF transpilation (635 lines)
  - `src/shaders/milkdrop.rs` — MilkDrop transpilation (974 lines)
- **Safe modification:** Change one regex or transformation at a time. Maintain the existing `test_shadertoy_presets_compilation` and `test_milk_presets_compilation` GPU-dependent tests. Add individual shader files to the presets directory and re-run tests after changes.
- **Test coverage:** Tests exist for specific patterns but do not cover all 40+ preset files in the `presets/` directory.

### 2. GPU Renderer Reset on Resize

- **Why fragile:** `GpuRenderer::resize()` (line 230) does a full re-initialization of all GPU textures and re-inits all effects. If any effect's `init()` panics or fails, the entire renderer is in an inconsistent state with `None` crossfade and potentially partial texture creation.
- **File:** `src/renderer/gpu.rs` lines 230-256
- **Safe modification:** Test resize with all preset types (built-in, shadertoy, milkdrop, ISF) concurrently. Ensure error handling around each individual effect's re-init.
- **Test coverage:** No unit tests for the resize path.

### 3. Main Loop State Complexity

- **Why fragile:** The main loop in `src/main.rs` (lines 573-1075) is a single ~500-line loop that handles audio engine, FFT processing, keyboard input, GPU rendering, terminal output, hot-reload synchronization, preset auto-advance, track advancement, and frame timing. There are 5+ separate `loop` exit conditions and multiple mutable state interactions.
- **File:** `src/main.rs` lines 573-1075
- **Safe modification:** Extract one concern at a time into separate functions/modules. Avoid changing the sequencing of operations. Note that the `shared_state` and `gpu_renderer.effects` mutex interactions are particularly delicate.
- **Test coverage:** No unit tests for the main loop (requires integration test with mock audio/GPU).

### 4. Crossfade State Machine in GPU Renderer

- **Why fragile:** The crossfade logic in `src/renderer/gpu.rs` (lines 315-439) has 5+ code paths (old+new succeed, old fails, new fails, both fail, fallback to Equaliser Bars). The interaction between `clear_crossfade`, `target_active_idx`, and `last_successful_index` creates a state machine with implicit transitions.
- **File:** `src/renderer/gpu.rs` lines 315-439
- **Safe modification:** Ensure every branch of the crossfade state machine cleans up properly (sets `self.crossfade = None`, updates `registry.active`). Test preset switches with failing shaders and hot-reloads during transitions.
- **Test coverage:** No unit tests for crossfade transitions.

### 5. Hot-Reload Thread Safety

- **Why fragile:** The hot-reload system uses a `notify` watcher thread that modifies `Arc<Mutex<Option<EffectRegistry>>>` while the main render loop reads from the same mutex. Timing windows exist where the main loop reads a partially-updated registry.
- **Files:**
  - `src/shaders/hot_reload.rs` — watcher thread (496 lines)
  - `src/renderer/gpu.rs` — main loop reading effects (618 lines)
  - `src/vis/effect_registry.rs` — registry mutations (383 lines)
- **Safe modification:** The `effects_dirty` flag mechanism provides a crude synchronization. A more robust approach would use a read-copy-update or versioned registry. Avoid holding the effects mutex for extended periods in either thread.
- **Test coverage:** Limited to unit tests for `is_preset_file()` and error state management. No integration tests for concurrent hot-reload.

### 6. Audio Decode Thread Error Recovery

- **Why fragile:** The decode thread (`src/audio/player.rs` lines 202-350+) must handle `ResetRequired`, `UnexpectedEof`, decode panics, and decoder errors gracefully. The resampling logic and pacing calculation assume consistent frame output. Any mismatch between actual and expected frame count can cause audible clicks or silence.
- **File:** `src/audio/player.rs` lines 202-633
- **Safe modification:** Keep the `catch_unwind` around decode calls. Validate resampler output against expected frame counts. Avoid changing the pacing sleep calculation without testing on both fast and slow systems.
- **Test coverage:** No unit tests for the decode thread loop.

### 7. wgpu 0.22 API Dependency

- **Why fragile:** The codebase targets `wgpu = "22"` (major version 22), which is at the bleeding edge of WebGPU development. The API is rapidly evolving, and wgpu 24+ could introduce breaking changes in `TextureDescriptor`, `BufferDescriptor`, or pipeline creation APIs.
- **File:** `Cargo.toml` line 21
- **Safe modification:** Pin the dependency to a specific minor version. When upgrading, check `TextureUsages`, `MemoryHints`, and `Maintain` enum changes.
- **Test coverage:** Compilation tests only — no runtime GPU tests in CI (requires GPU hardware).

---

*Concerns audit: 2026-05-29*
