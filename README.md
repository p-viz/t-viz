# t-viz: Terminal Audio Visualizer

GPU-accelerated audio visualization in your terminal. Play local audio files and watch real-time effects.

## Features

- **Audio Playback** — Load and play MP3, FLAC, WAV, OGG, AAC, MP4, and M4A with seek support
- **Retro Audio Playback** — Load and play Amiga MOD, XM, S3M, IT and C64 SID including HVSC database support with seek support.
- **Loopback Capture** — When no audio file is specified, captures and visualizes system-wide audio output (Spotify, YouTube, games, etc.)
- **Real-Time FFT** — Perceptual frequency bands (bass/mid/treble) with beat detection
- **GPU Effects** — 3 built-in WGSL shader effects via wgpu 29: Equaliser Bars, Spectrogram, Glitch
- **Terminal Rendering** — Character grid output with Unicode glyphs and color quantization
- **Shader Ecosystem** — Load native WGSL (.wgsl), ShaderToy GLSL (.glsl), ISF (.fs/.vs), MilkDrop (.milk), and ShaderToy JSON (.json) presets
- **Multi-Pass Rendering** — ShaderToy Buffers A-D and ISF multi-pass via RenderGraph pipeline
- **Keyboard Controls** — Play/pause, seek, volume, shuffle, repeat, preset switching, quit, and standard media keys.

## Controls

| Key | Action |
|-----|--------|
| `p` / Media Play/Pause | Play/Pause |
| `b` / `n` / Media Prev/Next | Previous / Next track |
| `[` / `]` | Seek backward / forward 5s |
| `-` / `=` / Media Vol Down/Up | Volume down / Volume up (5% step) |
| `r` | Music repeat (repeat all/repeat 1) |
| `s` | Music shuffle |
| `{` / `}` | Previous / Next preset |
| `R` | Preset repeat/lock |
| `S` | Preset shuffle |
| `q` / `Ctrl+C` | Quit |

## Usage

```
cargo run --release              # Loopback capture (system audio)
cargo run --release --media ~/music/track.mp3
cargo run --release --media ~/music/track.mp3 --preset my-shader.glsl
cargo run --release --media ~/music/track.mp3 --preset ./shaders
```

## CLI Reference

| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `--media` | Path | optional | Audio file, folder, or `.m3u` playlist |
| `--config` | Path | optional | Path to a TOML config file |
| `--sensitivity` | string | default | FFT sensitivity: very-low, low, default, high, or numeric value |
| `--transition-speed` | string | random | Crossfade speed: slow (1000ms), standard (500ms), fast (200ms), random (250-1000ms), or custom ms value |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10–60) |
| `--preset` | path | `presets` | Preset directory, single file, or shader file; aliases `--shader-dir`, `--shader` |
| `--builtins` | toggle | on | Enable/disable built-in presets (Equaliser Bars, Spectrogram) |
| `--preset-interval` | u64 | 15 | Preset auto-advance interval in seconds (0 = disabled) |
| `--dev-mode` | toggle | off | Enable hot-reload file watching and error shader display |
| `--scale` | u32 | 4 | Resolution scale multiplier (1–8) |
| `--hard-cuts` | toggle | on | Beat-triggered instant preset switches |
| `--glitch-cuts` | toggle | off | Beat-triggered glitch effect + preset switch |
| `--mic` | toggle | off | Microphone input capture |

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

Presets are loaded from the directory passed via `--preset` (default: `presets/` in the working directory). The preset corpus lives in the separate [p-viz-preset-pack](https://github.com/p-viz/p-viz-preset-pack) repository — clone it and point at it:

```bash
git clone https://github.com/p-viz/p-viz-preset-pack
t-viz --media ~/music/track.mp3 --preset p-viz-preset-pack
```

Built-in visualizations (Equaliser Bars, Spectrogram) are always available. See the [Compatibility Guide](docs/COMPATIBILITY.md) for supported features and the [Development Guide](docs/DEVELOPMENT.md) for writing custom shaders.

## License

This project is licensed under the [MIT License](LICENSE).

Shader presets are distributed separately via the [p-viz-preset-pack](https://github.com/p-viz/p-viz-preset-pack) repository. They are provided by their original authors and remain unmodified, and may be subject to their own license terms (typically Creative Commons). See individual preset files for attribution and license details.

## Warning

**Photosensitive Seizure Warning:** This application renders rapidly flashing and high-contrast visual effects. It may trigger seizures in individuals with photosensitive epilepsy. Use at your own risk. If you have a history of seizures or epilepsy, consult a doctor before use.

