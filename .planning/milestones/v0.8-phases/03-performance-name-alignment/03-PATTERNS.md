# Phase 3: Performance & Name Alignment - Pattern Map

**Mapped:** 2026-05-30
**Files analyzed:** 14 new/modified files
**Analogs found:** 14 / 14

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|
| `src/shaders/milkdrop.rs` | utility | transform | `src/shaders/milkdrop_rewriter.rs` | role-match |
| `src/shaders/transpile.rs` | utility | transform | `src/shaders/milkdrop_rewriter.rs` | role-match |
| `src/shaders/isf.rs` | utility | transform | `src/shaders/milkdrop_rewriter.rs` | role-match |
| `src/shaders/shadertoy.rs` | utility | transform | `src/shaders/milkdrop_rewriter.rs` | role-match |
| `src/shaders/milkdrop_rewriter.rs` | utility | transform | `src/shaders/milkdrop_rewriter.rs` (self) | exact |
| `src/main.rs` (FFT lock) | controller | request-response | `src/renderer/gpu.rs` | role-match |
| `src/main.rs` (frame limiter) | controller | request-response | `src/config/cli.rs` | role-match |
| `src/vis/dynamic_effect.rs` | component | GPU render | `src/fft/processor.rs` | role-match |
| `src/vis/spectrogram.rs` | component | GPU render | `src/fft/processor.rs` | role-match |
| `src/vis/equaliser_bars.rs` | component | GPU render | `src/fft/processor.rs` | role-match |
| `src/vis/glitch.rs` | component | GPU render | `src/fft/processor.rs` | role-match |
| `src/vis/effect_registry.rs` | service | CRUD | `src/fft/processor.rs` | role-match |
| `src/vis/bind_group.rs` | utility | request-response | `src/fft/processor.rs` | role-match |
| `src/audio/player.rs` | service | streaming | `src/fft/processor.rs` | role-match |

## Pattern Assignments

### `src/shaders/milkdrop.rs` (utility, transform) — PERF-01

**Analog:** `src/shaders/milkdrop_rewriter.rs` (OnceLock pattern, lines 1-8)

**Imports pattern** (milkdrop_rewriter.rs lines 1-4):
```rust
use std::sync::{Mutex, OnceLock};

static G_MEGABUF: OnceLock<Mutex<HashMap<usize, f64>>> = OnceLock::new();

pub fn get_gmegabuf() -> &'static Mutex<HashMap<usize, f64>> {
    G_MEGABUF.get_or_init(|| Mutex::new(HashMap::new()))
}
```

**LazyLock pattern for static regexes** (new pattern — no direct analog in codebase, but `std::sync::LazyLock` is the stdlib equivalent of OnceLock for lazy initialization):
```rust
use std::sync::LazyLock;
use regex::Regex;

// File-level static regex — compiled once on first access
static RE_TEX2D_3: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)")
        .expect("Invalid tex2D 3-arg regex pattern")
});
```

**Current pattern** (milkdrop.rs lines 526-534 — regex created per call):
```rust
let re_tex2d_3 = Regex::new(r"\btex2D\s*\(\s*([^,()]+)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*,\s*((?:[^()]+|\([^()]*\))*)\s*\)").unwrap();
let s = re_tex2d_3.replace_all(source, "texture($1, fract(($2) + ($3))).xyz").to_string();
```

**Regex patterns to cache in milkdrop.rs** (all static — lines 500, 526, 529, 532, 535, 540, 545, 585, 593, 597, 599, 601, 603, 605, 607, 609, 613, 615, 617, 619, 621, 623, 627):
Lines 585-627 show the translation function:
```rust
pub fn translate_milkdrop_hlsl_to_glsl(hlsl: &str, _is_warp: bool, _tex_wrap: bool, _preset: Option<&MilkDropPreset>) -> String {
    let mut glsl = hlsl.to_string().replace("fragColor", "local_fragColor");
    let re_int = regex::Regex::new(r"(?m)(^|[^a-zA-Z0-9_.])(\d+)([^0-9_.]|$)").unwrap();
    // ...
    let re_space_paren = regex::Regex::new(r"\b([a-zA-Z0-9_]+)\s+\(").unwrap();
    let re_float = regex::Regex::new(r"\bfloat1\b").unwrap();
    // ... (many more)
}
```

**Transform:** Each of the ~27 static `Regex::new(...)` calls in `translate_milkdrop_hlsl_to_glsl()` and `generate_milkdrop_injection()` becomes a `LazyLock<Regex>` file-level static.

---

### `src/shaders/transpile.rs` (utility, transform) — PERF-01

**Analog:** `src/shaders/milkdrop_rewriter.rs` (OnceLock pattern, lines 1-8)

**Current regex-at-call-site pattern** (lines 185-187):
```rust
pub fn rewrite_amod_swizzle(glsl: &str) -> String {
    let amod_swizzle_re = Regex::new(
        r"(?m)^([ \t]*)([^ \t=\n][^=\n]*)\s*=\s*amod\(([^,]+),([^,]+),([^,]+),\s*(\w+)\.(\w+)\)\s*;"
    ).unwrap();
    amod_swizzle_re.replace_all(glsl, "...").to_string()
}
```

**Current pattern of dynamic regexes** (lines 228, 264 — CANNOT cache):
```rust
let call_re = Regex::new(&format!(r"\b{}\b\s*\(([^)]*)\)", func_name)).unwrap();
// AND
let param_ref_re = Regex::new(&format!(r"\b{}\b", p_name)).unwrap();
```

**Current pattern of static regexes** (lines 290, 294, 301-309 — CAN cache):
```rust
let const_int_re = Regex::new(r"(?m)^\s*const\s+int\s+(\w+)\s*=\s*(\d+)\s*;").unwrap();
let precision_re = Regex::new(r"\bprecision\s+\w+\s+\w+\s*;").unwrap();
let re = regex::Regex::new(r"(?m)^\s*uniform\s+sampler2D\s+iChannel\d\s*;\s*\n?").unwrap();
let re2 = regex::Regex::new(r"sampler2D\s+\w+;\s*\n?").unwrap();
let block_re = regex::Regex::new(
    r"layout\(binding\s*=\s*\d+\)\s+uniform\s+iChannelBlock\s*\{[^}]*\};\s*\n?",
).unwrap();
```

**Dynamic regexes in `postprocess_wgsl()`** (lines 324-393 — 60 regexes in for-loop, CANNOT cache as individual statics):
```rust
pub fn postprocess_wgsl(wgsl: &str) -> String {
    let mut result = wgsl.to_string();
    for n in 0..10 {
        let re_sample = regex::Regex::new(&format!(
            r"(?ms)fn\s+ichannel_sample_{}_\s*\(\s*([a-zA-Z0-9_]+)\s*:\s*vec2<f32>\s*\)\s*->\s*vec4<f32>\s*\{{[^}}]*\}}", n
        )).unwrap();
        // ... 5 more per iteration ...
    }
}
```
**Note:** These 60 regexes are dynamically parameterized by channel index (0-9). They are called per-preset-load (not per-frame) so not a hot path. Per RESEARCH.md recommendation, leave as-is.

**Static regexes to cache:**
- Line 185: `rewrite_amod_swizzle` regex
- Line 194: `resolve_sampler2d_parameters` regex  
- Lines 290, 294, 301, 303, 307: `preprocess_for_naga` regexes (5 total)
- Line 652: `detect_ichannel_references` regex

---

### `src/shaders/isf.rs` (utility, transform) — PERF-01

**Analog:** `src/shaders/milkdrop_rewriter.rs` (OnceLock pattern, lines 1-8)

**Current static regexes** (lines 58, 65, 294, 296, 308, 328, 342 — CAN cache):
```rust
// extract_isf_block (lines 58, 65):
let re_shaderdata = Regex::new(r"/\*\*\s*SHADERDATA\s*\n?(.*?)\n?\s*\*/").unwrap();
let re_isf = Regex::new(r"(?s)/\*[\s\n]*(\{.*?\})[\s\n]*\*/").unwrap();

// transpile_isf (lines 294, 296, 308, 328, 342):
let re_isf = Regex::new(r"(?s)/\*[\s\n]*(\{.*?\})[\s\n]*\*/").unwrap();
let re_shaderdata = Regex::new(r"/\*\*\s*SHADERDATA\s*\n?(.*?)\n?\s*\*/").unwrap();
let re_uniform = Regex::new(r"(?m)^\s*uniform\s+(\w+)\s+(\w+)\s*;\s*").unwrap();
let re_inputs = Regex::new(r"(?m)^\s*(varying|in)\s+[^;]+;\s*\n?").unwrap();
let re_main = Regex::new(r"(?m)\bvoid\s+main\s*\(\s*[^)]*\)\s*\{").unwrap();
```

**Dynamic regex** (line 301 — CANNOT cache, uses `format!()`):
```rust
let re = Regex::new(&format!(r"\b{}\b", old_name)).unwrap();
```

---

### `src/shaders/shadertoy.rs` (utility, transform) — PERF-01

**Analog:** `src/shaders/milkdrop_rewriter.rs` (OnceLock pattern, lines 1-8)

**Current static regexes** (lines 28, 70, 152, 172, 182, 207, 260 — CAN cache):
```rust
// line 28: check_matrix_constructors
let mat_re = Regex::new(r#"\b(mat[34])\s*\("#).unwrap();

// line 70: check_modulo_compatibility
let decl_re = Regex::new(r#"\b(ivec[234]|vec[234]|uvec[234])\s+(\w+)\b"#).unwrap();

// line 152: check_compatibility
let re_swizzle_op = Regex::new(r#"\b\w+\.(xy|xz|yz|xyz|rgb|xyzw|xz)\s*(\*=|\+=|-=|/=)"#).unwrap();

// line 172: normalize_version
let version_re = Regex::new(r"(?m)^\s*#\s*version\s+\d+\s*(core|es|compatibility)\s*$").unwrap();

// line 182: detect_uniform_block
let block_re = Regex::new(r#"uniform\s+(std140|std430|packed|buffer)?\s*(\w+)\s*\{"#).unwrap();

// line 207: find_uniform_block_span
let block_re = Regex::new(r#"uniform\s+(std140|std430|packed|buffer)?\s*(\w+)\s*\{"#).unwrap();

// line 260: inject_shadertoy_preamble
let main_image_re = Regex::new(r"\bmainImage\b").unwrap();
```

---

### `src/shaders/milkdrop_rewriter.rs` (utility, transform) — PERF-01

**Analog:** Self (already has OnceLock pattern at lines 1-8)

**Current regexes** (lines 88, 98 — CAN cache):
```rust
pub fn rewrite_buffer_expressions(glsl: &str) -> String {
    let re_hex = regex::Regex::new(r"(?i)\$x([0-9a-f]+)").unwrap();
    // ... 
    let re_char = regex::Regex::new(r"\$'([^'])'").unwrap();
    // ...
}
```

**Target LazyLock pattern:**
```rust
static RE_HEX: LazyLock<Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)\$x([0-9a-f]+)").expect("Invalid hex regex pattern")
});
static RE_CHAR: LazyLock<Regex> = LazyLock::new(|| {
    regex::Regex::new(r"\$'([^'])'").expect("Invalid char regex pattern")
});
```

---

### `src/main.rs` (FFT lock section, lines 716-771) — PERF-02

**Analog:** `src/renderer/gpu.rs` (Mutex poison recovery pattern, lines 219, 247, 259, etc.)

**Current triple-lock pattern** (lines 722-771):
```rust
// Lock 1
{
    let buf = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
    let to_copy = buf.len().min(samples.len());
    let start_idx = buf.len().saturating_sub(to_copy);
    samples[..to_copy].copy_from_slice(&buf[start_idx..start_idx + to_copy]);
}

// Lock 2
let waveform: [f32; 512] = {
    let buf = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
    let mut wave = [0.0f32; 512];
    let to_copy = buf.len().min(512);
    let start_idx = buf.len().saturating_sub(to_copy);
    wave[..to_copy].copy_from_slice(&buf[start_idx..start_idx + to_copy]);
    wave
};

// Lock 3
let fft_samples = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
// ... compute RMS ...
```

**Existing poison-recovery pattern** (from `src/renderer/gpu.rs` line 219 and `src/vis/effect_registry.rs` lines 9-11):
```rust
// gpu.rs pattern:
*self.effects.lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);

// effect_registry.rs helper:
fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
```

**Target single-lock pattern:**
```rust
// Single lock — captures consistent snapshot
let (samples, waveform, rms_l, rms_r) = {
    let guard = fft_buf.lock().unwrap_or_else(|e| e.into_inner());

    // 1. Copy samples for FFT
    let to_copy = guard.len().min(FFT_SIZE);
    let start_idx = guard.len().saturating_sub(to_copy);
    let samples: Vec<f32> = guard[start_idx..start_idx + to_copy].to_vec();

    // 2. Copy waveform
    let mut waveform = [0.0f32; 512];
    let wc = guard.len().min(512);
    let ws = guard.len().saturating_sub(wc);
    waveform[..wc].copy_from_slice(&guard[ws..ws + wc]);

    // 3. Compute RMS
    let sample_len = guard.len();
    let (rms_l, rms_r) = if sample_len >= 2 {
        let count = sample_len / 2;
        let mut sum_l = 0.0f32;
        let mut sum_r = 0.0f32;
        for i in 0..count {
            sum_l += guard[i * 2] * guard[i * 2];
            sum_r += guard[i * 2 + 1] * guard[i * 2 + 1];
        }
        ((sum_l / count as f32).sqrt(), (sum_r / count as f32).sqrt())
    } else {
        let sum: f32 = guard.iter().map(|s| s * s).sum();
        let rms = if sample_len > 0 { (sum / sample_len as f32).sqrt() } else { 0.0 };
        (rms, rms)
    };

    (samples, waveform, rms_l, rms_r)
};
// guard dropped here — buffer is unlocked
```

---

### `src/main.rs` (frame limiter, lines 888-893) — CFG-02

**Analog:** `src/config/cli.rs` (lines 28-31 — refresh_rate definition)

**Current hardcoded pattern** (lines 888-893):
```rust
// Frame rate limiting (target 60fps = 16666 microseconds per frame)
let target_frame_time = std::time::Duration::from_micros(16666);
let elapsed = now.elapsed();
if elapsed < target_frame_time {
    std::thread::sleep(target_frame_time - elapsed);
}
```

**Existing `refresh_rate` variable** (main.rs line 206):
```rust
let refresh_rate = cli.refresh_rate.clamp(10, 60);
```

**Existing `now` capture** (main.rs lines 449-451):
```rust
let now = Instant::now();
let delta = now.duration_since(last_frame);
last_frame = now;
```

**Existing `last_frame` variable** (main.rs line 440):
```rust
let mut last_frame = Instant::now();
```

**Target pattern** (use `refresh_rate` and `last_frame.elapsed()`):
```rust
// Frame rate limiting (target user-configured FPS)
let target_frame_time = std::time::Duration::from_micros(1_000_000 / refresh_rate as u64);
let frame_elapsed = last_frame.elapsed();
if frame_elapsed < target_frame_time {
    std::thread::sleep(target_frame_time - frame_elapsed);
}
```

---

### `src/vis/dynamic_effect.rs` (component, GPU render) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71, 90)

**Current `.as_ref().unwrap()` pattern** (34 occurrences throughout):
```rust
// Line 279-281:
self.bind_group_layout.as_ref().unwrap(),
self.uniform_buffer.as_ref().unwrap(),
self.storage_buffer.as_ref().unwrap(),
self.sampler.as_ref().unwrap(),

// Line 311:
bind_group_layouts: &[self.bind_group_layout.as_ref().unwrap()],

// Lines 320-321:
self.warp_wgsl_source.as_ref().unwrap(),
self.composite_wgsl_source.as_ref().unwrap(),

// Lines 419, 424:
self.uniform_buffer.as_ref().unwrap(),
self.storage_buffer.as_ref().unwrap(),

// Line 434:
self.isf_uniform_buffer.as_ref().unwrap(),

// Line 495:
pass.set_vertex_buffer(0, self.geom_vertex_buffer.as_ref().unwrap().slice(..));

// Lines 534-535:
pass.set_bind_group(0, self.warp_bind_group.as_ref().unwrap(), &[]);
pass.set_vertex_buffer(0, self.vertex_buffer.as_ref().unwrap().slice(..));

// Lines 555, 572-573, 583-585, 588, 600-602, 605, 624-626, 629, 641-643, 646:
// (same pattern repeated in bind_audio_texture, bind_textures, and render)
```

**Target pattern** (from `src/fft/processor.rs` lines 69-71):
```rust
let fft = self.fft.as_mut().expect("FFT processor not initialized");
let input_buffer = self.input_buffer.as_mut().expect("Input buffer not initialized");
let spectrum_buffer = self.spectrum_buffer.as_mut().expect("Spectrum buffer not initialized");
```

**Specific replacements for dynamic_effect.rs:**
```rust
// BEFORE:
self.bind_group_layout.as_ref().unwrap(),

// AFTER:
self.bind_group_layout.as_ref().expect("bind_group_layout: set in init()"),
```

**Naming convention for expect messages:** `"{field_name}: {reason}"` — field name first, then why it should exist.
```rust
self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()")
self.storage_buffer.as_ref().expect("storage_buffer: set in init()")
self.sampler.as_ref().expect("sampler: set in init()")
self.warp_wgsl_source.as_ref().expect("warp_wgsl_source: set in init() for MilkDrop effects")
self.composite_wgsl_source.as_ref().expect("composite_wgsl_source: set in init() for MilkDrop effects")
self.isf_uniform_buffer.as_ref().expect("isf_uniform_buffer: set in init() for ISF effects")
self.geom_vertex_buffer.as_ref().expect("geom_vertex_buffer: set in update() for geometry passes")
self.vertex_buffer.as_ref().expect("vertex_buffer: set in init() for MilkDrop effects")
self.warp_bind_group.as_ref().expect("warp_bind_group: recreated in bind_textures()")
self.composite_bind_group.as_ref().expect("composite_bind_group: recreated in bind_textures()")
self.bind_group.as_ref().expect("bind_group: recreated in bind_textures()")
```

---

### `src/vis/spectrogram.rs` (component, GPU render) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71)

**Current unwrap locations** (lines 67-71, 163, 168, 174, 185, 214, 241, 286-287):
```rust
// Line 67-71: texture view creation in init()
let view = self.texture.as_ref().unwrap()
    .create_view(&wgpu::TextureViewDescriptor::default());

// Line 163: bind group creation in init()
resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),

// Line 168:
resource: wgpu::BindingResource::TextureView(self.texture_view.as_ref().unwrap()),

// Line 174:
resource: wgpu::BindingResource::Sampler(self.sampler.as_ref().unwrap()),

// Line 185:
resource: wgpu::BindingResource::Sampler(self.sampler.as_ref().unwrap()),

// Line 214: update()
self.uniform_buffer.as_ref().unwrap(),

// Line 241: update()
texture: self.texture.as_ref().unwrap(),

// Line 286-287: render()
pass.set_pipeline(self.pipeline.as_ref().unwrap());
pass.set_bind_group(0, self.bind_group.as_ref().unwrap(), &[]);
```

**Target pattern** (all `.unwrap()` → `.expect("field: set in init()")`):
```rust
let view = self.texture.as_ref().expect("texture: set in init()")
    .create_view(&wgpu::TextureViewDescriptor::default());

// In bind group:
resource: self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()").as_entire_binding(),
resource: wgpu::BindingResource::TextureView(
    self.texture_view.as_ref().expect("texture_view: set in init()"),
),
resource: wgpu::BindingResource::Sampler(
    self.sampler.as_ref().expect("sampler: set in init()"),
),

// In update():
self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()"),
self.texture.as_ref().expect("texture: set in init()"),

// In render():
pass.set_pipeline(self.pipeline.as_ref().expect("pipeline: set in init()"));
pass.set_bind_group(0, self.bind_group.as_ref().expect("bind_group: set in init()"), &[]);
```

---

### `src/vis/equaliser_bars.rs` (component, GPU render) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71)

**Current unwrap locations** (lines 126, 130, 140, 167, 172, 198-199):
```rust
// init() — bind group entries:
resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),  // line 126
resource: self.storage_buffer.as_ref().unwrap().as_entire_binding(),  // line 130
resource: wgpu::BindingResource::Sampler(self.sampler.as_ref().unwrap()),  // line 140

// update():
self.uniform_buffer.as_ref().unwrap(),  // line 167
self.storage_buffer.as_ref().unwrap(),  // line 172

// render():
pass.set_pipeline(self.pipeline.as_ref().unwrap());       // line 198
pass.set_bind_group(0, self.bind_group.as_ref().unwrap(), &[]);  // line 199
```

**Target:** All `.unwrap()` → `.expect("field: set in init()")`

---

### `src/vis/glitch.rs` (component, GPU render) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71)

**Current unwrap locations** (lines 65, 87, 113-114):
```rust
// init() — bind group:
resource: self.uniform_buffer.as_ref().unwrap().as_entire_binding(),  // line 65

// update():
self.uniform_buffer.as_ref().unwrap(),  // line 87

// render():
pass.set_pipeline(self.pipeline.as_ref().unwrap());       // line 113
pass.set_bind_group(0, self.bind_group.as_ref().unwrap(), &[]);  // line 114
```

**Target:** All `.unwrap()` → `.expect("field: set in init()")`

---

### `src/vis/effect_registry.rs` (service, CRUD) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71)

**Current unwrap locations** (lines 128, 158):
```rust
// line 128:
return Ok(&mut self.cache.last_mut().unwrap().1);

// line 158:
Ok(&mut self.cache.last_mut().unwrap().1)
```

**Target:**
```rust
return Ok(&mut self.cache.last_mut().expect("cache: non-empty — just inserted").1);
```

---

### `src/vis/bind_group.rs` (utility, request-response) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71)

**Current unwrap** (line 5):
```rust
pub fn dummy_view_helper(tex: &Option<wgpu::Texture>) -> wgpu::TextureView {
    tex.as_ref().unwrap().create_view(&wgpu::TextureViewDescriptor::default())
}
```

**Target:**
```rust
pub fn dummy_view_helper(tex: &Option<wgpu::Texture>) -> wgpu::TextureView {
    tex.as_ref().expect("dummy_texture: created in DynamicEffect::init() or equivalent")
        .create_view(&wgpu::TextureViewDescriptor::default())
}
```

---

### `src/audio/player.rs` (service, streaming) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect/Error pattern, lines 69-71)

**Current production unwraps** (lines 193, 221, 362, 366):

**Line 193 — `loaded_audio` unwrap:**
```rust
let loaded = self.loaded_audio.as_ref().unwrap().clone();
```
**Target:** (play() already returns `Result<(), PlayerError>` — use `?`):
```rust
let loaded = self.loaded_audio.as_ref()
    .ok_or_else(|| PlayerError::Config("No audio loaded before play()".to_string()))?
    .clone();
```

**Line 221 — resampler init:**
```rust
.expect("FFT resampler init"),
```
**Rationale:** This is already using `.expect()`, which is the target pattern. Keep as-is or change to `?` with `PlayerError`:
```rust
.map_err(|e| PlayerError::Config(format!("FFT resampler init: {}", e)))?;
```

**Lines 362, 366 — `InterleavedSlice::new` unwraps:**
```rust
InterleavedSlice::new(&chunk, ch, needed).unwrap();           // line 362
InterleavedSlice::new_mut(&mut out_buf, ch, max_output).unwrap();  // line 366
```
**Target** (use `.expect()` since params are hardcoded constants — invariant violation):
```rust
InterleavedSlice::new(&chunk, ch, needed)
    .expect("InterleavedSlice::new: valid params (ch, needed are hardcoded)");
InterleavedSlice::new_mut(&mut out_buf, ch, max_output)
    .expect("InterleavedSlice::new_mut: valid params (ch, max_output are hardcoded)");
```

---

### `src/shaders/math_engine.rs` (utility, transform) — SAFE-06

**Analog:** `src/fft/processor.rs` (expect pattern, lines 69-71)

**Current production unwrap locations** (lines 81, 94, 105, 117, 133, 394, 412, 413, 417, 418):
```rust
// Regex at line 133 (covered by PERF-01 caching):
let re_var = regex::Regex::new(r"\b[a-zA-Z_][a-zA-Z0-9_]*\b").unwrap();

// evalexpr context value access — replace with expect:
let zoom_val = engine.context.get_value("zoom").unwrap().as_float().unwrap();
let aspectx = engine.context.get_value("aspectx").unwrap().as_float().unwrap();
let aspecty = engine.context.get_value("aspecty").unwrap().as_float().unwrap();
let pixelsx = engine.context.get_value("pixelsx").unwrap().as_float().unwrap();
let pixelsy = engine.context.get_value("pixelsy").unwrap().as_float().unwrap();
```

**Target pattern** (context values always present when engine is initialized — use `.expect()`):
```rust
let zoom_val = engine.context.get_value("zoom")
    .expect("zoom: set during MathEngine init")
    .as_float()
    .expect("zoom: is a float");
```

---

## Shared Patterns

### Mutex Poison Recovery
**Source:** `src/vis/effect_registry.rs` lines 9-11, `src/renderer/gpu.rs` lines 219, 247, 259
**Apply to:** `src/main.rs` (FFT lock section — already using this pattern)

```rust
// effect_registry.rs helper function:
fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// gpu.rs inline usage:
*self.effects.lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);

// main.rs existing usage (PERF-02 — already using this pattern):
fft_buf.lock().unwrap_or_else(|e| e.into_inner())
```

### Option `.expect()` Pattern (SAFE-06)
**Source:** `src/fft/processor.rs` lines 69-71
**Apply to:** All vis/* files, player.rs, math_engine.rs (non-test unwrap replacement)

```rust
// Canonical pattern:
let fft = self.fft.as_mut().expect("FFT processor not initialized");
let input_buffer = self.input_buffer.as_mut().expect("Input buffer not initialized");
let spectrum_buffer = self.spectrum_buffer.as_mut().expect("Spectrum buffer not initialized");

// .as_ref() variant for immutable access:
self.uniform_buffer.as_ref().expect("uniform_buffer: set in init()")
```

Error messages follow the convention: `"{field_name}: {reason}"` — field name first, then why it should be non-None at this point.

### Static LazyLock Regex Pattern (PERF-01)
**Source:** `src/shaders/milkdrop_rewriter.rs` lines 1-8 (OnceLock pattern serves as closest existing analog)
**Apply to:** All shader files (milkdrop.rs, transpile.rs, isf.rs, shadertoy.rs, milkdrop_rewriter.rs)

```rust
use std::sync::LazyLock;

// File-level static regex, compiled once on first access
static RE_MY_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"...static pattern...")
        .expect("descriptive message about the regex purpose")
});
```

**Rules for LazyLock:**
- Only cache patterns where `Regex::new()` receives a string literal (no `format!()` or string concatenation)
- Dynamic patterns (with `format!()`) must remain as local variables
- All cached regexes are independent — no LazyLock static depends on another

### Frame Limiter Config (CFG-02)
**Source:** `src/main.rs` lines 440-451 (existing `last_frame` / `now` capture) and line 206 (`refresh_rate` clamp)
**Apply to:** `src/main.rs` frame limiter block

```rust
// refresh_rate is already clamped at line 206:
let refresh_rate = cli.refresh_rate.clamp(10, 60);

// At the top of the frame loop, last_frame is already captured:
let now = Instant::now();
let delta = now.duration_since(last_frame);
last_frame = now;

// Frame limiter at bottom of loop:
let target_frame_time = Duration::from_micros(1_000_000 / refresh_rate as u64);
let frame_elapsed = last_frame.elapsed();  // Use last_frame, not now
if frame_elapsed < target_frame_time {
    std::thread::sleep(target_frame_time - frame_elapsed);
}
```

### Error Propagation with `?` and `PlayerError`
**Source:** `src/audio/player.rs` lines 70, 185 (existing `?` + `PlayerError` pattern)
**Apply to:** `src/audio/player.rs` loaded_audio unwrap (line 193)

```rust
// Existing pattern (new() returns Result<Self, PlayerError> — line 70):
pub fn new(loaded: LoadedAudio, track_meta: Option<TrackMeta>) -> Result<Self, PlayerError> {
    // ...
    let stream = device.build_output_stream(&config, stream_callback, err_fn, None)
        .map_err(|e| PlayerError::BuildStream(e.to_string()))?;
    // ...
}

// Target for loaded_audio (line 193 — play() already returns Result):
let loaded = self.loaded_audio.as_ref()
    .ok_or_else(|| PlayerError::Config("No audio loaded before play()".to_string()))?
    .clone();
```

## No Analog Found

All 14 files have close analogs in the existing codebase. No file requires external patterns.

| File | Role | Data Flow | Reason |
|------|------|-----------|--------|
| (none) | — | — | All files have existing analogs |

## Metadata

**Analog search scope:** `src/` (all Rust source files)
**Files scanned:** ~60 `.rs` files
**Pattern extraction date:** 2026-05-30
