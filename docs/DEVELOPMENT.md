# Development Guide for Presets

## Getting Started

### Setting Up the Development Environment

1. Install a GLSL-aware text editor (VS Code with GLSL extension recommended)
2. Create a `.glsl` file in your preset directory (the default is `presets/` in the working directory; the curated corpus lives in the separate [p-viz-preset-pack](https://github.com/p-viz/p-viz-preset-pack) repo — clone it and pass `--preset p-viz-preset-pack`)
3. Run `t-viz <audio_file> --preset <your-preset-dir>` and the preset will auto-load

### Project Structure

```
t-viz/
├── Cargo.toml              # Rust project manifest
├── src/
│   ├── main.rs             # Binary entry point, main loop
│   ├── lib.rs              # Library exports for testing
│   ├── audio/              # Audio engine: loader, player, scan, seek
│   ├── config/             # CLI parsing, settings
│   ├── controls/           # Keyboard input, terminal
│   ├── engine/             # Engine orchestration, state machine
│   ├── fft/                # FFT analysis: processor, bands, features
│   ├── renderer/           # GPU rendering: GpuRenderer, RenderGraph, pipelines
│   ├── shaders/            # Transpilation: GLSL→WGSL, ISF, MilkDrop, MathEngine
│   ├── transport/          # Terminal output: CharGrid, glyphs, capabilities
│   └── vis/                # Visual effects: built-ins, DynamicEffect, registry
├── docs/
│   ├── DEVELOPMENT.md      # This file
│   └── COMPATIBILITY.md    # Preset compatibility guide
└── shader-errors.log       # Generated: shader incompatibility errors
```

> Preset corpora are not stored in this repository — they live in the separate
> `p-viz-preset-pack` repo (see README). Built-in visualizations (WGSL,
> embedded in `src/vis/shaders/`) ship with the binary.

## Shader Development Workflow

### Quick Test Loop

1. Edit your `.glsl` file
2. Save the file
3. Watch the terminal — the effect updates within ~200ms (debounce delay)
4. If the preset has issues, `[HOT-RELOAD ERROR]` appears in the info bar

**Using --dev-mode:** Run `cargo run --release -- <audio> --dev-mode` to enable shader hot-reload debugging. In dev mode, failed shader compilations show detailed error information in the info bar and `shader-errors.log` is updated more frequently.

### Debugging Tips

**Check the info bar:**
- `[HOT-RELOAD ERROR]` — hot-reload found an issue
- `{N} incompatible presets` — presets that couldn't load

**Check `shader-errors.log` next to the binary:**
```
# Written by t-viz
# <timestamp> <preset_name>: <reason>
```

**Use `tracing` output:**
Set `RUST_LOG=info` for detailed shader loading messages. For verbose output including shader loading details, use `RUST_LOG=debug` with `--dev-mode`:
```bash
RUST_LOG=debug cargo run --release -- <audio> --dev-mode
```

Look for:
- `Loaded external preset: <name>` — success
- `Hot-reload succeeded for: <name>` — live update success
- `Hot-reload incompatibility for: <name>` — compatibility check failed
- `Hot-reload transpilation error for: <name>` — GLSL→WGSL conversion failed

### Shader Testing Without Audio

Use any audio file to test shaders — the shader runs independently of the audio content.
The `iTime` variable is always available for animation.

For testing without audio files, the demo mode renders shaders with default values:
- `bass`, `mid`, `treble`, `total_energy` → all 0
- `beat` → always 0
- `iAudioLevel_x`, `iAudioLevel_y` → 0
- `iAudio_total` → 0

## Writing Effective Shaders

### Performance Tips

1. **Keep it simple:** The shader runs at 60fps but the terminal display is throttled.
   Focus on visual quality, not micro-optimizations.

2. **Avoid branches in loops:** GLSL to WGSL transpilation may not handle complex
   control flow optimally.

3. **Use `iTime` for animation:** Always animate with `iTime` rather than `gl_FragCoord`
   for smooth, frame-independent animation.

4. **Normalize coordinates:** Use `uv = fragCoord / iResolution.xy` for resolution-
   independent shaders.

### Recommended Patterns

**Time-based animation:**
```glsl
float t = iTime;
float pattern = sin(t * 0.5) * 0.5 + 0.5;
```

**Audio-reactive intensity:**
```glsl
float intensity = u_bass + u_mid * 0.5 + u_treble * 0.25;
vec3 col = vec3(pattern) * intensity;
```

**Beat-reactive flash:**
```glsl
if (u_beat > 0) {
    col *= 1.5; // Flash on beat
}
```

### Coordinate Systems

- `fragCoord` — pixel coordinates (0 to resolution)
- `uv` — normalized coordinates (0.0 to 1.0)
- `iResolution` — `vec3(resolution, 0.0)` — width, height, 0

## Testing and Validation

### Checklist Before Sharing a Preset

- [ ] Shader works at different terminal sizes (resize the terminal)
- [ ] Shader animates smoothly (no stuttering)
- [ ] No `iChannel`, `sampler2D`, or `texture()` references
- [ ] Audio-reactive variables used appropriately
- [ ] `shader-errors.log` has no entries for this preset
- [ ] Works with `RUST_LOG=info` without warnings

### Edge Cases to Test

1. **Terminal resize:** Resize to various sizes — does the shader adapt?
2. **Zero audio:** Play silence — does the shader still render?
3. **Rapid file changes:** Edit-save-edit-save quickly — does hot-reload handle it?
4. **Long running:** Let it run for several minutes — any memory issues?

## Contributing Presets

### Supported Preset Formats

t-viz supports multiple preset formats:

| Format | Extension | Description |
|--------|-----------|-------------|
| Native WGSL | `.wgsl` | Direct WGSL shader (no transpilation) |
| ShaderToy GLSL | `.glsl`, `.frag` | ShaderToy-style GLSL transpiled to WGSL |
| ShaderToy JSON | `.json` | Multi-pass ShaderToy export with Buffers A-D |
| ISF | `.fs`, `.vs` | Interactive Shader Format with metadata |
| MilkDrop | `.milk` | Legacy MilkDrop preset (HLSL→GLSL→WGSL) |

Each format has specific requirements documented in [COMPATIBILITY.md](COMPATIBILITY.md).

### Naming Conventions

- Use lowercase with underscores: `my_effect.glsl`
- Keep names under 32 characters (terminal display width)
- Avoid special characters

### Recommended Preset Categories

- `ambient` — Slow, atmospheric visuals
- `bass_heavy` — Bass-reactive, pulsing effects
- `spectral` — FFT-bin based visualizations
- `retro` — Demoscene-style effects
- `abstract` — Artistic, non-representational
