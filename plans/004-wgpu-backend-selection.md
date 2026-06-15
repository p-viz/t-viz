# Plan 004: Fix wgpu Backend Selection

## Problem
`src/renderer/gpu.rs:169` creates the wgpu instance with `wgpu::Backends::PRIMARY`, which on Linux only attempts Vulkan. `Backends::PRIMARY` maps to `Backends::VULKAN | Backends::METAL | Backends::DX12` — but since the `Cargo.toml` line:

```toml
wgpu = { version = "29", default-features = false, features = ["vulkan", "wgsl", "naga-ir"] }
```

disables default features and only enables `vulkan`, the Metal and DX12 backends are *disabled at compile time*. On Linux, this means **only Vulkan** is available — no fallback to a potentially better-performing backend.

The real performance concern: Some Linux Vulkan drivers (notably MESA RADV for AMD, or MESA tu for Turnip/Adreno) have **higher overhead for `buffer mapping` and `device.poll()` synchronization** than their DX12 counterparts on Windows. The fix isn't about trying different backends (Vulkan is the only viable Linux GPU backend) — it's about ensuring the wgpu configuration is optimal for Vulkan on Linux.

## Solution
Change from `Backends::PRIMARY` to `Backends::all()` and enable all GPU backend features so wgpu can select the optimal backend per platform. The `BackendOptions` can be used to set Vulkan-specific flags for Linux.

Additionally, set Vulkan-specific `InstanceFlags` on Linux to enable the `VALIDATION` and `DISCARD_HAL_LABELS` flags which can improve performance.

## Files to Modify
- `src/renderer/gpu.rs` — Instance creation in `GpuRenderer::new()`, line 168-174
- `Cargo.toml` — wgpu features line (line 20)

## Current Code (gpu.rs:168-174)
```rust
let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
    backends: wgpu::Backends::PRIMARY,
    flags: wgpu::InstanceFlags::default(),
    memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
    backend_options: wgpu::BackendOptions::default(),
    display: None,
});
```

## Implementation Steps

### 1. Enable all backends in Cargo.toml
```toml
wgpu = { version = "29", default-features = false, features = ["vulkan", "dx12", "metal", "wgsl", "naga-ir"] }
```

This enables DX12 on Windows and Metal on macOS at compile time, allowing `Backends::all()` to actually work.

### 2. Update Instance creation to use `Backends::all()` with platform hints
```rust
#[cfg(target_os = "linux")]
let backend_options = wgpu::BackendOptions {
    // Prefer Vulkan over GL on Linux
    vulkan: wgpu::VulkanBackendOptions {
        // Request fewer driver-level validation layers
        ..Default::default()
    },
    ..Default::default()
};

#[cfg(not(target_os = "linux"))]
let backend_options = wgpu::BackendOptions::default();

let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
    backends: wgpu::Backends::all(),
    flags: wgpu::InstanceFlags::default(),
    memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
    backend_options,
    display: None,
});
```

### 3. Add Vulkan-specific tweak for instance flags on Linux (DX12/Vulkan 1.4+)
```rust
// On Linux/Vulkan, enabling DISCARD_HAL_LABELS can improve performance
// by skipping validation of debug labels in the driver layer.
#[cfg(target_os = "linux")]
let flags = wgpu::InstanceFlags::default() | wgpu::InstanceFlags::DISCARD_HAL_LABELS;

#[cfg(not(target_os = "linux"))]
let flags = wgpu::InstanceFlags::default();
```

### 4. Log the selected backend at startup (already exists at gpu.rs:186-191)
The existing adapter info logging is sufficient. No changes needed:
```rust
tracing::info!("Using GPU adapter: {} ({:?}) on backend {:?}", info.name, info.device_type, info.backend);
```

## Acceptance Criteria
- [ ] Build passes: `cargo build --release`
- [ ] Logged adapter info shows the expected backend (Vulkan on Linux, DX12 on Windows)
- [ ] No performance regression on Linux
- [ ] `cargo build --release` succeeds on Linux without missing backend features
- [ ] Tests pass: `cargo test -p t-viz`

## Repo Conventions to Follow
- The `cfg!` / `#[cfg(...)]` pattern is already established in the codebase (see `src/audio/player.rs` for example usage)
- Use `tracing::info!` for adapter logging (consistent with `gpu.rs:186`)
- Use `#[cfg(target_os = "linux")]` for platform-specific blocks

## Test Plan
No new tests needed — existing `GpuRenderer::new()` tests cover this (they already use `Backends::all()` in their wgpu instances at gpu.rs:1041, 1086). Run:
```bash
cargo test -p t-viz renderer::gpu::tests -- --nocapture
```

## Maintenance Note
If wgpu 30+ changes the `BackendOptions` or `VulkanBackendOptions` API, update accordingly. The key invariant: `Backends::all()` + full feature set ensures maximum driver compatibility.
- If a backend isn't available at compile time (e.g., `dx12` on Linux), wgpu gracefully skips it. No build failure.
- The `DISCARD_HAL_LABELS` flag is a performance hint that skips label processing in the HAL layer. Safe to use on Vulkan 1.4+ drivers.
