# Technology Stack

**Last updated:** 2026-05-29

## Languages

**Primary:**
- **Rust** edition 2024 — entire application; no other languages used in source

**Secondary:**
- **WGSL** — native GPU shaders for built-in presets (equaliser bars, spectrogram, glitch, crossfade, fullscreen quad) located at `src/vis/shaders/*.wgsl`
- **GLSL** (ShaderToy / ISF formats) — external preset format transpiled to WGSL at load time via Naga
- **HLSL** (MilkDrop `.milk` format) — legacy preset format translated to GLSL then transpiled to WGSL
- **JSON** — ShaderToy JSON preset format parsed with `serde_json`

## Runtime & Platform

**Environment:**
- **Rust** — compiled binary, no external runtime required
- Target: cross-platform (Windows, Linux, macOS via `wgpu::Backends::all()`)

**Package Manager:**
- **Cargo** — Rust build system
- Lockfile: `Cargo.lock` (version 4) — committed

**Edition Compatibility:**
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

**Total dependencies recorded in `Cargo.lock`:** ~2628 lines (as counted)

**Key dependency categories:**
- **Audio:** symphonia (MP3/FLAC/OGG/WAV decoder), cpal (output), rubato (resampler)
- **FFT:** rustfft + realfft (4096-point real FFT with Hann window, 512 EQ bins)
- **GPU:** wgpu 22 + naga 22 (headless rendering, GLSL→WGSL transpilation)
- **Terminal:** crossterm 0.29 (cross-platform terminal control)
- **Shaders:** notify 8 (hot-reload watcher), evalexpr 8.0 (MilkDrop math), regex 1 (HLSL parsing)

## Configuration

**No config file** — all configuration is via CLI arguments and environment variables.

**CLI Arguments** (defined in `src/main.rs:32-74` via `clap::Parser`):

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

**Environment Variables:**
- `RUST_LOG` — controls tracing log level (e.g., `RUST_LOG=info`)
- `COLORTERM` / `TERM` — auto-detect terminal capabilities (true color, unicode, braille)

**Build configuration:**
- `build.rs:1-47` — copies presets directory (`.wgsl`, `.glsl`, `.fs`, `.milk`, `.json` files) to output directory during build
- No `tsconfig.json`, no JS/TS build chain
- No linter/formatter config files detected (no `.rustfmt.toml`, no `clippy.toml`, no `.eslintrc`, no `biome.json`)

## Platform Requirements

**Development:**
- Rust latest stable toolchain (edition 2024)
- Vulkan 1.1+ or DirectX 12 compatible GPU
- No pre-installed system libraries required (Rust crates handle dependencies)

**Production:**
- Windows: Windows Terminal or any modern terminal emulator (WezTerm recommended)
- Linux: Vulkan 1.1+, ALSA (via cpal)
- macOS: Metal support via wgpu backend
- No cloud deployment target — standalone desktop binary

---

*Stack analysis: 2026-05-29*
