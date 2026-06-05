# Session Handoff — MilkDrop Renderer Parity

## State: Baseline renderer implementation complete

All items from the projectM architecture research have been implemented (at least
foundationally). The composite pass now uses a 32×24 grid mesh with rad/ang polar
coordinates and hue_shader per-vertex color. Blur textures, random noise textures,
spectrum-driven noise volumes, and the fDecay mapping are wired in.

## What's working

| Feature | Status |
|---|---|
| HLSL→GLSL→WGSL transpilation (naga) | ✅ Production |
| Built-in warp (pass-through) | ✅ Default |
| Custom warp shaders | ✅ |
| Built-in waves (nWaveMode 0-7) | ✅ Basic |
| Custom wave/shape equations (math engine) | ✅ |
| Per-frame / per-pixel equations | ✅ |
| Decay (fDecay) with projectM mapping | ✅ fDecay<0.01 → 0.98 |
| Composite 32×24 grid mesh | ✅ rad/ang attributes |
| hue_shader per-vertex color | ✅ Updated per frame |
| Noise textures (lq/mq/hq/vol) | ✅ Spectrum-driven, per-frame |
| Blur textures (blur1/2/3) | ⚡ Init fallback, blur1 only |
| Random textures (rand00-15 via atlas) | ✅ Binding 20-21 |
| FFT storage buffer in preamble | ✅ Binding 1 |
| GetBlur1/2/3, GetPixel, tex2D, tex3D | ✅ |

## Known issues

### 1. Blur pipeline GPU init failure
- **File:** `src/vis/dynamic_effect.rs` — `init_blur()`
- **Symptom:** 5×5 gaussian blur FS WGSL (`textureDimensions` + `vec4<f32>(0.0)` splat
  + `f32(u32)` conversion) triggers `wgpu_core.rs:3411` panic on some GPU/driver combos.
- **Workaround:** Wrapped in `catch_unwind` — blur gracefully skipped. Blur1/2/3
  preamble declarations exist but bind to dummy textures on failing GPUs.
- **Fix needed:** Rewrite blur FS to avoid any naga/WGSL edge cases. Use explicit
  `vec4<f32>(0.0,0.0,0.0,0.0)` and manual f32(u32) conversion. Consider separable
  two-pass (horizontal + vertical) for correctness.

### 2. Blur chain (blur1→blur2→blur3) not implemented
- **Symptom:** Only blur1 is computed (one pass, using warp bind group). blur2 and
  blur3 exist as textures but are never written to.
- **Fix needed:** Chain: blur feedback→blur1 (via warp bind group at 1/2 res),
  then blur1→blur2 (1/4 res), blur2→blur3 (1/8 res). Each requires its own bind
  group (different source texture at binding 3), which needs a device handle or
  pre-created bind groups.

### 3. fDecay=0 → 0.98 workaround
- **File:** `src/vis/dynamic_effect.rs:1015`
- **Symptom:** Presets specifying `fdecay=0` (no decimal) get full frame retention.
  projectM treats bare `0` as "use default" (0.98).
- **Fix:** Heuristic: if fDecay < 0.01, set to 0.98. This matches observed behavior
  but may need a more principled fix (e.g., tracking whether the value was explicitly
  set vs default).

### 4. Blur texture rendering artifact
- **Symptom:** Upper half of screen shows a moving blur of the lower half. Caused
  by `render_blurs()` writing blur1 from the feedback texture using the warp bind
  group, which may not have the correct Y-coordinate mapping. The 1/2-resolution
  blur texture combined with geometry accumulation creates the offset.

### 5. Wave/shape color rendering
- **Symptom:** Presets 200-215 render in red instead of white/grey. The builtin
  wave defaults are `wave_r=1, wave_g=0, wave_b=0` (red). When presets don't
  explicitly set all three color components, they default to red. projectM may
  have different color defaults or hue processing that needs investigation.

### 6. Default wave/shape visual fidelity
- **Symptom:** Many wave presets render incorrect shapes or patterns. The built-in
  wave modes 0-7 and their interaction with fWaveScale, wave_x/y, mystery params
  may have coordinate mapping issues or missing formulas.

## Next session: Wave/shape review

The next session should focus on systematically comparing all built-in wave modes
(0-7), custom wave/shape equations, and wave color processing against projectM.
Recommended approach:

1. Verify current builtin_waves.rs and custom_waves.rs and their handling against https://github.com/projectM-visualizer/projectm/tree/master/src/libprojectM/MilkdropPreset/Waveforms/
2. Edit/amend any incorrect or create any missing waveforms.
3. Check `builtin_waves.rs` coordinate space (0..1 vs -1..1), initial wave_x/y
   handling, smoothing, alpha modulation, and color maximization.
4. Investigate the red-wave issue: verify default wave_r/g/b handling and any
   hue_shader interaction.
5. Run through test presets 200-252 in both players side by side.
6. Document each mode's visual output vs expected.