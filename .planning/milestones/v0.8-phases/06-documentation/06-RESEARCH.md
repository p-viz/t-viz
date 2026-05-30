# Phase 6: Documentation - Research

**Phase:** 06-documentation
**Research:** Documentation accuracy audit against codebase
**Date:** 2026-05-30

## Research Summary

This phase requires updating 3 documentation files to reflect the current project state. The research focused on identifying discrepancies between documented behavior and actual implementation.

## README.md Audit

### Critical Issues (blocking)

| Issue | Location | Current | Should Be |
|-------|----------|---------|-----------|
| Title typo | Line 1 | `t-vis` | `t-viz` |
| Spelling error | Line 9 | `Spectrgram` | `Spectrogram` |
| Wrong effect count | Line 9 | `2 WGSL shader effects` | `3 WGSL shader effects (Equaliser Bars, Spectrogram, Glitch)` |

### Missing Content

| Missing Item | Suggested Location | Notes |
|--------------|-------------------|-------|
| --gain flag | Usage section | Documents FFT bin gain multiplier |
| --resolution flag | Usage section | Documents render resolution |
| --grid flag | Usage section | Documents character grid size |
| --refresh-rate flag | Usage section | Documents terminal output FPS |
| --transition-speed flag | Usage section | Documents crossfade speed |
| --preset-interval flag | Usage section | Documents preset auto-advance |
| --dev-mode flag | Usage section | Documents hot-reload + error shaders |
| --no-builtins flag | Usage section | Documents skipping built-in presets |
| ShaderToy JSON support | Features section | Multi-pass JSON format from ShaderToy website |
| Multi-pass rendering | Features section | Phase 5 RenderGraph implementation |

### Accurate Content

- Audio playback formats (MP3, FLAC, WAV, OGG) ✓
- FFT and beat detection ✓
- MilkDrop .milk presets ✓
- ISF .fs support ✓
- Keyboard controls ✓
- Architecture diagram ✓
- Terminal/GPU requirements ✓

## DEVELOPMENT.md Audit

### Outdated Project Structure

The current tree (from Phase 2 splitting) shows:

```
src/
  audio/          # AudioEngine, AudioLoader, AudioPlayer, scan, seek
  config/         # CLI parsing, settings
  controls/       # KeyboardInput, terminal
  engine/         # Engine, EngineState
  fft/            # FFTProcessor, EqBinCenters, AudioFeatures, bands, features
  renderer/       # GpuRenderer, RenderGraph, pipeline, texture, uniform
  shaders/        # Transpilation, MathEngine, MilkDrop, ISF, ShaderToy, hot_reload
  transport/      # Transport, CharGrid, glyphs, capabilities, convert
  vis/            # VisualEffect, DynamicEffect, EffectRegistry, built-in effects
```

The docs show an older monolithic structure that no longer matches.

### Missing Content

| Missing Item | Notes |
|--------------|-------|
| .wgsl preset format | Native WGSL shaders in presets/ |
| .json preset format | ShaderToy JSON exports |
| --dev-mode flag | Enables shader hot-reload debugging |

### Still Accurate

- Hot-reload workflow (edit → save → ~200ms update)
- Debug output locations (info bar, shader-errors.log, RUST_LOG)
- Shader testing without audio (iTime always available)
- Basic shader patterns (time, audio-reactive)
- Preset naming conventions

## COMPATIBILITY.md Audit

### Outdated ShaderToy JSON Section (Critical)

Lines 183-190 describe a "Multipass Fallback" workaround:
> "Since the terminal visualizer engine executes a single-pass rendering of the "image" pass (ignoring "Buffer A-D" passes)... the active audio texture view is bound to all 10 iChannel slots..."

**This is OBSOLETE.** Phase 5 implemented full multi-pass rendering via RenderGraph. ShaderToy Buffers A-D now work correctly.

### Correct Content

| Section | Status | Notes |
|---------|--------|-------|
| GLSL Features | ✓ | Still accurate |
| ISF Features | ✓ | Multi-pass supported after Phase 5 |
| MilkDrop .milk | ✓ | Still accurate |
| Transpilation constraints | ✓ | Still accurate (matrices, swizzle assignment, comma-separated loops) |
| Error handling | ✓ | Still accurate |

### Needs Update

| Section | Current | Should Be |
|---------|---------|-----------|
| ShaderToy JSON Format (lines 183-190) | Describes fallback workaround | Document full multi-pass support via RenderGraph |

## Risk Assessment

### Low Risk Items
- Typo fixes (title, spelling)
- Missing CLI flag documentation
- Project structure update

### Medium Risk Items
- ShaderToy JSON section rewrite - must not break existing user's understanding of compatibility

### Recommendations

1. **README.md**: Create a complete CLI reference table based on AGENTS.md stack section
2. **DEVELOPMENT.md**: Replace project structure tree with current src/ breakdown
3. **COMPATIBILITY.md**: Rewrite ShaderToy JSON section to describe real multi-pass, but keep a note about legacy fallback for presets that don't use buffers

## Verification Approach

After documentation updates:

1. Read each doc file and compare against source truth
2. Use `grep` to verify code references in docs match actual code
3. Verify CLI help text matches documented flags: `cargo run -- --help`
4. Verify built-in effect names match: Equaliser Bars, Spectrogram, Glitch

---

*Research complete: 2026-05-30*
*Phase: 06-documentation*