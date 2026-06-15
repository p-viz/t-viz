# Plan 003: Optimize CPU Pixel Conversion

## Problem
`pixels_to_grid()` in `src/transport/convert.rs:41-119` iterates over every render-target pixel with nested loops per grid cell. At default scale=4 on a 120x40 terminal, that's 153,600 pixels/frame (480×320). Each pixel triggers luminance calculations, active-pixel counting, and per-cell averaging. At 60fps this is ~9M pixel ops/sec on a single CPU core — a significant bottleneck on Linux where GPU readback is already slower.

## Solution
Optimize the CPU-side pixel → terminal grid conversion with three independent improvements:

### A. SIMD-Accelerated Luminance & Active-Pixel Detection
Use `core::simd` (nightly) or a `portable_simd` polyfill to process 4/8/16 pixels at once for:
- Max-channel check (`r.max(g).max(b) > 20`) — active pixel detection
- Luminance computation (`0.299r + 0.587g + 0.114b`)

### B. Pre-compute Grid Regions
Compute `py_start, py_end, px_start, px_end` once per cell (not per pixel), and pre-allocate the per-cell accumulator arrays.

### C. Thread-Local Accumulator Pools
Replace stack-allocated per-cell accumulators with a thread-local scratch buffer to avoid stack churn.

## Files to Modify
- `src/transport/convert.rs` — `pixels_to_grid()` function body
- `Cargo.toml` — optional `simd` feature gate

## Current Code (convert.rs:57-84)
```rust
for gy in 0..gh {
    for gx in 0..gw {
        // ... per-cell accumulator init ...
        for py in py_start..py_end {
            for px in px_start..px_end {
                let idx = (py * render_width as usize + px) * 4;
                let r = pixels[idx] as u32;
                let g = pixels[idx + 1] as u32;
                let b = pixels[idx + 2] as u32;
                let max_val = r.max(g).max(b);
                if max_val > 20 {
                    r_active_sum += r;
                    g_active_sum += g;
                    b_active_sum += b;
                    active_count += 1;
                }
            }
        }
    }
}
```

## Implementation Steps

### 1. Pre-compute region bounds (convert.rs)
```rust
// Before the gy loop, pre-compute all row/col region bounds
let mut py_ranges: Vec<(usize, usize)> = (0..gh)
    .map(|gy| {
        let start = (gy * render_height / gh) as usize;
        let end = ((gy + 1) * render_height / gh) as usize;
        (start, end)
    })
    .collect();

let mut px_ranges: Vec<(usize, usize)> = (0..gw)
    .map(|gx| {
        let start = (gx * render_width / gw) as usize;
        let end = ((gx + 1) * render_width / gw) as usize;
        (start, end)
    })
    .collect();
```

### 2. Batch process rows for cache efficiency
Process the pixel buffer row-by-row instead of cell-by-cell. For each render row, distribute contributions to all overlapping grid cells. This improves L1 cache utilization since pixel data is read sequentially.

```rust
// Step 1: Zero per-cell accumulators
let mut cell_r = vec![0u32; (gw * gh) as usize];
let mut cell_g = vec![0u32; (gw * gh) as usize];
let mut cell_b = vec![0u32; (gw * gh) as usize];
let mut cell_count = vec![0u32; (gw * gh) as usize];

// Step 2: Row-major accumulate
for py in 0..render_height as usize {
    // Find which grid row(s) this render row maps to
    let gy = py * gh as usize / render_height as usize;
    let row_offset = py * render_width as usize;
    
    for px in 0..render_width as usize {
        let idx = (row_offset + px) * 4;
        let r = pixels[idx] as u32;
        let g = pixels[idx + 1] as u32;
        let b = pixels[idx + 2] as u32;
        let max_val = r.max(g).max(b);
        if max_val > 20 {
            let gx = px * gw as usize / render_width as usize;
            let cell_idx = gy * gw as usize + gx;
            cell_r[cell_idx] += r;
            cell_g[cell_idx] += g;
            cell_b[cell_idx] += b;
            cell_count[cell_idx] += 1;
        }
    }
}

// Step 3: Finalize cells (luminance + character selection)
// Same logic as current code but using pre-accumulated sums
```

### 3. Add `#[inline(always)]` to `quantize_color`
This hot-path function is called once per grid cell. Ensure it is always inlined.

### 4. Optional: `core::simd` acceleration for luminance
If nightly Rust is acceptable, add a cfg-guarded SIMD path:
```rust
#[cfg(target_feature = "avx2")]
#[inline]
fn compute_luminance_simd(r: u32x8, g: u32x8, b: u32x8) -> f32x8 {
    // AVX2: process 8 pixels at once
    let coeff_r = f32x8::splat(0.299);
    let coeff_g = f32x8::splat(0.587);
    let coeff_b = f32x8::splat(0.114);
    let rf = r.cast::<f32>() * coeff_r;
    let gf = g.cast::<f32>() * coeff_g;
    let bf = b.cast::<f32>() * coeff_b;
    rf + gf + bf
}
```
Otherwise, leave as scalar — the row-major optimization (#2) alone provides significant gain.

### 5. Verify against existing tests
The module already has tests in `convert.rs:121-252`. Run them:
```bash
cargo test -p t-viz transport::convert::tests -- --nocapture
```

## Acceptance Criteria
- [ ] Build passes: `cargo build --release`
- [ ] All existing tests pass
- [ ] Visual output is identical (no regression in color accuracy or character selection)
- [ ] CPU frame time for pixel conversion drops by ≥30% (measure with `perf stat` or `time`)
- [ ] No new unsafe code unless explicitly justified and documented

## Repo Conventions to Follow
- No `unsafe` unless absolutely necessary for SIMD intrinsics
- Use `#[inline]` for hot-path helpers, never `#[inline(never)]`
- Match existing naming: `snake_case` functions, `wrap_at_80` col comments
- Test module at bottom of file follows `#[cfg(test)]` pattern

## Test Plan
Add one new test in `convert.rs`:
```rust
#[test]
fn test_pixels_to_grid_row_major_equivalence() {
    // Generate a known pixel buffer, run both old (algorithmically reproduced)
    // and new row-major implementation, assert identical CharGrid output
}
```

## Maintenance Note
The row-major approach trades memory (per-cell accumulators) for cache locality. If render resolution increases (e.g., scale=8), the accumulator arrays grow proportionally. Monitor memory use if display resolution increases significantly.
