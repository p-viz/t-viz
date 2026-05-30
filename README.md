# t-viz: Terminal Audio Visualizer

GPU-accelerated audio visualization in your terminal. Play local audio files and watch real-time effects.

## Features

- **Audio Playback** — Load and play MP3, FLAC, WAV, OGG files with seek support
- **Real-Time FFT** — Perceptual frequency bands (bass/mid/treble) with beat detection
- **GPU Effects** — 3 built-in WGSL shader effects via wgpu 22: Equaliser Bars, Spectrogram, Glitch
- **Terminal Rendering** — Character grid output with Unicode glyphs and color quantization
- **Shader Ecosystem** — Load native WGSL (.wgsl), ShaderToy GLSL (.glsl), ISF (.fs/.vs), MilkDrop (.milk), and ShaderToy JSON (.json) presets
- **Multi-Pass Rendering** — ShaderToy Buffers A-D and ISF multi-pass via RenderGraph pipeline
- **Keyboard Controls** — Play/pause, seek, shuffle, repeat, preset switching, quit.

## Controls

| Key | Action |
|-----|--------|
| `p` | Play/Pause |
| `b` / `n` | Previous / Next track |
| `[` / `]` | Seek backward / forward 5s |
| `r` | Music repeat (repeat all/repeat 1 |
| `s` | Music shuffle |
| `{` / `}` | Previous / Next preset |
| `R` | Preset repeat/lock |
| `S` | Preset shuffle |
| `q` / `Ctrl+C` | Quit |

## Usage

```
cargo run --release -- <audio-file>
cargo run --release -- <audio-file> --preset my-shader.glsl
cargo run --release -- <audio-file> --preset ./shaders
cargo run --release -- <audio-file> --preset my-preset.milk
```

## CLI Reference

| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `PATH` | Positional | optional | Audio file, folder, or `.m3u` playlist |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--resolution` | string | 320x240 | Render resolution |
| `--grid` | string | auto-detect | Character grid size |
| `--transition-speed` | string | standard | slow/standard/fast crossfade |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10-60) |
| `--preset` | string | presets/ | Preset directory or file |
| `--no-builtins` | bool | false | Skip built-in presets |
| `--preset-interval` | u64 | 60 | Preset auto-advance seconds |
| `--dev-mode` | bool | false | Hot-reload + error shaders |

## Requirements

- **Terminal**: Windows Terminal, WezTerm, or any modern terminal with GPU/cursor rendering support
- **GPU**: Vulkan 1.1+ / DirectX 12 compatible graphics hardware
- **Rust**: Latest stable toolchain

## Architecture

```
Audio File → symphonia decoder → cpal audio output
                                → FFT analysis → beat detection
                                                  ↓
                                    wgpu shader effects ← Shadertoy .glsl / MilkDrop .milk
                                                  ↓
                                    GPU readback → character grid → terminal display
```

## Presets

Presets are loaded from the `presets/` directory when not passed as argument. See the [Compatibility Guide](docs/COMPATIBILITY.md) for supported features and the [Development Guide](docs/DEVELOPMENT.md) for writing custom shaders.


