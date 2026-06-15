# Plan 001: Async GPU Readback with Triple Buffering

## Problem
`GpuRenderer::readback_pixels()` (src/renderer/gpu.rs:971) blocks the main thread with `device.poll(wgpu::PollType::Wait)` waiting for GPU to complete all work before mapping the readback buffer. On Linux/Vulkan this synchronization is significantly slower than Windows/DX12, causing 15-30fps vs 60fps.

## Solution
Implement triple-buffered async readback:
1. **Frame N**: Submit render commands + `copy_texture_to_buffer` + `map_async` on buffer A
2. **Frame N+1**: Submit render commands + `copy_texture_to_buffer` + `map_async` on buffer B; poll/check buffer A mapping
3. **Frame N+2**: Read mapped buffer A; submit render commands + `copy_texture_to_buffer` + `map_async` on buffer C; poll/check buffer B
...and so on, cycling through 3 buffers.

This decouples CPU readback from GPU render pipeline — CPU reads completed frames while GPU works on current frame.

## Files to Modify
- `src/renderer/gpu.rs` — `GpuRenderer` struct, `begin_readback()`, `map_current_write_buffer()`, `readback_pixels()`
- `src/engine/frame.rs` — `downsample_and_output()` call sites

## Implementation Steps

### 1. Extend `GpuRenderer` struct (gpu.rs)
```rust
// Change from 2 to 3 readback buffers
pub readback_buffers: [wgpu::Buffer; 3],
pub mapped_flags: [Arc<AtomicUsize>; 3],
pub mapping_ids: [Arc<AtomicUsize>; 3],
pub current_write_buffer_idx: usize,
pub readback_ready_idx: Option<usize>, // Index of buffer ready to read
```

### 2. Initialize 3 buffers in `GpuRenderer::new()`
```rust
let (readback_buffer_0, padded) = texture::create_readback_buffer(...);
let (readback_buffer_1, _) = texture::create_readback_buffer(...);
let (readback_buffer_2, _) = texture::create_readback_buffer(...);
self.readback_buffers = [readback_buffer_0, readback_buffer_1, readback_buffer_2];
// Initialize all 3 mapped_flags and mapping_ids
```

### 3. Modify `begin_readback()` — non-blocking
```rust
pub fn begin_readback(&self, encoder: &mut wgpu::CommandEncoder) {
    let idx = self.current_write_buffer_idx;
    // Ensure buffer is unmapped (non-blocking check)
    if self.mapped_flags[idx].load(Ordering::SeqCst) != BUFFER_STATE_UNMAPPED {
        self.mapping_ids[idx].fetch_add(1, Ordering::SeqCst);
        self.readback_buffers[idx].unmap();
        self.mapped_flags[idx].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
    }
    texture::copy_texture_to_readback_buffer(encoder, ...);
    // Don't map_async here — do it after submit
}
```

### 4. New `submit_and_map_readback()` — call after `queue.submit()`
```rust
pub fn submit_and_map_readback(&self) {
    let idx = self.current_write_buffer_idx;
    let mapped = Arc::clone(&self.mapped_flags[idx]);
    let mapping_id = self.mapping_ids[idx].fetch_add(1, Ordering::SeqCst) + 1;
    let mapping_ids_clone = Arc::clone(&self.mapping_ids[idx]);

    mapped.store(BUFFER_STATE_MAPPING, Ordering::SeqCst);
    self.readback_buffers[idx].slice(..).map_async(wgpu::MapMode::Read, move |result| {
        if mapping_ids_clone.load(Ordering::SeqCst) == mapping_id {
            if result.is_ok() {
                mapped.store(BUFFER_STATE_MAPPED, Ordering::SeqCst);
            } else {
                mapped.store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
            }
        }
    });
}
```

### 5. Modify `readback_pixels()` — non-blocking poll
```rust
pub fn readback_pixels(&mut self, dest: &mut [u8]) -> Result<(), GpuError> {
    // Check if previous frame's buffer is ready (non-blocking)
    if let Some(ready_idx) = self.readback_ready_idx {
        if self.mapped_flags[ready_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
            // Copy data from ready_idx buffer
            let buffer_slice = self.readback_buffers[ready_idx].slice(..);
            let data = buffer_slice.get_mapped_range();
            // ... copy to dest ...
            drop(data);
            self.mapping_ids[ready_idx].fetch_add(1, Ordering::SeqCst);
            self.readback_buffers[ready_idx].unmap();
            self.mapped_flags[ready_idx].store(BUFFER_STATE_UNMAPPED, Ordering::SeqCst);
            
            // Next frame will use this buffer for writing
            self.readback_ready_idx = None;
            return Ok(());
        }
    }
    
    // No buffer ready yet
    Err(GpuError::NotReady)
}
```

### 6. New `advance_readback_cycle()` — call once per frame
```rust
pub fn advance_readback_cycle(&mut self) {
    // Check if current write buffer finished mapping
    let write_idx = self.current_write_buffer_idx;
    if self.mapped_flags[write_idx].load(Ordering::SeqCst) == BUFFER_STATE_MAPPED {
        self.readback_ready_idx = Some(write_idx);
    }
    // Advance to next buffer for next frame's write
    self.current_write_buffer_idx = (self.current_write_buffer_idx + 1) % 3;
}
```

### 7. Update `engine/frame.rs::downsample_and_output()`
```rust
pub fn downsample_and_output(&mut self, rendered_new_frame: bool, ...) {
    if self.transport.should_render() {
        let mut readback_ok = !rendered_new_frame;
        
        if rendered_new_frame {
            // Start async readback for current frame
            self.gpu_renderer.map_current_write_buffer();
            // Don't wait — just submit
        }
        
        // Try to read completed frame (from 2 frames ago)
        match self.gpu_renderer.readback_pixels(&mut self.pixel_buffer) {
            Ok(()) => readback_ok = true,
            Err(GpuError::NotReady) => {}
            Err(e) => tracing::error!("GPU readback error: {:?}", e),
        }
        
        if readback_ok {
            // ... render to terminal ...
        }
        
        // Advance readback cycle for next frame
        self.gpu_renderer.advance_readback_cycle();
    }
}
```

### 8. Update `GpuRenderer::render_frame()` to call `submit_and_map_readback()`
After `queue.submit()` in `render_frame()`, call the new method.

## Acceptance Criteria
- [ ] Build passes `cargo build --release`
- [ ] No frame blocking on `device.poll(Wait)` in hot path
- [ ] Maintains 60fps on Linux with simple shaders (Equaliser Bars)
- [ ] No visual artifacts (tearing, stale frames)
- [ ] Triple buffer cycle verified via logging (add trace logs)

## Risk Mitigation
- If triple buffering causes memory pressure, fall back to double buffering with `PollType::Wait` only on Linux
- Add `RUST_LOG=trace` debug logs to verify buffer cycling works correctly
- Test with `--dev-mode` hot reload to ensure no deadlocks on shader recompile