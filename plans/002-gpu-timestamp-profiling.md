# Plan 002: GPU Timestamp Queries for Profiling

## Problem
No visibility into whether GPU or CPU is the bottleneck. On Linux, Vulkan timestamp queries can measure GPU frame time precisely, enabling data-driven optimization instead of guessing.

## Solution
Add wgpu timestamp query support to measure:
- GPU render time per frame
- GPU readback copy time
- Shader execution time (per pass for multi-pass effects)

## Files to Modify
- `src/renderer/gpu.rs` — Add query sets, resolve buffers, timing logic
- `src/engine/frame.rs` — Log GPU timings
- `src/renderer/RenderConfig` — Add `enable_profiling` flag

## Implementation Steps

### 1. Add profiling config to `RenderConfig` (src/renderer/mod.rs)
```rust
pub struct RenderConfig {
    // ... existing fields ...
    pub enable_profiling: bool,
}
```

### 2. Extend `GpuRenderer` struct (gpu.rs)
```rust
pub struct GpuRenderer {
    // ... existing fields ...
    // Timestamp queries
    pub query_set: Option<wgpu::QuerySet>,
    pub resolve_buffer: Option<wgpu::Buffer>,
    pub resolve_buffer_mapped: Option<wgpu::Buffer>,
    pub timestamp_period: f32, // nanoseconds per tick
    pub frame_query_index: u32,
    pub profiling_enabled: bool,
}
```

### 3. Initialize timestamp queries in `GpuRenderer::new()`
```rust
let profiling_enabled = config.enable_profiling;
let (query_set, resolve_buffer, timestamp_period) = if profiling_enabled {
    let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
        label: Some("Timestamp Query Set"),
        count: 10, // Enough for multiple timestamps per frame
        ty: wgpu::QueryType::Timestamp,
    });
    
    let resolve_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Timestamp Resolve Buffer"),
        size: 10 * 8, // 10 timestamps * 8 bytes (u64)
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    
    let timestamp_period = queue.get_timestamp_period();
    
    (Some(query_set), Some(resolve_buffer), timestamp_period)
} else {
    (None, None, 0.0)
};
```

### 4. Add timestamp writes to render passes
In `render_frame()`, wrap render passes with timestamp writes:

```rust
// At frame start
if let Some(query_set) = &self.query_set {
    encoder.write_timestamp(query_set, self.frame_query_index);
    self.frame_query_index += 1;
}

// Before main render pass
if let Some(query_set) = &self.query_set {
    encoder.write_timestamp(query_set, self.frame_query_index);
    self.frame_query_index += 1;
}

// After main render pass
if let Some(query_set) = &self.query_set {
    encoder.write_timestamp(query_set, self.frame_query_index);
    self.frame_query_index += 1;
}

// Before readback copy
if let Some(query_set) = &self.query_set {
    encoder.write_timestamp(query_set, self.frame_query_index);
    self.frame_query_index += 1;
}

// After readback copy
if let Some(query_set) = &self.query_set {
    encoder.write_timestamp(query_set, self.frame_query_index);
    self.frame_query_index += 1;
}

// Resolve queries at end of frame
if let (Some(query_set), Some(resolve_buffer)) = (&self.query_set, &self.resolve_buffer) {
    encoder.resolve_query_set(query_set, 0..self.frame_query_index, resolve_buffer, 0);
}
```

### 5. Add async readback of resolve buffer
```rust
pub fn resolve_timestamps(&mut self) -> Option<Vec<f32>> {
    if !self.profiling_enabled {
        return None;
    }
    
    let resolve_buffer = self.resolve_buffer.as_ref()?;
    let mapped_buffer = self.resolve_buffer_mapped.get_or_insert_with(|| {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Timestamp Mapped Buffer"),
            size: 10 * 8,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        })
    });
    
    let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("Timestamp Resolve Encoder"),
    });
    encoder.copy_buffer_to_buffer(resolve_buffer, 0, mapped_buffer, 0, 10 * 8);
    self.queue.submit(std::iter::once(encoder.finish()));
    
    // Map async and return when ready (similar to readback pattern)
    // For simplicity, use blocking poll here since it's infrequent
    let _ = self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
    
    let slice = mapped_buffer.slice(..);
    let data = slice.get_mapped_range();
    let timestamps: Vec<u64> = bytemuck::cast_slice(&data).to_vec();
    drop(data);
    mapped_buffer.unmap();
    
    // Convert to milliseconds
    let mut results = Vec::new();
    for i in 1..timestamps.len() {
        let delta = (timestamps[i] - timestamps[i-1]) as f32 * self.timestamp_period / 1_000_000.0;
        results.push(delta);
    }
    
    self.frame_query_index = 0; // Reset for next frame
    Some(results)
}
```

### 6. Log timings in `engine/frame.rs::process_frame()`
```rust
if app.gpu_renderer.profiling_enabled {
    if let Some(timings) = app.gpu_renderer.resolve_timestamps() {
        if timings.len() >= 4 {
            tracing::info!(
                "GPU Timing: frame_start_to_render={:.2}ms render_pass={:.2}ms render_to_copy={:.2}ms copy={:.2}ms total={:.2}ms",
                timings[0], timings[1], timings[2], timings[3],
                timings.iter().sum::<f32>()
            );
        }
    }
}
```

### 7. Enable via CLI (src/config/cli.rs)
```rust
#[arg(long, default_value = "false")]
pub profile_gpu: bool,
```

Pass to `RenderConfig` in `app.rs`.

## Acceptance Criteria
- [ ] Build passes `cargo build --release`
- [ ] `--profile-gpu` flag enables timestamp collection
- [ ] Logs show GPU render time, copy time, total frame time in ms
- [ ] Overhead < 0.5ms per frame when enabled
- [ ] Works with both single-pass and multi-pass effects

## Risk Mitigation
- Timestamp queries require `wgpu::Features::TIMESTAMP_QUERY` + `wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS` (wgpu 29) — check both
- If unsupported, silently disable profiling with warning
- Only allocate query resources when explicitly enabled