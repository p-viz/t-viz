<!-- GSD:project-start source:PROJECT.md -->
## Project

**t-viz**

GPU-accelerated terminal audio visualizer. Plays local audio files (MP3, FLAC, WAV, OGG) and renders real-time GPU shader effects in the terminal. Supports ShaderToy GLSL, ISF, and MilkDrop preset formats alongside built-in visualizations.

**Core Value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

### Constraints

- **Language**: Rust edition 2024 — entire application
- **GPU**: wgpu 22 (pinned) — Vulkan 1.1+ / DirectX 12
- **Threading**: Single-threaded main loop with one background decode thread
- **Target**: Cross-platform desktop (Windows, Linux, macOS)
- **Output**: Terminal-only via crossterm (no GUI)
<!-- GSD:project-end -->

<!-- GSD:stack-start source:codebase/STACK.md -->
## Technology Stack

## Languages
- **Rust** edition 2024 — entire application; no other languages used in source
- **WGSL** — native GPU shaders for built-in presets (equaliser bars, spectrogram, glitch, crossfade, fullscreen quad) located at `src/vis/shaders/*.wgsl`
- **GLSL** (ShaderToy / ISF formats) — external preset format transpiled to WGSL at load time via Naga
- **HLSL** (MilkDrop `.milk` format) — legacy preset format translated to GLSL then transpiled to WGSL
- **JSON** — ShaderToy JSON preset format parsed with `serde_json`
## Runtime & Platform
- **Rust** — compiled binary, no external runtime required
- Target: cross-platform (Windows, Linux, macOS via `wgpu::Backends::all()`)
- **Cargo** — Rust build system
- Lockfile: `Cargo.lock` (version 4) — committed
- Rust edition 2024 (`edition = "2024"` in `Cargo.toml:3`)
- No `rust-toolchain.toml` — relies on latest stable toolchain
- No `Dockerfile` — no containerized build provided
## Frameworks & Libraries
### GPU Compute
| Dependency | Version | Purpose |
|---|---|---|
| `wgpu` | 22 | WebGPU API — headless GPU rendering, pipeline management, texture operations |
| `naga` | 22 | GLSL-to-WGSL transpilation (`glsl-in` + `wgsl-out` features) |
| `bytemuck` | 1.19 | `#[derive(Pod, Zeroable)]` for GPU uniform buffer structs |
| `bytemuck_derive` | 1.8 | Derive macros for `ShaderUniforms` |
### Audio Pipeline
| Dependency | Version | Purpose |
|---|---|---|
| `symphonia` | 0.5 | Audio decoding (features: `mp3`, `flac`, `ogg`, `wav`) |
| `cpal` | 0.16 | Audio output via system audio device |
| `rubato` | 2 | Sample rate conversion (FFT-based resampling) |
| `audioadapter-buffers` | 3 | `InterleavedSlice` for resampler buffer handling |
| `ringbuf` | 0.4 | Lock-free ring buffer (`HeapRb<f32>`) for audio sample streaming |
| `rustfft` | 6 | Real FFT computation |
| `realfft` | 3 | Real-to-complex FFT planner and executor |
| `half` | 2 | f16 (half-precision float) conversion for audio texture uploads |
### Terminal & UI
| Dependency | Version | Purpose |
|---|---|---|
| `crossterm` | 0.29 | Terminal control: raw mode, alternate screen, cursor movement, color output, event polling |
| `clap` | 4 | CLI argument parsing with derive macros |
### Developer Tooling
| Dependency | Version | Purpose |
|---|---|---|
| `tracing` | 0.1 | Structured logging framework |
| `tracing-subscriber` | 0.3 | Log output with `env-filter` feature for `RUST_LOG` |
| `notify` | 8 | File system watcher (hot-reload of shader presets) |
| `pollster` | 0.4 | Block-on async runtime for wgpu initialization |
| `rand` | 0.8 | Random number generation (shuffle order, per-frame random seed) |
| `regex` | 1 | Regular expressions (MilkDrop HLSL parser, math expression parsing) |
### Expression Evaluation
| Dependency | Version | Purpose |
|---|---|---|
| `evalexpr` | 8.0 | Runtime expression evaluation for MilkDrop preset math equations |
### Serialization
| Dependency | Version | Purpose |
|---|---|---|
| `serde` | 1.0 | Derive-based serialization (ShaderToy JSON, ISF metadata) |
| `serde_json` | 1 | JSON parsing for ShaderToy and ISF preset metadata |
## Dependencies
- **Audio:** symphonia (MP3/FLAC/OGG/WAV decoder), cpal (output), rubato (resampler)
- **FFT:** rustfft + realfft (4096-point real FFT with Hann window, 512 EQ bins)
- **GPU:** wgpu 22 + naga 22 (headless rendering, GLSL→WGSL transpilation)
- **Terminal:** crossterm 0.29 (cross-platform terminal control)
- **Shaders:** notify 8 (hot-reload watcher), evalexpr 8.0 (MilkDrop math), regex 1 (HLSL parsing)
## Configuration
| Arg | Type | Default | Description |
|---|---|---|---|
| `PATH` | Positional | optional | Audio file, folder, or `.m3u` playlist |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--resolution` | string | 320x240 | Render resolution |
| `--grid` | string | auto-detect | Character grid size |
| `--transition-speed` | string | standard | slow/standard/fast |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10-60) |
| `--preset` | string | presets/ | Preset directory or file |
| `--no-builtins` | bool | false | Skip built-in presets |
| `--preset-interval` | u64 | 60 | Preset auto-advance seconds |
| `--dev-mode` | bool | false | Hot-reload + error shaders |
| `--scale` | u32 | 4 | Rendering texture resolution scaling factor (1-8) |
- `RUST_LOG` — controls tracing log level (e.g., `RUST_LOG=info`)
- `COLORTERM` / `TERM` — auto-detect terminal capabilities (true color, unicode, braille)
- `build.rs:1-47` — copies presets directory (`.wgsl`, `.glsl`, `.fs`, `.milk`, `.json` files) to output directory during build
- No `tsconfig.json`, no JS/TS build chain
- No linter/formatter config files detected (no `.rustfmt.toml`, no `clippy.toml`, no `.eslintrc`, no `biome.json`)
## Platform Requirements
- Rust latest stable toolchain (edition 2024)
- Vulkan 1.1+ or DirectX 12 compatible GPU
- No pre-installed system libraries required (Rust crates handle dependencies)
- Windows: Windows Terminal or any modern terminal emulator (WezTerm recommended)
- Linux: Vulkan 1.1+, ALSA (via cpal)
- macOS: Metal support via wgpu backend
- No cloud deployment target — standalone desktop binary
<!-- GSD:stack-end -->

<!-- GSD:conventions-start source:CONVENTIONS.md -->
## Conventions

## Code Style
- No `rustfmt.toml` or `clippy.toml` found — standard `rustfmt` defaults assumed.
- No linting configuration detected (no `.cargo/config.toml` override).
- Functions range from 1-liners (`src/config/settings.rs`) to very large (`src/main.rs` at 1084 lines, `src/shaders/transpile.rs` at 792 lines, `src/shaders/math_engine.rs` at 1702 lines).
- Large monolithic functions are present in `src/main.rs` (e.g., the main loop and preset loading logic is a single continuous block within `catch_unwind`).
- Complex parsing/transpilation functions use character-level iteration with state machines (`src/shaders/transpile.rs`).
## Naming Conventions
- `snake_case.rs` for all Rust source files. Examples: `eq_bins.rs`, `effect_registry.rs`, `hot_reload.rs`.
- Module files use `mod.rs` pattern (e.g., `src/fft/mod.rs`, `src/vis/mod.rs`).
- `snake_case` for all function names: `scan_audio_files`, `parse_m3u`, `pixels_to_grid`, `write_error_entry`.
- `PascalCase` for structs, enums, and traits: `EngineState`, `BandEnergy`, `BeatDetector`, `VisualEffect`, `ShaderFormat`, `KeyEvent`.
- Enum variants are `PascalCase`: `AppState::Playing`, `ShaderFormat::GlslShaderToy`, `TransitionSpeed::Standard`.
- `SCREAMING_SNAKE_CASE`: `FFT_SIZE`, `NUM_EQ_BINS`, `DEFAULT_MUSIC_FOLDER`.
- `snake_case` for local variables and function parameters.
- Single-letter variables used in shader transpilation loops (`i`, `n`, `idx`).
- Modules re-export key types via `pub use` in their `mod.rs`. Example in `src/fft/mod.rs`:
- `src/lib.rs` exports all modules as `pub mod` for test access.
## Design Patterns
### Struct-with-impl Pattern
### Default Implementations
### Builder Pattern for AudioFeatures
### Trait-based Polymorphism
- `src/vis/equaliser_bars.rs` — built-in equaliser bars effect
- `src/vis/spectrogram.rs` — built-in spectrogram effect
- `src/vis/glitch.rs` — built-in glitch effect
- `src/vis/dynamic_effect.rs` — wraps externally loaded shaders as effects
### Effect Registry
### GPU Crossfade
### Error Types
### Thread Safety
- `Arc<Mutex<T>>` is used for shared mutable state between threads: `Arc<Mutex<EngineState>>`, `Arc<Mutex<Vec<f32>>>`, `Arc<Mutex<Option<EffectRegistry>>>`.
- The `VisualEffect` trait requires `Send` bounds.
- `catch_unwind(AssertUnwindSafe(...))` wraps the entire main loop.
### Module Organization
### Test Module Layout
## Error Handling
- `unwrap()` is used sparingly but appears in `build.rs`, some test helpers, and places where failure is unexpected.
- `expect()` with descriptive messages is used in `FFTProcessor` pre-allocated buffer access.
- `assert!()` in production code (not just tests) in `src/fft/processor.rs:26` to validate FFT size is power of two.
- `tracing` crate with `tracing-subscriber` (env-filter) for structured logging.
- Log levels: `error!` for failures, `warn!` for recoverable issues/deprecations, `info!` for state changes.
- Initialized in `main()` via:
- `src/shaders/error_log.rs` writes `shader-errors.log` next to the binary for shader compatibility errors.
## Comments
## Logging
- `tracing::info!(...)` — state transitions, initialization milestones, preset switching
- `tracing::warn!(...)` — deprecated options, recoverable errors, skipped presets
- `tracing::error!(...)` — operation failures, initialization failures
- Logs go to stderr, configured in `main.rs`.
## Imports
## Module Exports
<!-- GSD:conventions-end -->

<!-- GSD:architecture-start source:ARCHITECTURE.md -->
## Architecture

## System Overview
```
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
### Shader Hot-Reload Flow (background thread)
### Crossfade Flow (on preset switch)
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
- `GpuRenderer::render_frame()` uses a cascading fallback chain:
- Audio errors are terminal (app exits) for load failures; non-terminal for seek/playback errors
## Cross-Cutting Concerns
<!-- GSD:architecture-end -->

<!-- GSD:skills-start source:skills/ -->
## Project Skills

No project skills found. Add skills to any of: `.claude/skills/`, `.agents/skills/`, `.cursor/skills/`, `.github/skills/`, or `.codex/skills/` with a `SKILL.md` index file.
<!-- GSD:skills-end -->

<!-- GSD:workflow-start source:GSD defaults -->
## GSD Workflow Enforcement

Before using Edit, Write, or other file-changing tools, start work through a GSD command so planning artifacts and execution context stay in sync.

Use these entry points:
- `/gsd-quick` for small fixes, doc updates, and ad-hoc tasks
- `/gsd-debug` for investigation and bug fixing
- `/gsd-execute-phase` for planned phase work

Do not make direct repo edits outside a GSD workflow unless the user explicitly asks to bypass it.
<!-- GSD:workflow-end -->



<!-- GSD:profile-start -->
## Developer Profile

> Profile not yet configured. Run `/gsd-profile-user` to generate your developer profile.
> This section is managed by `generate-claude-profile` -- do not edit manually.
<!-- GSD:profile-end -->
