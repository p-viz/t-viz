# t-viz: Terminal Audio Visualizer

GPU-accelerated audio visualization in your terminal. Play local audio files and watch real-time effects.

![t-viz retro mode with MilkDrop shader, copper raster deck, and mirrored VU meters](docs/images/t-viz-retro-3.png)

## Screenshots

| Standard Mode (Info Bar) | Borderless Mode (UI Hidden) |
| :---: | :---: |
| ![t-viz standard terminal view with bottom info bar](docs/images/t-viz-info-bar-1.png) | ![t-viz borderless full-terminal view with info bar hidden](docs/images/t-viz-no-info-bar-2.png) |

| Retro Mode (`--retro` Startup Decrunch) | Retro Mode (ShaderToy + Copper VU Deck) |
| :---: | :---: |
| ![t-viz retro mode startup decrunch screen](docs/images/t-viz-retro-1.png) | ![t-viz retro mode with ShaderToy iris preset, starfield, and mirrored VU meters](docs/images/t-viz-retro-2.png) |

## Features

- **Audio Playback** — Load and play MP3, FLAC, WAV, OGG, AAC, MP4, and M4A with seek support
- **Retro Audio Playback** — Load and play Amiga MOD, XM, S3M, IT (with seek support) and C64 SID with HVSC Songlengths database support (Songlengths DB automatically registered when using HVSC pack) 
- **Loopback & Mic Capture** — Captures and visualizes system-wide audio output (Spotify, YouTube, games, etc.) when no audio file is specified, or live microphone input with `--mic`
- **Real-Time FFT** — 4096-pt stereo FFT with perceptual frequency bands (bass/mid/treble), beat detection, and live sensitivity cycling (`f`)
- **GPU Effects** — Built-in WGSL shader effects via `wgpu 30` and [`l-viz`](https://crates.io/crates/l-viz): Equaliser Bars, Spectrogram, and Oscilloscope.
- **Terminal Rendering** — Character grid output with Unicode glyphs, color quantization, transient volume/FFT HUD pills, help overlay (`h`), and optional `--retro` Amiga demoscene copper bar deck
- **Shader Ecosystem** — Load native WGSL (`.wgsl`), ShaderToy JSON (`.json`, `.zip`), ISF 2.0 (`.fs`, `.zip`), and MilkDrop (`.milk`) presets
- **Multi-Pass Rendering** — ShaderToy linear float Buffers A–D and full multi-pass ISF 2.0 (persistent float targets & custom pass dimensions) via the RenderGraph pipeline
- **Keyboard Controls** — Play/pause, seek, volume/mute, live FFT sensitivity, shuffle, repeat, preset switching/lock, info bar, help overlay, and quit

## Controls

| Key | Action |
|-----|--------|
| `Space` / `p` | Play / Pause |
| `b` / `n` | Previous / Next track |
| `[` / `]` | Seek backward / forward 5s (non-SID formats) |
| `-` / `_` | Volume down (5% step) |
| `=` / `+` | Volume up (5% step) |
| `m` | Mute / Unmute |
| `f` | Cycle live FFT sensitivity (`Very Low` / `Low` / `Default` / `High`) |
| `r` | Music repeat (`Off` / `All` / `One`) |
| `s` | Music shuffle |
| `{` / `}` | Previous / Next preset |
| `R` | Preset repeat / lock (disables auto-advance & beat cuts) |
| `S` | Preset shuffle |
| `i` | Toggle info / retro bar |
| `h` / `?` | Toggle controls help overlay (`Esc` to close) |
| `q` / `Ctrl+C` | Quit |

## Usage

```bash
cargo run --release                                            # Loopback capture (system audio)
cargo run --release -- --media ~/music/track.mp3
cargo run --release -- --media ~/music/track.mp3 --preset my-shader.wgsl
cargo run --release -- --media ~/music/track.mp3 --preset ./shaders --retro
```

## CLI Reference

| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `--media` | Path | optional | Audio file, folder, or `.m3u` playlist |
| `--config` | Path | optional | Path to a TOML config file |
| `--sensitivity` | string | default | FFT sensitivity: `very-low`, `low`, `default`, `high`, or numeric value |
| `--transition-speed` | string | random | Crossfade speed: `slow` (1000ms), `standard` (500ms), `fast` (200ms), `random` (250–1000ms), or custom ms value |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10–60) |
| `--preset` | path | `presets` | Preset directory, single file, or shader file; aliases `--shader-dir`, `--shader` |
| `--builtins` | toggle | on | Enable/disable built-in presets (Equaliser Bars, Spectrogram, Oscilloscope) |
| `--preset-interval` | u64 | 15 | Preset auto-advance interval in seconds (`0` = disabled) |
| `--dev-mode` | toggle | off | Enable hot-reload file watching and error shader display |
| `--scale` | u32 | 1 | Resolution scale multiplier (1–8; super-sampling before TUI downsampling) |
| `--hard-cuts` | toggle | on | Beat-triggered instant preset switches |
| `--songlengths` | Path | optional | Path to HVSC `Songlengths.md5` / `Songlengths.txt` for C64 SID durations |
| `--retro` | flag | off | Retro demoscene mode: glitch beat-cuts, startup decrunch greets, flush Neon Sunset copper raster bars, mirrored live VU meters, starfield, and rotating text effects |
| `--mic` | toggle | off | Microphone input capture instead of loopback |

## Requirements

- **Terminal**: Windows Terminal, WezTerm, or any modern terminal with GPU/cursor rendering support
- **GPU**: Vulkan 1.1+ / DirectX 12 / OpenGL 3.3+ compatible graphics hardware
- **Rust**: Latest stable toolchain

### macOS Support

- **System audio loopback:** Uses native CoreAudio Process Tap (`AudioHardwareCreateProcessTap`) on macOS 14.2+. Grant **System Settings → Privacy & Security → Screen & System Audio Recording** to your terminal emulator when prompted (and restart `t-viz` if audio stays silent). On older macOS releases or if permission is denied, `t-viz` automatically falls back to a virtual loopback input driver such as BlackHole if installed, or runs in demo mode.

### WSL2 / WSL3 (WSLg) Support

`t-viz` runs on WSL2/WSL3 (WSLg) with hardware GPU acceleration via Mesa's `d3d12` OpenGL driver and WSLg's PulseAudio bridge:

- **GPU acceleration:** Stock Ubuntu `mesa-vulkan-drivers` does not include a hardware Vulkan ICD for WSL (so Vulkan falls back to `llvmpipe`). Launch with Mesa's D3D12 driver to use your host GPU via OpenGL/GLES:
  ```bash
  GALLIUM_DRIVER=d3d12 t-viz --media ~/music/track.mp3 --preset p-viz-preset-pack
  ```
  (You can also pass `WGPU_BACKEND=gl` explicitly.) Add your user to `video` and `render` (`sudo usermod -aG video,render $USER`, then `wsl --shutdown` from Windows) to silence `/dev/dri` permission warnings. Because OpenGL shares a single context lock across threads, background prefetch runs CPU-only on `Backend::Gl` and GL pipeline compilation runs on the main thread — heavy MilkDrop presets may show a brief micro-pause right before a transition.
- **Audio playback & mic capture:** `cpal` uses ALSA on Linux. Route ALSA `default` to WSLg's PulseAudio server (`PULSE_SERVER=unix:/mnt/wslg/PulseServer`) rather than a local PipeWire `Dummy Output`:
  ```bash
  sudo apt remove pipewire-alsa   # if installed — prevents ALSA routing to PipeWire Dummy Output
  sudo apt install libasound2-plugins pulseaudio-utils
  ```
  Create `~/.asoundrc` if ALSA has no `default` PCM:
  ```alsa
  pcm.!default {
      type pulse
      hint {
          show on
          description "Default ALSA Output (currently PulseAudio Sound Server)"
      }
  }
  ctl.!default {
      type pulse
  }
  ```
- **Loopback audio:** Windows host system audio loopback is not bridged into WSLg. Use local file playback (`--media`) or microphone capture (`--mic on`), or run `t-viz` natively on Windows/Linux for system loopback.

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

Built-in visualizations (Equaliser Bars, Spectrogram, Oscilloscope) are always available. See `l-viz`'s [Compatibility Guide](https://github.com/p-viz/l-viz/blob/main/docs/COMPATIBILITY.md) for supported features and the [Shader Development Guide](https://github.com/p-viz/l-viz/blob/main/docs/SHADER-DEVELOPMENT.md) for authoring native WGSL, ISF, Shadertoy, or MilkDrop presets.

**Custom MilkDrop Packs & Textures:** The built-in texture pack covers all presets in `p-viz-preset-pack`. When loading third-party `.milk` packs, any additional referenced textures (`.png`, `.jpg`, `.bmp`, `.tga`, `.gif`) are resolved automatically from next to the preset file or a nearby `textures/` folder (`./textures`, `../textures`, `../../textures`).

### Render Scale & Super-Sampling

By default (`--scale 1`), `t-viz` renders shaders directly at the terminal character grid resolution (aspect-corrected), which matches the TUI aesthetic and minimizes GPU load and VRAM usage. Passing `--scale 2` through `--scale 8` renders at a higher internal resolution before downsampling to the character grid, which can slightly smooth fine lines and thin MilkDrop waveforms at the cost of higher GPU fill-rate and VRAM.

## Support

If you enjoy the **p-viz** ecosystem and would like to support ongoing development:

[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/W8X72CBCCI)

## License

This project is licensed under the [MIT License](LICENSE).

Shader presets are distributed separately via the [p-viz-preset-pack](https://github.com/p-viz/p-viz-preset-pack) repository. They are provided by their original authors and remain unmodified, and may be subject to their own license terms (typically Creative Commons). See individual preset files for attribution and license details.

## Warning

**Photosensitive Seizure Warning:** This application renders rapidly flashing and high-contrast visual effects. It may trigger seizures in individuals with photosensitive epilepsy. Use at your own risk. If you have a history of seizures or epilepsy, consult a doctor before use.

