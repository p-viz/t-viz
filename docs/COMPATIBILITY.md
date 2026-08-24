# Preset Compatibility Guide

## What Makes a Preset Compatible

Preset files (`.glsl`, `.frag`, `.fs`) are transpiled from GLSL ShaderToy format to WGSL at load time.
A preset is **compatible** if it:

- Uses a ShaderToy-compatible entry point (`mainImage` with `fragColor` and `fragCoord` parameters)
- Does **NOT** use any unsupported features or transpilation constraints detailed below.

---

## Supported GLSL Features

### Version Directives
Any `#version` directive (including `#version 300 es`) is automatically normalized to `#version 440 core`.

### ShaderToy Entry Point
```glsl
void mainImage(out vec4 fragColor, in vec2 fragCoord) {
    // Your shader code here
}
```

### Automatic Wrapping
The transpiler automatically:
1. Renames `mainImage` → `shadertoy_main`
2. Wraps with a standard fragment shader entry point
3. Injects `AudioBlock` uniform (audio-reactive variables)
4. Provides standard ShaderToy defines (`iResolution`, `iTime`, `iTimeDelta`, etc.)

### Audio-Reactive Variables
All presets have access to:
```glsl
// Audio energy bands
float bass;      // Low frequency energy (20-200 Hz)
float mid;       // Mid frequency energy (200-2000 Hz)
float treble;    // High frequency energy (2000-20000 Hz)
float total_energy; // Combined energy
float spectral_flux; // Change detection
int beat;           // Beat detection flag (0 or 1)

// Time
float time;        // Elapsed time in seconds
float delta_time;  // Time since last frame

// Resolution (set by terminal size)
vec2 resolution;

// Individual audio levels
float iAudioLevel_x; // Left channel RMS
float iAudioLevel_y; // Right channel RMS
float iAudio_total;  // Combined audio level

// Date/time
float iDate_x; // Year
float iDate_y; // Month (1-12)
float iDate_z; // Day
float iDate_w; // Second of day
```

### Texture Mapping and iChannels (v1.4+)
- **Supported Channels:** `iChannel0` through `iChannel9`.
- **Supported Functions:**
  - `texture(iChannelN, uv)` -> Transpiled to WGSL `textureSample`
  - `textureLod(iChannelN, uv, lod)` -> Transpiled to WGSL `textureSampleLevel`
  - `texelFetch(iChannelN, coords, lod)` -> Transpiled to WGSL `textureLoad` (no sampler required)

---

## Supported Interactive Shader Format (ISF) Features

We have first-class support for Interactive Shader Format (ISF) presets (`.fs` and `.vs` files), which are parsed and transpiled to WGSL:

- **JSON Metadata Parsing:** The JSON block at the beginning of the ISF shader is extracted and deserialized to map inputs (like `float`, `long`, `bool`, `color`, `point2D`) to layout-bound WebGPU uniforms.
- **Boolean Inputs:** Boolean inputs (which are transpiled as `int` in WebGPU for compatibility) are mapped to global macros (e.g., `#define IS_BLUE (_isf_bool_IS_BLUE != 0)`) so they are available globally and in helper functions.
- **Coordinate Conventions:** Supported Vidvox/Vuo-style coordinate conventions:
  - `RENDERSIZE` and `TIME`
  - `isf_FragNormCoord` and alias `vv_FragNormCoord`
- **Multi-pass Shaders:** Supports multi-pass shaders with dynamic `PASSINDEX` evaluation (mapping `PASSINDEX` to the last pass index).
- **Global Initializer Relocation:** Non-constant global variable declarations initialized with uniforms (e.g., `float TT = TIME * rate;` or `vec3 iResolution = vec3(RENDERSIZE, 1.0);`) are automatically split: they are declared globally but initialized dynamically at the start of `main()`, ensuring they are updated on each frame.
- **Built-in Functions:** Automatic routing of `IMG_THIS_PIXEL`, `IMG_NORM_PIXEL`, and `IMG_PIXEL` macros.

**Implementation Note:** ISF multi-pass support was fully implemented in Phase 5 via the RenderGraph pipeline. All PASSINDEX routing and target texture handling works correctly.

---

## Supported MilkDrop Preset (.milk) Features

We have built-in support for MilkDrop presets (`.milk` files), implementing a multi-pass rendering pipeline and an HLSL-to-GLSL translator:

- **Multi-Pass Pipeline**: 
  - **Warp Pass**: Evaluates the warp shader, which warps the previous frame (`feedback_target`) and writes to an `intermediate_target` texture.
  - **Composite Pass**: Evaluates the composite shader, which reads from `intermediate_target` and applies post-processing/effects to write to the final `render_target`.
  - **Default Fallbacks**: If custom shaders are not defined in the `.milk` preset, the visualizer uses default shaders parameterized by parameters like `fDecay` and `fGammaAdj`.
- **HLSL-to-GLSL Translator**:
  - Automatically maps types (`floatX` → `vecX`, `float2x2` → `mat2`, etc.).
  - Translates common functions (`lerp` → `hlsl_lerp`/`mix`, `frac` → `fract`, `atan2` → `atan`, `ddx`/`ddy` → `dFdx`/`dFdy`, etc.).
  - Resolves C/HLSL-style implicit vector truncation (e.g., multiplying texture lookups with coordinate offsets) by automatically appending `.xy` swizzles.
  - Resolves namespace conflicts (e.g., renaming local `fragColor` declarations in shaders to `local_fragColor` to avoid shadowing the global out variable).
  - Handles scope separation (brace-counting) to keep helper function definitions global while putting global variable declarations inside `main()`.
- **Audio Texture Integration**:
  - Auto-binds the audio texture (`audio_texture` at binding slot 4, `audio_sampler` at binding slot 5).
  - Exposes `get_fft(pos)` and `get_fft_hz(freq)` utility functions to allow custom shaders to react directly to audio.
- **Panic Protection**: Wrap effect initialization in `catch_unwind` to prevent driver or compiler errors in the preset shaders from crashing the application.

**RenderGraph Integration (Phase 5):** The MilkDrop multi-pass pipeline was ported to the unified RenderGraph framework in Phase 5, ensuring consistent scheduling and resource management across all shader types.

---

## Transpilation Constraints & Limitations

Due to WebGPU and WGSL specifications and limitations of the transpiler engine (Naga), some GLSL features are not supported and must be rewritten:

### 1. Matrix Construction from a Single Vector
WGSL does not support constructing a matrix from a single 4-component vector (e.g. `mat2(vec4)`). 
- **Incompatible:** `p.xy *= mat2(cos(t * 0.15 + vec4(0, 11, 33, 0)));`
- **Compatible Rewrite:**
  ```glsl
  vec4 m = cos(t * 0.15 + vec4(0, 11, 33, 0));
  p.xy *= mat2(m.xy, m.zw);
  ```

### 2. Scalar-Vector Binary Operations
WGSL is strictly typed and does not automatically broadcast scalars when doing arithmetic/modulo operations on vectors.
- **Incompatible:** `u % 1024` (where `u` is an `ivec2`)
- **Compatible Rewrite:** `u % ivec2(1024)`

### 3. Precision Qualifiers
Naga's desktop GLSL frontend does not accept precision qualifiers (e.g., `precision highp float;`). These are automatically stripped out by our preprocessor during preset loading, so you do not need to remove them manually.

### 4. Swizzle Operator Assignment
In-place operator assignments to vector swizzles (e.g., `p.xz *= rot` or `v.xy += offset`) are not supported by the transpiler.
- **Incompatible:** `p.xz *= rot1;`
- **Compatible Rewrite:**
  ```glsl
  p.xz = p.xz * rot1;
  ```
  Or using explicit scalar arithmetic (recommended for maximum performance and compatibility):
  ```glsl
  float cos_a = cos(a);
  float sin_a = sin(a);
  float new_px = p.x * cos_a - p.z * sin_a;
  float new_pz = p.x * sin_a + p.z * cos_a;
  p.x = new_px;
  p.z = new_pz;
  ```
  
### 5. Comma-separated Loop Bodies (Naga Limitation)
Naga's GLSL front-end transpiles golfed GLSL loop bodies using comma operators (e.g., `for (...) p = ..., p.z -= ..., o += ...;`) incorrectly, omitting all loop body expressions except the final statement.
- **Incompatible:**
  ```glsl
  for(vec3 r=iResolution;++i<77.;z+=.8*d+1e-3)
      p=vec4(z*normalize(...),.2),
      p.z-=3.,
      o+=...;
  ```
- **Compatible Rewrite:**
  ```glsl
  for(vec3 r=iResolution;++i<77.;z+=.8*d+1e-3) {
      p=vec4(z*normalize(...),.2);
      p.z-=3.;
      o+=...;
  }
  ```

---

## Error Handling

### During Initial Load
Incompatible presets are automatically skipped. A message appears in the info bar:
```
{N} incompatible presets, please see error.log
```
The actual errors are logged to `shader-errors.log` next to the binary.

### During Hot-Reload
When a `.glsl` file is modified while the application is running:
1. The file is re-read and preprocessed
2. Compatible changes are transpiled and the visualizer is updated live
3. Incompatible changes display `[HOT-RELOAD ERROR] {message}` in the info bar for ~2 seconds
4. The effect continues rendering with the last successful shader version until the error is cleared

---

## ShaderToy JSON Format Support

The visualizer supports ShaderToy's native JSON format exported from the ShaderToy API. This format encapsulates multiple render passes (e.g., `Image`, `Buffer A`, `Buffer B`, `Buffer C`, `Buffer D`, `Common`) and input texture/audio channel bindings.

**Multi-Pass Rendering (Phase 5):** The RenderGraph pipeline fully supports ShaderToy multi-pass presets:

1. **Buffer Passes A-D:** Each buffer is executed as a separate render pass in the correct dependency order. Feedback textures are allocated for buffers that sample their own output.
2. **Common Pass:** Helper code from the "common" pass is automatically prepended to each pass that uses it.
3. **Pass Ordering:** The renderer automatically determines correct execution order from input/output dependencies in the JSON.
4. **Audio Binding:** Inputs of type `music`, `musicstream`, or `mic` are dynamically detected and mapped to the audio texture channel.

**Built-in Media Pack (textures / cubemaps / volumes):**

Shadertoy's shared media (`"filepath": "/media/a/<hash>.<ext>"`) is embedded
in the binary from `assets/shadertoy/{textures,cubemaps,volumes}` and bound
automatically — no network access:

- **`texture` inputs** load as 2D textures (Rgba8Unorm, matching Shadertoy's
  `"srgb": "false"` byte semantics). The sampler block's `vflip` flag is
  honored at upload time.
- **`cubemap` inputs** load all six faces (base file = +X face, `_1.._5` the
  remaining WebGL faces) into one cube texture; the WGSL declares
  `texture_cube<f32>` for that channel so vec3-direction `texture` /
  `textureLod` calls work natively.
- **`volume` inputs** parse the `BIN\0` container (dims + bytes-per-texel)
  and bind as `texture_3d<f32>` (R8 or RGBA8).
- **`musicstream` inputs** (SoundCloud shaders) are fed with t-viz's live
  audio FFT exactly like `mic`/`music` inputs.
- Channels referencing hashes outside the embedded pack fall back to the
  dummy texture with a logged warning. Conflicting per-pass declarations for
  one channel degrade to a plain 2D binding.

The pack is pre-downscaled offline (≤256px longest side) via
`cargo run --example downscale_shadertoy_assets` — re-run it whenever new
built-in media is added before rebuilding.

**Preset Name Tagging:** To prevent cache collisions, loaded `.json` presets have `(JSON)` appended to their display name (e.g., `boringuna (JSON)`).
