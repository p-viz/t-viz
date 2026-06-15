# Plan 006: Adaptive Render Resolution for Complex Shaders

## Problem
The render resolution is fixed at `(grid_width × scale) × (grid_height × scale / 0.5)`. With default `scale=4` and a 120×40 terminal, that's 480×320 = 153,600 pixels. Some shaders (especially multi-pass MilkDrop presets with warp meshes, blur passes, and custom geometry) are GPU-bound at this resolution on Linux, causing sub-60fps. Currently there is no per-frame adaptation — if the GPU can't keep up, the main loop still tries to render all passes at full resolution.

## Solution
Add adaptive resolution scaling: when GPU frame time exceeds the target (e.g., 16ms for 60fps), reduce `scale` by 1 for the next frame. When GPU frame time is well below target (<10ms), increase `scale` back up by 1. This requires the GPU profiling from Plan 002 for feedback.

**Prerequisite:** Plan 002 (GPU Timestamp Queries) must be implemented to provide GPU frame-time data.

## Files to Modify
- `src/renderer/gpu.rs` — Add `adapt_resolution()` method, track GPU time
- `src/engine/frame.rs` — Call adaption logic per frame
- `src/renderer/mod.rs` — `RenderConfig` scale field
- `src/config/cli.rs` — `--adaptive-scale` CLI flag, `--min-scale` / `--max-scale`

## Implementation Steps

### 1. Add CLI flags (src/config/cli.rs)
```rust
/// Enable adaptive resolution scaling based on GPU frame time.
#[arg(long, default_value = "false")]
pub adaptive_scale: bool,

/// Minimum scale (1-8) when adaptive scaling is active.
#[arg(long, default_value_t = 1)]
pub min_scale: u32,

/// Maximum scale (1-8) when adaptive scaling is active.
#[arg(long, default_value_t = 8)]
pub max_scale: u32,
```

### 2. Track GPU frame time in GpuRenderer (gpu.rs)
```rust
pub struct GpuRenderer {
    // ... existing fields ...
    pub last_gpu_frame_time_ms: f32,
    pub adaptive_scale: bool,
    pub min_scale: u32,
    pub max_scale: u32,
}
```

### 3. Add `adapt_resolution()` method (gpu.rs)
```rust
pub fn adapt_resolution(&mut self, target_frame_ms: f32, grid_width: u32, grid_height: u32) -> bool {
    if !self.adaptive_scale {
        return false;
    }
    
    let gpu_time = self.last_gpu_frame_time_ms;
    let mut current_scale = self.config.width / grid_width;
    if current_scale < 1 { current_scale = 1; }
    
    let mut changed = false;
    
    // If GPU is too slow, reduce scale
    if gpu_time > target_frame_ms * 0.9 && current_scale > self.min_scale {
        let new_scale = current_scale - 1;
        tracing::info!(
            "GPU frame time {:.1}ms > {:.0}% target — reducing scale from {} to {}",
            gpu_time, 90.0, current_scale, new_scale
        );
        self.resize(grid_width, grid_height, new_scale).ok();
        changed = true;
    }
    
    // If GPU is fast enough, increase scale
    if gpu_time < target_frame_ms * 0.5 && current_scale < self.max_scale {
        let new_scale = current_scale + 1;
        tracing::info!(
            "GPU frame time {:.1}ms < {:.0}% target — increasing scale from {} to {}",
            gpu_time, 50.0, current_scale, new_scale
        );
        self.resize(grid_width, grid_height, new_scale).ok();
        changed = true;
    }
    
    changed
}
```

### 4. Call every frame in `engine/frame.rs::process_frame()`
```rust
// After app.render_frame() and after GPU timestamps are resolved
if app.gpu_renderer.profiling_enabled && app.gpu_renderer.adaptive_scale {
    if let Some(timings) = app.gpu_renderer.resolve_timestamps() {
        let total_gpu_ms: f32 = timings.iter().sum();
        app.gpu_renderer.last_gpu_frame_time_ms = total_gpu_ms;
        
        let target_ms = 1000.0 / app.cli.refresh_rate as f32;
        app.gpu_renderer.adapt_resolution(target_ms, app.transport.grid.width(), app.transport.grid.height());
        
        // Resize pixel buffer to match new resolution
        let new_size = (app.gpu_renderer.config.width * app.gpu_renderer.config.height * 4) as usize;
        if app.pixel_buffer.len() != new_size {
            app.pixel_buffer.resize(new_size, 0);
        }
    }
}
```

### 5. Smooth scale transitions with hysteresis
Avoid oscillation at boundaries by requiring:
- **Scale down:** GPU time > 90% of target for 3 consecutive frames
- **Scale up:** GPU time < 50% of target for 5 consecutive frames

This prevents the scale from ping-ponging when GPU time hovers near the threshold:

```rust
pub struct AdaptiveScaleState {
    pub consecutive_slow: u32,
    pub consecutive_fast: u32,
    pub current_scale: u32,
}
```

```rust
const SLOW_FRAMES_REQUIRED: u32 = 3;
const FAST_FRAMES_REQUIRED: u32 = 5;
const SLOW_THRESHOLD: f32 = 0.90; // 90% of target
const FAST_THRESHOLD: f32 = 0.50; // 50% of target
```

### 6. Store the adaptive state in GpuRenderer
```rust
pub adaptive_state: AdaptiveScaleState,
```

## Acceptance Criteria
- [ ] Build passes: `cargo build --release`
- [ ] `--adaptive-scale` flag enables adaptive resolution
- [ ] When GPU is saturated (complex MilkDrop preset), scale drops gradually
- [ ] When GPU is idle (simple Equaliser Bars), scale increases back up
- [ ] Scale changes are logged via `tracing::info!`
- [ ] No visual jitter from rapid scale oscillation (hysteresis works)
- [ ] Default behavior unchanged when flag is off

## Repo Conventions to Follow
- Keep the adaptive state struct in `src/renderer/gpu.rs` with the `GpuRenderer` struct
- Use `tracing::info!` for scale changes (matching existing logging, e.g., `gpu.rs:186`)
- The `resize()` method already exists and handles all texture/buffer reallocation (gpu.rs:274-317) — call it directly

## Test Plan
```rust
#[test]
fn test_adaptive_scale_hysteresis_slow() {
    let mut state = AdaptiveScaleState { consecutive_slow: 0, consecutive_fast: 0, current_scale: 4 };
    // Simulate 2 consecutive slow frames (below threshold of 3)
    assert!(!should_scale_down(&mut state, 15.0, 16.0), "2/3 slow should not trigger");
    assert!(!should_scale_down(&mut state, 15.0, 16.0), "2/3 slow should not trigger");
    // 3rd slow frame
    assert!(should_scale_down(&mut state, 15.0, 16.0), "3/3 slow should trigger");
}
```

## Maintenance Note
- If shader complexity distribution changes (e.g., new built-in effects), the thresholds may need tuning
- The `resize()` call recreates all GPU textures and buffers — this is O(render_target_size) and takes ~1ms. This is acceptable for infrequent scale changes (every 3-5 frames at most) but would be problematic if oscillating
- The hysteresis counters are reset on each scale change, preventing rapid re-triggering
