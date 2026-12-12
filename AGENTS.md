# AGENTS.md — t-viz

Agentic coding guidelines for **`t-viz`**, the GPU-accelerated terminal audio visualizer in the **p-viz** ecosystem. Sibling repos live in `../l-viz` (shared shader transpilation & MilkDrop engine), `../g-viz` (desktop GUI visualizer), and `../p-viz-preset-pack` (curated 10,459-preset corpus).

## Toolchain & Stack

- **Rust 1.98** (`rust-toolchain.toml`), edition 2024.
- **GPU:** `wgpu 30` (Vulkan, DX12, Metal, GLES/OpenGL) + `naga 30` + `l-viz 0.9.0-beta.1` — must stay version-aligned with `l-viz` and `g-viz`; never bump unilaterally.
- **Audio:** `symphonia 0.6` (MP3/FLAC/OGG/WAV/MP4/AAC), `xmrs`/`xmrsplayer 0.15` (MOD/XM/S3M/IT), `sidera 1.1` + `md-5` (C64 SID + HVSC `Songlengths`), `cpal 0.17`, `ringbuf 0.5`, `rubato 2`, `rustfft 6` + `realfft 3`. On macOS, native system audio loopback uses CoreAudio Process Tap (`objc2` + `objc2-core-audio` on macOS 14.2+) with BlackHole/virtual driver fallback.
- **Terminal & CLI:** `crossterm 0.29`, `clap 4`, `toml 0.8`.
- **Shaders & Assets:** `l-viz`, `notify 8` (hot-reload), `zip 9`, `image 0.25`, `serde`/`serde_json`, `regex 1`, `evalexpr 8.0`.
- **Linting:** `[lints.clippy] all = "warn"` in `Cargo.toml`.

## Workflow (Red/Green TDD)

1. Write failing unit/integration tests for new behavior (`#[cfg(test)]` at the bottom of the module or in `tests/`).
2. Confirm red (`cargo test <filter>`).
3. Implement minimally and confirm green.
4. **Pre-commit gates:**
   ```bash
   cargo fmt --all -- --check
   cargo clippy --all-targets -- -D warnings
   cargo test -- --test-threads=1
   ```

## CLI & Runtime Configuration

| Arg | Type | Default | Description |
|---|---|---|---|
| `--media` | Path | optional | Audio file, folder, or `.m3u` playlist |
| `--config` | Path | optional | Path to a TOML config file (also auto-loads `config.toml` next to binary) |
| `--sensitivity` | string | `default` | FFT sensitivity: `very-low` (0.1), `low` (0.5), `default` (1.0), `high` (2.0), or numeric |
| `--transition-speed` | string | `random` | Crossfade speed: `slow` (1000ms), `standard` (500ms), `fast` (200ms), `random` (250–1000ms), or ms |
| `--refresh-rate` | u32 | `60` | Terminal output FPS (`10–60`) |
| `--preset` | Path | `presets` | Preset directory or single file (aliases `--shader-dir`, `--shader`) |
| `--builtins` | toggle | `on` | Enable/disable built-in presets (Equaliser Bars, Spectrogram, Oscilloscope) |
| `--preset-interval` | u64 | `15` | Auto-advance interval in seconds (`0` = off, `1` = smoke, `2–4` clamped to `5`) |
| `--dev-mode` | toggle | `off` | Hot-reload watcher + `t-viz.log` / `shader-errors.log` diagnostics |
| `--scale` | u32 | `1` | Resolution scale multiplier (`1–8`; super-sampling before TUI downsampling) |
| `--hard-cuts` | toggle | `on` | Beat-triggered instant preset switches |
| `--songlengths` | Path | optional | HVSC `Songlengths.md5` / `Songlengths.txt` for C64 SID durations |
| `--retro` | flag | `off` | Retro demoscene mode: glitch beat-cuts (exclusive to `--retro`), startup decrunch greets, copper raster bars, mirrored VU meters, starfield |
| `--mic` | toggle | `off` | Microphone input capture instead of system audio loopback |

- `RUST_LOG` controls `tracing` log level (active when `--dev-mode on` writes `t-viz.log`).
- `COLORTERM` / `TERM` drive terminal color/glyph capability detection.
- `GALLIUM_DRIVER=d3d12` (or `WGPU_BACKEND=gl`) enables hardware GPU via OpenGL/GLES on WSL2/WSL3 (WSLg).

## Architecture Overview

| Layer | Location | Responsibility |
|---|---|---|
| Entry & CLI | `src/main.rs`, `src/config/` | CLI + TOML config merge, logging, 4 MB visualizer thread stack |
| Engine | `src/engine/` | `VisualizerApp` main loop, `EngineState` (5 sub-structs), `BeatCutController`, `AudioAnalysisState`, per-frame orchestration |
| Audio | `src/audio/` | `AudioEngine`, `AudioLoader`, `AudioPlayer`, `macos_loopback`, tracker (`xmrs`), C64 SID (`sid/`), playlist/folder scan, seek |
| FFT | `src/fft/` | 4096-pt stereo FFT (`FFTProcessor`), 512 log EQ bins (`EqBinCenters`, 20 Hz–16 kHz), perceptual bands, `BeatDetector`, `AudioFeatures` |
| Shaders | `src/shaders/` | Preset discovery (`.wgsl`, `.milk`, `.fs`, `.json`, `.zip`; skips `ShaderFormat::Unknown`), `l-viz` transpilation routing, zip loader, hot-reload watcher, `shader-errors.log` |
| Visual Effects | `src/vis/` | `VisualEffect` trait, `EffectRegistry` (LRU cap `MAX_CACHED_EFFECTS = 5` + background prefetch), `DynamicEffect` (WGSL / Shadertoy / ISF / MilkDrop), built-ins (Equaliser Bars, Spectrogram, Oscilloscope, Glitch), embedded texture/media packs |
| Renderer | `src/renderer/` | `GpuRenderer` (headless `wgpu` + readback), `RenderGraph`, `ShaderUniforms` (frozen 304-byte contract), bindings, pipelines |
| Transport & Controls | `src/transport/`, `src/controls/` | `CharGrid`, Unicode/braille/color conversion, `info_bar`, `retro_bar`, `TerminalGuard`, `KeyboardInput` |

## Critical Invariants & Constraints

- **4 MB main visualizer thread stack** (`src/main.rs`): required for MilkDrop/GLSL deep recursion during compilation; never reduce without testing full MilkDrop preset loads.
- **Frozen Render Contract:** All MilkDrop, ISF, and Shadertoy shaders compile via `l-viz` targeting `../l-viz/docs/RENDER-CONTRACT.md` (`@group(0)` bindings `0..35`, 304-byte std140 `Uniforms`). Keep `src/renderer/` and `src/vis/` byte-compatible with `l-viz` and `g-viz`.
- **GPU MilkDrop math is unconditional:** Per-frame equations (+ folded per-vertex) and geometry kernels run on GPU compute; `l_viz::MathEngine` remains the dual-path fallback for structure-mutating/uncovered presets and the parity oracle.
- **Background prefetch on `Backend::Gl`:** OpenGL shares a single context lock across threads, so background prefetch runs CPU-only on `Backend::Gl` (WSLg) and GPU pipeline creation stays on the main thread.
- **Watcher thread teardown:** `VisualizerApp::drop` drops `_watcher` and joins `_watcher_thread` before `GpuRenderer` drops so no `Arc<wgpu::Device>` outlives the `wgpu::Instance` on Linux/Vulkan.
- **Shared lock-step with `g-viz`:** `g-viz`'s `gviz-viz` crate lifts `audio/`, `fft/`, `renderer/`, `shaders/`, and `vis/` directly from `t-viz`. Keep module boundaries clean and note cross-app fixes (e.g. `macos_loopback.rs`, `player.rs`, `shaders/loader.rs`, `vis/`).
- **Platform notes:**
  - **WSL2/WSL3 (WSLg):** System loopback is not bridged from Windows — `PlayerError::LoopbackUnsupportedWsl` fails fast and shows a demo-mode banner advising `--media` or `--mic`.
  - **macOS:** CoreAudio Process Tap (`src/audio/macos_loopback.rs`) handles loopback on macOS 14.2+, with virtual loopback driver fallback; mic failures degrade cleanly to demo mode with concise info-bar banners.
- **Preset docs:** Format compatibility and shader authoring guides live centrally in `../l-viz/docs/COMPATIBILITY.md` and `../l-viz/docs/SHADER-DEVELOPMENT.md`.
