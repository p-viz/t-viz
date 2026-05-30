<!-- refreshed: 2026-05-29 -->
# Architecture

**Analysis Date:** 2026-05-29

## System Overview

```
┌─────────────────────────────────────────────────────────────────────┐
│                       CLI Entry (`src/main.rs`)                      │
│              clap arg parsing → engine init → main loop              │
├──────────────────┬──────────────────┬──────────────────┬────────────┤
│  Audio Layer     │  FFT Layer       │  Shader Layer    │  Controls  │
│  `src/audio/`    │  `src/fft/`      │  `src/shaders/`  │`src/ctrl/` │
│  symphonia+cpal  │  rustfft+realfft │  naga transpile  │ crossterm  │
├─────────┬────────┴────────┬─────────┴────────┬─────────┴────────────┤
│                   GPU Renderer (`src/renderer/`)                     │
│                     wgpu 22 headless render                          │
├──────────────────────────────────────────────────────────────────────┤
│                    V i s u a l   E f f e c t s                       │
│            `src/vis/` — VisualEffect trait + builtins                │
├──────────────────────────────────────────────────────────────────────┤
│                  Terminal Transport (`src/transport/`)                │
│           CharGrid → capabilities → crossterm output                │
└──────────────────────────────────────────────────────────────────────┘
```

## Component Responsibilities

| Component | Responsibility | File |
|-----------|----------------|------|
| `Engine` | Audio engine orchestration — wraps `AudioEngine` | `src/engine/mod.rs` |
| `EngineState` | State machine (Loading/Playing/Paused/Quitting), preset cycling, playlist, elapsed time | `src/engine/state.rs` |
| `AudioEngine` | Load, play, pause, stop, seek audio via symphonia+cpal | `src/audio/mod.rs` |
| `AudioLoader` | File probe, format detection, decode setup via symphonia | `src/audio/loader.rs` |
| `AudioPlayer` | cpal output stream, decode thread, ring buffer, FFT snapshot | `src/audio/player.rs` |
| `FFTProcessor` | Hann-windowed real→complex FFT with pre-allocated buffers | `src/fft/processor.rs` |
| `EqBinCenters` | 512 logarithmic EQ bins (20Hz–16kHz) with Gaussian averaging | `src/fft/eq_bins.rs` |
| `AudioFeatures` | Bass/mid/treble, spectral flux, beat, 512 bins, waveform, RMS | `src/fft/features.rs` |
| `BeatDetector` | Energy-based onset detection with rolling history | `src/fft/features.rs` |
| `EffectRegistry` | Preset catalog, MRU cache (max 10), background prefetch | `src/vis/effect_registry.rs` |
| `VisualEffect` trait | `init()` / `update()` / `render()` + binding methods | `src/vis/effect_trait.rs` |
| `DynamicEffect` | Runtime-compiled shader effect (WGSL, GLSL, MilkDrop, ISF) | `src/vis/dynamic_effect.rs` |
| `GpuRenderer` | Headless wgpu instance, render targets, crossfade, readback | `src/renderer/gpu.rs` |
| `Transport` | CharGrid, Capabilities, GlyphRenderer, output pacing | `src/transport/mod.rs` |
| `KeyboardInput` | crossterm event polling → KeyEvent mapping | `src/controls/input.rs` |
| `HotReloadHandler` | File watcher + retry + compile-on-change pipeline | `src/shaders/hot_reload.rs` |

## Pattern Overview

**Overall:** Main-loop orchestration with layered module decomposition. The single executable binary (`src/main.rs`) drives a tight loop at ~60fps that coordinates all systems.

**Key Characteristics:**
- **Single-threaded event loop** with one background decode thread (`AudioPlayer`) and one optional file watcher thread (`HotReloadHandler`)
- **Push audio, pull FFT** — decode thread pushes to ring buffer; main loop reads from dedicated FFT snapshot buffer
- **On-demand shader compilation** — effects are compiled lazily and cached in an LRU (max 10)
- **Background prefetch** — adjacent presets are compiled ahead of time via `std::thread::spawn`
- **Module layering** — each `src/*` directory exposes a `mod.rs` that re-exports public types; `src/lib.rs` re-exports all modules for testability
- **Builder pattern** for `AudioFeatures` construction (`.with_bins()`, `.with_waveform()`, etc.)

## Layers

### Audio Layer (`src/audio/`)
- **Purpose:** Load, decode, and play audio files
- **Location:** `src/audio/`
- **Contains:** `AudioEngine`, `AudioLoader`, `AudioPlayer`, seek logic
- **Dependencies:** `symphonia` (decode), `cpal` (output), `ringbuf`, `rubato` (resample)
- **Used by:** `Engine` (`src/engine/mod.rs`)

### FFT Analysis Layer (`src/fft/`)
- **Purpose:** Transform raw audio samples into perceptual features for shaders
- **Location:** `src/fft/`
- **Contains:** `FFTProcessor`, `BandConfig`/`BandEnergy`, `EqBinCenters`, `AudioFeatures`, `BeatDetector`
- **Dependencies:** `rustfft`, `realfft`
- **Used by:** Main loop (`src/main.rs`)

### Shader Transpilation Layer (`src/shaders/`)
- **Purpose:** Load, detect, transpile, and hot-reload shaders of various formats to WGSL
- **Location:** `src/shaders/`
- **Contains:** `ShaderSource`, `ShaderFormat`, format detection, GLSL→WGSL via naga, MilkDrop HLSL→GLSL→WGSL, ISF transpilation, math engine parser, error logging, hot-reload file watcher
- **Dependencies:** `naga` (GLSL→WGSL), `notify` (file watcher), `regex`, `evalexpr`
- **Used by:** `EffectRegistry`, main loop

### Visual Effects Layer (`src/vis/`)
- **Purpose:** Define and manage visualizer effects (built-in + external)
- **Location:** `src/vis/`
- **Contains:** `VisualEffect` trait, `EffectRegistry` (MRU cache), `DynamicEffect`, `EqualiserBarsEffect`, `SpectrogramEffect`, `GlitchEffect`
- **Dependencies:** wgpu types, `crate::fft::features::AudioFeatures`, `crate::renderer`
- **Used by:** `GpuRenderer`

### GPU Renderer Layer (`src/renderer/`)
- **Purpose:** Headless wgpu GPU compute → readback pixels
- **Location:** `src/renderer/`
- **Contains:** `GpuRenderer`, `RenderConfig`, `RenderTexture`, `AudioTexture`, `ShaderUniforms`, `CrossfadeState`, pipeline creation
- **Dependencies:** `wgpu`, `bytemuck`, `pollster`
- **Used by:** Main loop

### Terminal Transport Layer (`src/transport/`)
- **Purpose:** Convert GPU pixel output to terminal character grid and render it
- **Location:** `src/transport/`
- **Contains:** `Transport`, `CharGrid`, `CharCell`, `Capabilities`, `GlyphRenderer`, color quantization, info bar rendering
- **Dependencies:** `crossterm`
- **Used by:** Main loop

### Controls Layer (`src/controls/`)
- **Purpose:** Keyboard input handling
- **Location:** `src/controls/`
- **Contains:** `KeyboardInput`, `KeyEvent` enum
- **Dependencies:** `crossterm`
- **Used by:** Main loop

### Configuration Layer (`src/config/`)
- **Purpose:** Application configuration defaults
- **Location:** `src/config/`
- **Contains:** `Settings` struct
- **Dependencies:** None (pure data)
- **Used by:** Potentially main loop (currently underutilized)

## Data Flow

### Primary Request Path (per-frame at 60fps)

1. **Poll keyboard** (`src/controls/input.rs` via `keyboard.poll()`) — receive `KeyEvent` or terminal resize
2. **Check track end** (`src/engine/mod.rs` via `engine.track_ended()`) — auto-advance playlist if EOF
3. **Process audio samples** (`src/main.rs` lines 896–974):
   - Read FFT snapshot buffer from `engine.player_fft_buffer()`
   - Run `FFTProcessor::process(&samples)` → complex spectrum
   - Compute `BandEnergy` via `bands::compute_band_energy()`
   - Map to 512 EQ bins via `EqBinCenters::process()` with EMA smoothing
   - Extract waveform + RMS levels
   - Build `AudioFeatures` with builder pattern
   - Run `BeatDetector::detect(&features)` → is_beat
4. **GPU render** (`src/renderer/gpu.rs` via `gpu_renderer.render_frame()`):
   - Lock `EffectRegistry`, compile active effect on-demand if not cached
   - Call `effect.update()` to upload uniforms (features, time, dt)
   - Call `effect.render()` to draw to render target
   - Optionally run crossfade pass between old/new presets
   - Submit GPU command encoder
5. **GPU readback** (`src/renderer/gpu.rs` — `begin_readback()` + `readback_pixels()`):
   - Copy render target texture to readback buffer
   - Map buffer and extract RGBA pixels (with padding handling)
6. **Terminal output** (`src/transport/`):
   - `convert::pixels_to_grid()` — downsample GPU pixels to character grid with color quantization and glyph selection
   - `info_bar::render_info_bar()` — overlay playback/progress/preset info
   - `output::write_grid()` — crossterm synchronized diff output to terminal
7. **Frame limiter** — sleep to maintain 60fps target

### Shader Hot-Reload Flow (background thread)

1. `notify` filesystem watcher detects file modification (`src/shaders/hot_reload.rs`)
2. 200ms debounce accumulates file events
3. `HotReloadHandler::handle_file_change()`:
   - Read file with retry (3×50ms for Windows file lock)
   - Detect format via `loader::read_shader_source()` (WGSL/GLSL/ISF/MilkDrop/JSON)
   - Transpile to WGSL via naga (GLSL→WGSL) or MilkDrop pipeline (HLSL→GLSL→WGSL)
   - Compile as `DynamicEffect` via `loader::load_shader_as_effect()`
   - Update or register effect in `EffectRegistry`
   - Set `engine_state.effects_dirty = true` to signal main loop

### Crossfade Flow (on preset switch)

1. `GpuRenderer::handle_preset_switch()` creates a `CrossfadeState` with two textures
2. Each frame during crossfade:
   - Render old effect to `crossfade.old_texture`
   - Render new effect to `crossfade.new_texture`
   - Run crossfade pass with progress uniform (0.0→1.0)
3. Crossfade completes → set `last_successful_index`, clear `crossfade`

**State Management:**
- Application state is managed by `EngineState` (`src/engine/state.rs`) — a single struct with all mutable state
- `EngineState` is shared via `Arc<Mutex<EngineState>>` between main loop and hot-reload thread
- `EffectRegistry` is shared via `Arc<Mutex<Option<EffectRegistry>>>` between main loop, `GpuRenderer`, and hot-reload thread
- Audio state lives in `AudioEngine` → `AudioPlayer` — owned by `Engine` in main loop
- GPU state lives in `GpuRenderer` — owned by main loop
- Transport state lives in `Transport` — owned by main loop

## Key Abstractions

### `VisualEffect` trait (`src/vis/effect_trait.rs`)
- **Purpose:** Interface that all visualizer effects must implement
- **Methods:** `name()`, `init(device, config)`, `update(queue, features, time, dt, resolution)`, `render(encoder, target_view, ...)`, `bind_audio_texture()`, `bind_feedback_texture()`, `bind_textures()`, `is_multi_pass()`
- **Implementations:** `DynamicEffect`, `EqualiserBarsEffect`, `SpectrogramEffect`, `GlitchEffect`

### `DynamicEffect` (`src/vis/dynamic_effect.rs`)
- **Purpose:** Runtime-compiled effect supporting multiple shader formats
- **Contains:** wgpu pipeline(s), bind groups, uniforms, ISF metadata, MilkDrop MathEngine
- **Multi-pass support:** When `math_engine.is_some()` (MilkDrop): Decay Pass → Geometry Pass → Warp Pass → Composite Pass
- **Single pass:** Standard fullscreen quad for WGSL/GLSL/ISF shaders
- **Channels:** 10 iChannel bindings (iChannel0 = audio texture), feedback texture, ISF uniforms, MilkDrop Q uniforms

### `EffectRegistry` (`src/vis/effect_registry.rs`)
- **Purpose:** Catalog of all registered presets with on-demand compilation and LRU caching
- **Cache limit:** 10 entries (MRU eviction)
- **Prefetch:** Background thread compiles adjacent presets (previous/next in playlist sequence)
- **Built-ins:** "Equaliser Bars" and "Spectrogram" registered first, then external presets

### `ShaderFormat` (`src/shaders/mod.rs`)
- **Purpose:** Enumerate supported shader source formats
- **Variants:** `Wgsl`, `GlslShaderToy`, `GlslGeneric`, `MilkDrop`, `Unknown`, `Incompatible`

### `AudioFeatures` (`src/fft/features.rs`)
- **Purpose:** Data transfer object carrying all audio-derived values from FFT layer to GPU
- **Fields:** `bass`, `mid`, `treble`, `bass_rel`, `mid_rel`, `treble_rel`, `total_energy`, `spectral_flux`, `beat`, `bins[512]`, `waveform[512]`, `i_audio_level[2]`, `i_date[4]`

### `EngineState` (`src/engine/state.rs`)
- **Purpose:** Central application state — state machine, playlist, preset cycling, elapsed time, info mode
- **State machine:** `Loading → Playing ↔ Paused → Quitting`
- **Sub-modes:** `InfoBarMode`, `RepeatMode`, `PresetRepeatMode`

### `ShaderUniforms` (`src/renderer/uniform.rs`)
- **Purpose:** GPU uniform buffer data for all preset types
- **Contains:** ShaderToy uniforms (`iResolution`, `iTime`, `iDate`, etc.), audio variables, MilkDrop beat/energy values

### `MathEngine` (`src/shaders/math_engine.rs`)
- **Purpose:** CPU-side MilkDrop equation evaluator for per-frame, per-vertex, custom wave/shape computations
- **Dependency:** `evalexpr` crate for expression parsing
- **State:** Global `G_MEGABUF` (gmegabuf) for persistent shared state across equations, per-instance context with q-variables
- **Outputs:** Mesh warp grid (32×24 vertices), custom geometry draw calls, Q-uniforms for GPU

## Entry Points

### `src/main.rs` (binary entry point)
- **Triggers:** `cargo run` / binary execution
- **Responsibilities:** CLI arg parsing, engine initialization, main loop (poll→process→render→output), cleanup
- **Key initialization order:** Engine → FFT processor → GPU renderer → Transport → Effect registry → Preset loading → Hot-reload watcher → Main loop

### `src/lib.rs` (library entry point)
- **Purpose:** Re-exports all public modules for integration testing
- **Exports:** `pub mod audio, config, controls, engine, fft, renderer, shaders, transport, vis`

## Architectural Constraints

- **Threading:** Main loop is single-threaded. One background decode thread (`AudioPlayer::play()` decodes audio in a loop). One optional file watcher thread (`watch_shader_directory()`). Background prefetch uses `std::thread::spawn`.
- **Global state:** `G_MEGABUF` in `src/shaders/math_engine.rs` — a `OnceLock<Mutex<HashMap<usize, f64>>>` shared across all MilkDrop `MathEngine` instances. This is the only true global mutable state.
- **Circular imports:** Not detected. Module dependency direction is one-way: `main` → `engine`/`fft` → `renderer` → `vis`/`shaders`/`transport`.
- **FFT size:** Fixed at 4096 samples (`FFT_SIZE` in `src/fft/eq_bins.rs`).
- **EQ bins:** Fixed at 512 bins (`NUM_EQ_BINS`) covering 20Hz–16kHz logarithmic.
- **Ring buffer:** 65536 frames for cpal playback (~1.37s at 48000Hz stereo).
- **Effect cache:** Max 10 compiled effects in LRU cache.

## Anti-Patterns

### Main loop is monolithic
- **What happens:** `src/main.rs` is 1084 lines with the main loop containing keyboard handling, audio processing, FFT analysis, feature extraction, GPU rendering, and terminal output all inline.
- **Why it's wrong:** Hard to test, hard to modify individual concerns without risk of breaking others.
- **Do this instead:** Extract frame processing into a separate `App::run_frame()` or similar orchestrator in a dedicated module.

### Engine wraps AudioEngine with thin delegation
- **What happens:** `Engine` (`src/engine/mod.rs`) is a thin wrapper around `AudioEngine` with no additional orchestration logic.
- **Why it's wrong:** Every method on Engine delegates directly to AudioEngine, adding an unnecessary indirection layer.
- **Do this instead:** Either collapse Engine and AudioEngine, or add real orchestration logic.

### Config layer underutilized
- **What happens:** `Settings` in `src/config/settings.rs` exists with default values but is never imported or used by the rest of the codebase. Configuration is done entirely via CLI args and inline constants.
- **Why it's wrong:** Dead code that adds maintenance burden and confusion.
- **Do this instead:** Either remove the config module or integrate it into the initialization path.

## Error Handling

**Strategy:** Rust `Result` types with domain-specific error enums. Errors are logged via `tracing` and fallback effects are shown on shader compilation failure. Shader compilation errors are written to a `shader-errors.log` file.

**Patterns:**
- `GpuRenderer::render_frame()` uses a cascading fallback chain:
  1. Try active preset → if fails, try `last_successful_index`
  2. If that fails, try "Equaliser Bars" built-in
  3. If even that fails, log error and render nothing
- Audio errors are terminal (app exits) for load failures; non-terminal for seek/playback errors

## Cross-Cutting Concerns

**Logging:** `tracing` + `tracing-subscriber` with env-filter. Output to stderr. Configured at startup via `EnvFilter::from_default_env()`.

**Validation:** CLI args validated via `clap` derive macros. Shader compatibility checked before transpilation. No runtime schema validation beyond shader compilation.

**Authentication:** None. This is a local-only application with no network access.

---

*Architecture analysis: 2026-05-29*
