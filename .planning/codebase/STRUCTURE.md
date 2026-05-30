# Codebase Structure

**Analysis Date:** 2026-05-29

## Directory Layout

```
t-viz/
├── Cargo.toml              # Rust project manifest (edition 2024)
├── Cargo.lock              # Dependency lockfile
├── build.rs                # Build script — copies presets to OUT_DIR
├── .gitignore              # Ignores: music/, target/, presets/
├── README.md               # Project overview, controls, usage
├── docs/
│   ├── DEVELOPMENT.md      # Shader development workflow guide
│   └── COMPATIBILITY.md    # GLSL preset compatibility rules
├── src/
│   ├── main.rs             # Binary entry point — CLI + main loop (1084 lines)
│   ├── lib.rs              # Lib entry — re-exports all modules for tests
│   ├── audio/              # Audio loading, decoding, playback
│   ├── config/             # Configuration defaults (underutilized)
│   ├── controls/           # Keyboard input handling
│   ├── engine/             # Engine orchestration + state machine
│   ├── fft/                # FFT analysis, bands, features, beat detection
│   ├── renderer/           # GPU rendering (wgpu), textures, uniforms
│   ├── shaders/            # Shader loading, transpilation, hot-reload
│   ├── transport/          # Terminal output, grid, capabilities, info bar
│   └── vis/                # Visual effects: trait, registry, built-ins
├── presets/
│   ├── st/                 # ShaderToy GLSL presets (.glsl + .json pairs)
│   ├── milk/               # MilkDrop .milk presets (experimental)
│   └── isf/                # ISF .fs presets (Fragmentarium format)
├── music/
│   ├── playlist.m3u        # Sample playlist
│   ├── flac-test.flac      # Test audio file (FLAC)
│   └── mp3-test.mp3        # Test audio file (MP3)
└── examples/               # (empty or future use)
```

## Directory Purposes

### `src/` — Source Code Root

**`src/audio/`**
- **Purpose:** Audio file loading, decoding, playback, and seeking
- **Contains:** `mod.rs` (AudioEngine), `loader.rs` (AudioLoader, symphonia probe), `player.rs` (AudioPlayer, cpal stream, decode thread), `seek.rs` (SeekTarget/SeekError)
- **Key files:** `src/audio/player.rs` (633 lines — contains decode thread + ring buffer + FFT snapshot)

**`src/config/`**
- **Purpose:** Application configuration defaults
- **Contains:** `mod.rs`, `settings.rs` (Settings struct — currently unused)
- **Status:** Dead code — `Settings` is never imported elsewhere

**`src/controls/`**
- **Purpose:** Terminal keyboard input polling
- **Contains:** `mod.rs`, `input.rs` (KeyboardInput, KeyEvent enum, key mapping)
- **Key files:** `src/controls/input.rs` (154 lines)

**`src/engine/`**
- **Purpose:** Main engine orchestration and state machine
- **Contains:** `mod.rs` (Engine — AudioEngine wrapper), `state.rs` (EngineState, AppState, RepeatMode, PresetRepeatMode, InfoBarMode)
- **Key files:** `src/engine/state.rs` (377 lines — central state machine)

**`src/fft/`**
- **Purpose:** FFT analysis and audio feature extraction
- **Contains:** `mod.rs`, `processor.rs` (FFTProcessor — Hann window + realfft), `bands.rs` (BandConfig, BandEnergy, BandHistory), `features.rs` (AudioFeatures, BeatDetector), `eq_bins.rs` (EqBinCenters, FFT_SIZE=4096, NUM_EQ_BINS=512)
- **Key files:** `src/fft/features.rs` (199 lines — AudioFeatures + BeatDetector)

**`src/renderer/`**
- **Purpose:** GPU rendering via wgpu — headless render target, pipeline, readback
- **Contains:** `mod.rs` (RenderConfig, TransitionSpeed, GpuError), `gpu.rs` (GpuRenderer, CrossfadeState), `pipeline.rs` (pipeline creation), `texture.rs` (RenderTexture, AudioTexture), `uniform.rs` (ShaderUniforms)
- **Key files:** `src/renderer/gpu.rs` (618 lines — main GPU orchestration)

**`src/shaders/`**
- **Purpose:** Shader loading, format detection, GLSL↔WGSL transpilation, MilkDrop support, hot-reload
- **Contains:** `mod.rs` (ShaderFormat, ShaderSource), `loader.rs` (format detection, file discovery, effect compilation), `transpile.rs` (naga GLSL→WGSL), `shadertoy.rs` (ShaderToy transpilation + compatibility), `milkdrop.rs` (MilkDrop .milk parser + HLSL→GLSL translation), `isf.rs` (ISF metadata extraction + transpilation), `math_engine.rs` (CPU equation evaluator + mesh generation — 1702 lines), `hot_reload.rs` (notify-based file watcher), `error_log.rs` (shader-errors.log), `milkdrop_template.wgsl.in` (WGSL template for MilkDrop)
- **Key files:** `src/shaders/math_engine.rs` (1702 lines — largest file in codebase), `src/shaders/transpile.rs` (792 lines), `src/shaders/loader.rs` (447 lines)

**`src/transport/`**
- **Purpose:** Terminal output rendering — character grid, capabilities, glyph mapping, info bar
- **Contains:** `mod.rs` (Transport struct), `grid.rs` (CharCell, CharGrid), `capabilities.rs` (TerminalKind, Capabilities detection), `glyphs.rs` (GlyphRenderer, GlyphSet), `convert.rs` (pixels→grid + color quantization), `output.rs` (write_grid with diff-based partial updates), `info_bar.rs` (playback/progress/preset info overlay)
- **Key files:** `src/transport/info_bar.rs` (364 lines), `src/transport/output.rs` (76 lines)

**`src/vis/`**
- **Purpose:** Visual effects — trait, registry, and built-in implementations
- **Contains:** `mod.rs`, `effect_trait.rs` (VisualEffect trait), `effect_registry.rs` (EffectRegistry, PresetSource, PresetMetadata), `dynamic_effect.rs` (DynamicEffect — 1553 lines), `equaliser_bars.rs` (built-in), `spectrogram.rs` (built-in), `glitch.rs` (built-in), `shaders/` (WGSL shader sources for built-ins)
- **Key files:** `src/vis/dynamic_effect.rs` (1553 lines), `src/vis/effect_registry.rs` (383 lines)
- **Built-in shaders:** `src/vis/shaders/equaliser.wgsl`, `src/vis/shaders/spectrogram.wgsl`, `src/vis/shaders/glitch.wgsl`, `src/vis/shaders/fullscreen_quad.wgsl` (VS), `src/vis/shaders/crossfade.wgsl`

### `presets/` — External Shader Presets

**`presets/st/`**
- **Purpose:** ShaderToy-format GLSL presets (`.glsl` files) with optional `.json` metadata
- **Format:** `#version` directive + `mainImage(out vec4 fragColor, in vec2 fragCoord)` entry point
- **Count:** ~17 files (mix of .glsl and .json pairs)

**`presets/milk/`**
- **Purpose:** MilkDrop Winamp visualization presets (`.milk` format)
- **Format:** XML-like markup with HLSL shader code, equations, and parameters
- **Count:** ~12 files

**`presets/isf/`**
- **Purpose:** ISF (ISF Shader Format) presets (`.fs` extension)
- **Format:** GLSL with JSON metadata in `/*! DESC */` or `/*! JSON */` blocks
- **Count:** ~10 files

### `docs/`
- **Purpose:** Developer and compatibility documentation
- **Contains:** `DEVELOPMENT.md` (shader development workflow), `COMPATIBILITY.md` (GLSL compatibility rules)

### `music/`
- **Purpose:** Sample audio files and playlists
- **Contains:** `playlist.m3u`, `flac-test.flac`, `mp3-test.mp3`
- **Note:** Gitignored (`music/` in `.gitignore`)

## Key File Locations

**Entry Points:**
- `src/main.rs`: Binary entry point — CLI parsing, initialization, 60fps main loop
- `src/lib.rs`: Library root — all modules re-exported for testing

**Configuration:**
- `Cargo.toml`: Rust project manifest, dependency versions, edition 2024
- `build.rs`: Build script — copies preset files to compile output
- `src/config/settings.rs`: Application settings defaults (currently unused)

**Core Logic:**
- `src/engine/state.rs`: Application state machine + playlist management
- `src/renderer/gpu.rs`: GPU render loop, crossfade, fallback, readback
- `src/shaders/math_engine.rs`: MilkDrop CPU equation evaluator
- `src/shaders/transpile.rs`: GLSL→WGSL transpilation via naga

**Testing:**
- `src/vis/effect_registry.rs`: Contains unit tests for LRU eviction, replace_at, remove_effect
- `src/shaders/hot_reload.rs`: Contains unit tests for file change handling
- `src/shaders/loader.rs`: Contains integration test for MilkDrop preset compilation (requires GPU)

## Naming Conventions

**Files:**
- Rust source: `snake_case.rs` (e.g., `effect_registry.rs`, `dynamic_effect.rs`, `eq_bins.rs`)
- WGSL shaders: `snake_case.wgsl` (e.g., `fullscreen_quad.wgsl`, `equaliser.wgsl`)
- Module declaration files: `mod.rs` in each subdirectory
- Shader presets: `snake_case.glsl`, `snake_case.milk`, `snake_case.fs`, `snake_case.json`

**Functions:**
- `snake_case` for all function names (Rust convention)
- Descriptive verbs: `get_or_compile_effect()`, `handle_preset_switch()`, `recreate_bind_group()`, `pixels_to_grid()`

**Variables:**
- `snake_case` for local variables and struct fields
- `SCREAMING_SNAKE_CASE` for constants (e.g., `FFT_SIZE`, `NUM_EQ_BINS`, `DEFAULT_MUSIC_FOLDER`)

**Types:**
- `PascalCase` for structs, enums, and traits (e.g., `GpuRenderer`, `AudioFeatures`, `EngineState`, `VisualEffect`, `ShaderFormat`)
- Type alias patterns: `pub type` used in `mod.rs` for re-exports

**Modules:**
- Short, single-word names: `audio`, `fft`, `vis`, `engine`, `renderer`, `shaders`, `transport`, `controls`, `config`

**Test functions:**
- `snake_case` prefixed with `test_` (e.g., `test_registry_lru_eviction`, `test_is_preset_file`)

## Where to Add New Code

**New Shader Preset:**
- Implementation: `presets/{st|milk|isf}/<name>.{glsl|milk|fs}`
- The build script (`build.rs`) copies all presets from `presets/` to the output directory
- Presets are auto-discovered by `shaders::loader::discover_shaders_with_check()`

**New Built-In Visual Effect:**
- Implementation: `src/vis/<name>.rs` — implement the `VisualEffect` trait
- Shader: `src/vis/shaders/<name>.wgsl` (if using WGSL)
- Registration: Add to `EffectRegistry` in `src/main.rs` around line 426

**New Module/Subsystem:**
- Implementation: `src/<module_name>/mod.rs` + supporting files
- Registration: Add `pub mod <module_name>;` to `src/lib.rs`
- Dependencies must be one-way: `main` → modules, not modules → `main`

**New MilkDrop Preset Format Support (parser enhancement):**
- Primary code: `src/shaders/milkdrop.rs` (milk file parsing + HLSL translation)
- Equation evaluator: `src/shaders/math_engine.rs`
- Registration: `src/shaders/loader.rs` — `load_shader_as_effect()` handles `ShaderFormat::MilkDrop`

**New CLI Argument:**
- `src/main.rs` — add field to `Cli` struct (clap derive)
- Handle the new arg in the initialization block (~lines 240–570)

**Tests:**
- Unit tests: Co-located in each source file under `#[cfg(test)] mod tests { ... }`
- Tests requiring GPU: Currently in `src/shaders/loader.rs` (MilkDrop compilation tests)
- Co-located per `src/` subdirectory

**Shared Helpers:**
- Math/FFT utilities: `src/fft/`
- General utilities: Inline within the relevant module. No dedicated `src/util/` directory exists.

## Special Directories

**`.planning/`:**
- Purpose: Project planning and codebase documentation (GSD workflow)
- Generated: Yes (by developer tools)
- Committed: No — gitignored content

**`music/`:**
- Purpose: Sample audio files for testing
- Generated: No — manually placed
- Committed: No — listed in `.gitignore`

**`target/`:**
- Purpose: Rust build artifacts
- Generated: Yes (by `cargo build`)
- Committed: No — standard Rust convention in `.gitignore`

---

*Structure analysis: 2026-05-29*
