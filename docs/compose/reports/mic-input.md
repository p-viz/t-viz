---
feature: mic-input
status: delivered
specs: []
plans:
  - docs/compose/plans/2025-06-15-mic-input.md
branch: mic-input
commits: 0f3c2be..b5d4b7a
---

# Mic Input — Final Report

## What Was Built

Microphone input support for the t-viz terminal audio visualizer. Users can now run `t-viz --mic` to capture audio from their default microphone and visualize it in real-time using GPU-accelerated shader effects in the terminal. This mirrors the existing loopback architecture: Linux uses PulseAudio's `parec` command to capture from the default source, while Windows/macOS use cpal input streams directly.

The feature integrates seamlessly with the existing audio pipeline. Mic input feeds audio samples into the FFT analysis engine, which drives the visualizer effects just like file playback or loopback. The info bar displays "Mic Input" with PASSTHROUGH mode, and key bindings are updated to treat mic input like loopback (no-op for play/pause, seek, next/prev track).

## Architecture

### Components

- **CLI Flag**: `--mic` flag in `src/config/cli.rs` triggers mic input mode
- **State Management**: `is_mic: bool` field in `AppStateInner` tracks mic state alongside `is_loopback: bool`
- **Audio Engine**: `AudioEngine::start_mic_input()` in `src/audio/mod.rs` creates a minimal `AudioPlayer` for mic capture
- **Audio Player**: `AudioPlayer::start_mic_input()` in `src/audio/player.rs` handles platform-specific capture:
  - Linux: `pactl get-default-source` + `parec` subprocess
  - Windows/macOS: cpal input stream on default input device
- **Info Bar**: `render_info_bar()` in `src/transport/info_bar.rs` shows "Mic Input" with PASSTHROUGH display
- **Key Bindings**: `handle_inputs()` in `src/engine/app.rs` treats mic like loopback for all key handlers

### Data Flow

```
Microphone → parec/cpal → f32 samples → fft_prod ring buffer → FFT analysis → GPU shader → terminal output
```

### Design Decisions

**Separate `is_mic` flag instead of unified enum**: We chose to add `is_mic: bool` alongside `is_loopback: bool` rather than replacing both with an `InputSource` enum. This minimized changes to existing code paths that check `is_loopback` and kept the implementation simple.

**Mirror loopback architecture**: Mic input reuses the same `parec`/reader-thread pattern as loopback on Linux, and the same cpal input stream pattern on Windows/macOS. This reduced code duplication and ensured consistent behavior across input modes.

**CLI flag only, no runtime switching**: We chose to make mic input a CLI flag rather than adding keyboard shortcuts to switch between loopback/mic at runtime. This simplified the implementation and avoided complex audio device switching logic.

## Usage

### Basic Usage

```bash
# Start with microphone input
t-viz --mic

# Start with loopback (default)
t-viz

# Start with file playback
t-viz --media /path/to/audio.mp3
```

### Precedence

- `--media` takes precedence over `--mic` (file playback wins)
- If both are provided, a warning is logged and `--mic` is ignored
- If no flags are provided, loopback is the default

### Error Handling

- If mic device is not available, falls back to demo mode with a 3-second message
- If parec/pactl is not installed on Linux, returns an error

## Verification

### Automated Tests

- All 193 existing unit tests pass
- All 4 doc-tests pass
- Clippy shows no warnings (after fixing dead_code warning for `try_mic_input_on_device`)

### Manual Testing

1. `cargo run -- --mic` — starts mic input, info bar shows "Mic Input"
2. `cargo run` — starts loopback (default)
3. `cargo run -- --media <file>` — plays file
4. `cargo run -- --media <file> --mic` — plays file (--media takes precedence, warning logged)

### Edge Cases

- Mic device not available → falls back to demo mode
- parec not installed → returns error, falls back to demo mode
- Both --media and --mic provided → warning logged, --media wins

## Journey Log

- [lesson] Linux loopback already uses `pactl`/`parec`, so mic input was easier than expected — just change the source from monitor to default input
- [pivot] Combined Tasks 4 and 5 (Linux and Windows/macOS mic input) into a single commit since the implementer added both implementations together
- [lesson] `try_mic_input_on_device` needs `#[allow(dead_code)]` on Linux since it's only called under `#[cfg(not(target_os = "linux"))]`
- [lesson] `render_info_bar` needs `is_mic` parameter to show PASSTHROUGH mode correctly

## Source Materials

| File | Role | Notes |
|------|------|-------|
| `docs/compose/plans/2025-06-15-mic-input.md` | Implementation plan | Complete |
