# Session Handoff — MilkDrop Renderer Parity & Downsampling Fidelity

## State: Baseline renderer parity & downsampling fidelity complete

All foundational features from the projectM architecture research have been successfully aligned and corrected. The visual visualizer now supports high-fidelity character rendering, proper aspect ratio scaling, correct MilkDrop FFT gain scaling, and physical time-constant temporal decay.

## What's working

| Feature | Status | Details |
|---|---|---|
| HLSL→GLSL→WGSL transpilation | ✅ Production | transpilation and caching are stable |
| Aspect Ratio Alignment | ✅ | Built-in and custom waves aspect multipliers (`aspectx` / `aspecty`) aligned for correct resize scaling |
| CLI `--scale` Option | ✅ | Supports rendering resolution scaling factors (1–8) to resolve aliasing |
| Active-Pixel-Aware Downsampling | ✅ | Preserves thin lines and fine details in `pixels_to_grid` downsampling |
| Corrected fDecay Blend | ✅ | Restored correct decay factor retention (non-inverted) |
| MilkDrop FFT Gain Scaling | ✅ | Corrected scaling factor from 128.0 to 32.0 to match projectM's amplitude |
| Temporal FFT Attack/Decay | ✅ | Converted preset time constants to time-step adjusted EMA coefficients |

## Known issues

### 1. Blur pipeline GPU init failure
- **File:** `src/vis/dynamic_effect.rs` — `init_blur()`
- **Symptom:** 5×5 gaussian blur FS WGSL triggers panic on some GPU/driver combos.
- **Workaround:** Wrapped in `catch_unwind` — blur gracefully skipped.

### 2. Blur chain (blur1→blur2→blur3) not implemented
- **Symptom:** Only blur1 is computed (one pass, using warp bind group). blur2 and blur3 are not fully chained.

### 3. Waveform blur/overlay issue
- **Symptom:** Single waveform lines (which should render as a single distinct line with no blur/smoothing) show as a large blurred area, appearing to overlay on top of each other. Changing the decay factor in the shader has no impact, indicating the issue is likely related to time-domain audio sample overlap, buffering latency, or incorrect wave element persistence rather than the feedback texture decay.

### 4. Heuristic for fDecay=0 → 0.98
- **Symptom:** Presets specifying `fdecay=0` get full frame retention instead of fallback default.

---

## Next session: Waveform Blur/Overlay & Audio Pipeline Analysis

The next session should focus on resolving the waveform blur and overlay issues:

1. **Audio Buffer Analysis**: Inspect how time-domain audio samples are read from the ring buffer into the wave renderer. Determine if too many old/stale samples are being accumulated or overlapped, causing the waveform to appear smudged or multi-layered.
2. **Persistence/Decay of Wave Elements**: Check if wave render passes are clearing the target correctly or if wave vertices accumulate over time.
3. **Decay Param interaction**: Investigate why decay changes in shaders do not affect the single waveform blur.