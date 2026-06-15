# Performance Improvement Plans for t-viz

**Target**: Linux rendering performance (15-30fps → 60fps target)
**Baseline Commit**: 68b9cc1
**Date**: 2026-06-16

## Vetted Findings Table

| # | Finding | Category | Impact | Effort | Risk | Evidence |
|---|---------|----------|--------|--------|------|----------|
| 1 | **Synchronous GPU `device.poll(Wait)` blocks main thread** | Performance | **High** — causes 15-30fps on Linux vs 60fps on Windows | M | Low | `src/renderer/gpu.rs:971-980` — `PollType::Wait` with no timeout blocks until GPU idle; Linux Vulkan driver sync slower than DX12 |
| 2 | **CPU pixel conversion iterates 153K+ cells per frame** | Performance | **High** — ~9M pixel ops/sec at 60fps on single core | M | Low | `src/transport/convert.rs:41-119` — nested loops over all render pixels with per-pixel luminance + per-cell averaging |
| 3 | **No GPU timing/profiling instrumentation** | DX/Tooling | **Medium** — optimization is guesswork without data | M | Low | No `wgpu::QuerySet` or timestamp queries anywhere in `src/renderer/` |
| 4 | **Backends::PRIMARY limits runtime backend choices** | Performance | **Low** — Vulkan is only viable Linux backend anyway | S | Low | `src/renderer/gpu.rs:169`; `Cargo.toml:20` disables `dx12`/`metal` features at compile time |
| 5 | **Terminal output uses per-cell `write!` calls** | Performance | **Medium** — many small syscalls per row | M | Low | `src/transport/output.rs:52-66` — per-character `write!` to stdout; no row buffering |
| 6 | **No adaptive resolution for complex shaders** | Performance | **Low** — would improve UX with heavy MilkDrop presets | L | Medium | Fixed `scale=4` in `src/engine/app.rs:182-185`; multi-pass shaders may be GPU-bound at full res |

### Rejected Findings (considered but ruled out)

- **Shader compilation on startup** — Not a per-frame issue. Only happens once per preset at first activation (LRU cache of 15+).
- **Ring buffer contention** — The FFT ring buffer uses lock-free SPSC (`ringbuf::HeapRb`). Mutex on cpal callback is held for minimal duration.
- **Decode thread pacing** — The decode thread uses output-duration sleep, which is correct behavior.

## Direction Suggestions

1. **GPU compute shader for pixel-to-grid conversion** — Move the downsampling and color quantization into a WGSL compute shader, eliminating the CPU bottleneck entirely. This would require wgpu compute pipeline support and a second readback texture for the quantized grid data. Trade-off: significant architectural change, adds complexity, but could be transformative for performance.

2. **Vulkan-specific `VK_EXT_calibrated_timestamps` for profiling** — If Plan 002 reveals the `device.poll()` wait time is the dominant cost, investigate using Vulkan timeline semaphores or `wgpu::PollType::Wait` submission-index-specific waits to reduce synchronization overhead.

## Execution Plan

Implement in this order (Plan 001 and Plan 003 can run in parallel):

```
Round 1 (Parallel):
  ├── Plan 001 — Async GPU Readback (HIGH, root cause of Linux perf gap)
  └── Plan 003 — CPU Pixel Conversion Optimization (HIGH, CPU bottleneck)

Round 2:
  └── Plan 002 — GPU Timestamp Profiling (HIGH, needs 001's non-blocking readback)

Round 3:
  ├── Plan 004 — wgpu Backend Selection (MEDIUM, independent)
  └── Plan 005 — Terminal Output Batching (MEDIUM, depends on 003)

Round 4:
  └── Plan 006 — Adaptive Resolution (LOW, depends on 002 profiling)
```

## Plan Index & Status

| # | Title | Priority | Depends On | Round | Status |
|---|-------|----------|------------|-------|--------|
| 001 | Async GPU Readback with Triple Buffering | HIGH | — | 1 | **DONE** (APPROVED 2026-06-16) |
| 002 | GPU Timestamp Queries for Profiling | HIGH | 001 | 2 | pending |
| 003 | Optimize CPU Pixel Conversion (SIMD/Parallel) | HIGH | — | 1 | **DONE** (APPROVED 2026-06-16) |
| 004 | Fix wgpu Backend Selection (PRIMARY → all) | MEDIUM | — | 3 | pending |
| 005 | Terminal Output Batching Optimization | MEDIUM | 003 | 3 | pending |
| 006 | Reduce Render Resolution for Complex Shaders | LOW | 002 | 4 | pending |

## Verification Commands

```bash
# Build
cargo build --release

# Run all tests
cargo test -p t-viz

# Run with profiling (after Plan 002)
RUST_LOG=info ./target/release/t-viz --media <test-file> --refresh-rate 60 --dev-mode --profile-gpu

# Run with adaptive scale (after Plan 006)
RUST_LOG=info ./target/release/t-viz --media <test-file> --adaptive-scale --profile-gpu

# Measure syscalls on Linux (after Plan 005)
strace -c -e write ./target/release/t-viz --media <test-file> --refresh-rate 60
```
