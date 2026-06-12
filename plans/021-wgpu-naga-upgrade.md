# Plan 021: Upgrade wgpu 22 → 29 + naga 22 → 29

## Status

- **Priority**: P0
- **Effort**: XL
- **Risk**: HIGH
- **Depends on**: none
- **Category**: migration
- **Finding**: #30 (AR-04)

## Why this matters

wgpu 22 + naga 22 are 7 major versions behind (latest: 29.0.3). The
codebase misses:
- Security/correctness fixes in wgpu and naga
- Modern bind group APIs that could simplify the recreate-per-frame pattern
- naga improvements that may obsolete part of the 1127-line transpile.rs
- Performance improvements in the GPU driver interface

## Upgrade surface

- **1,229 `wgpu::` references** across 18 source files
- **naga API** isolated to 6 lines in `src/shaders/transpile.rs:27-48`
- **5 built-in WGSL shaders** (native, no transpilation needed)
- **658 external presets** (GLSL/MilkDrop/ISF) all pass through naga

## Key breaking changes (7 versions)

| Version | Impact on this project |
|---------|----------------------|
| v24 | Objects now Clone; `InstanceDescriptor` by ref; `create_shader_module_unchecked` → `create_shader_module_trusted` |
| v25 | Explicit backend features needed; `device.poll` API reworked; Hashmaps removed from PipelineCompilationOptions |
| v26 | `as_hal` returns guards; naga no_std |
| v27 | Buffer mapping no lifetimes |
| v28 | StagingBelt takes Device at creation |
| v29 | Surface API overhauled; bind group layouts optional in PipelineLayout; `dispatch` → `dispatch_workgroups`; `SurfaceTexture::present()` → `Queue::present()`; depth/stencil Option types |

## Approach: Incremental spike

Given the blast radius, this plan is structured as a **spike first, fix second**:

### Phase 1: Bump and compile (the spike)

1. Update `Cargo.toml`: `wgpu = "29"`, `naga = { version = "29", features = ["glsl-in", "wgsl-out"] }`
2. Run `cargo check 2>&1` and capture ALL errors
3. Categorize errors by file and type
4. Fix errors in priority order:
   - naga transpile.rs first (6 lines, isolated)
   - renderer/gpu.rs initialization (instance, adapter, device)
   - renderer/pipeline.rs (pipeline creation)
   - vis/ bind_group.rs (bind group creation)
   - vis/*.rs effect files (pipeline setup)
   - renderer/texture.rs, render_graph.rs

### Phase 2: Fix and verify

5. After all compilation errors fixed, run `cargo test --lib`
6. Manual verification: play audio, confirm visuals render correctly
7. If visual regressions: investigate shader compilation or bind group changes

### Phase 3: Post-upgrade cleanup

8. Remove any `Arc<T>` wrappers that are now unnecessary (v24 made most objects Clone)
9. Simplify `transpile.rs` if naga's GLSL front-end improved
10. Evaluate bind-group-per-frame pattern with modern wgpu APIs

## Scope

**In scope**:
- `Cargo.toml` — version bumps
- `src/shaders/transpile.rs` — naga API updates
- `src/renderer/gpu.rs` — wgpu initialization, device, queue
- `src/renderer/pipeline.rs` — pipeline creation
- `src/renderer/texture.rs` — texture operations
- `src/renderer/render_graph.rs` — render graph execution
- `src/vis/bind_group.rs` — bind group creation
- `src/vis/dynamic_effect.rs` — effect pipeline setup
- `src/vis/milkdrop_effect.rs` — MilkDrop GPU setup
- `src/vis/milkdrop_pipelines.rs` — MilkDrop render pipelines
- `src/vis/geom_pipelines.rs` — geometry pipelines
- `src/vis/wgsl_effect.rs` — WGSL preset pipelines
- `src/vis/shadertoy_effect.rs` — ShaderToy preset pipelines
- `src/vis/isf_effect.rs` — ISF preset pipelines
- `src/vis/equaliser_bars.rs` — EQ bars
- `src/vis/spectrogram.rs` — spectrogram
- `src/vis/glitch.rs` — glitch effect

**Out of scope**:
- Changing shader content (WGSL/GLSL files)
- Changing the visualization algorithms
- Adding new features enabled by modern wgpu

## Steps

### Step 1: Bump versions in Cargo.toml

```toml
wgpu = "29"
naga = { version = "29", features = ["glsl-in", "wgsl-out"] }
```

### Step 2: Compile and capture errors

```
cargo check 2>&1 | tee upgrade-errors.txt
```

### Step 3: Fix naga (transpile.rs)

The naga API for GLSL→WGSL transpilation is isolated to
`src/shaders/transpile.rs:27-48`. Fix the 6 API calls:
- `Frontend::default().parse(&options, glsl_source)` — check if Options changed
- `Validator::new(ValidationFlags::all(), Capabilities::all())` — check API
- `wgsl::Writer::new(&mut wgsl_output, wgsl::WriterFlags::empty())` — check API

### Step 4: Fix wgpu initialization (gpu.rs)

`src/renderer/gpu.rs:135-200` — Instance, Adapter, Device creation.
Key changes:
- `Instance::new(InstanceDescriptor)` → may need `new_with_display_handle` or similar (v29)
- `DeviceDescriptor` fields may have changed
- `MemoryHints` may have changed

### Step 5: Fix pipeline creation (pipeline.rs + effect files)

All `RenderPipelineDescriptor`, `ComputePipelineDescriptor`,
`PipelineLayoutDescriptor` usage. Key v29 change:
- Bind group layouts now `&[Option<&BindGroupLayout>]` instead of `&[&BindGroupLayout]`

### Step 6: Fix bind group creation (bind_group.rs + effect files)

All `BindGroupDescriptor`, `BindGroupEntry` usage. Check if
`BindGroupLayoutEntry` fields changed.

### Step 7: Fix remaining compilation errors

Work through remaining files systematically. The errors will guide the fixes.

### Step 8: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass
- Manual: play audio, confirm visualization renders

## Done criteria

- `Cargo.toml` has wgpu 29 and naga 29
- `cargo check` exits 0
- `cargo test --lib` passes all tests
- Manual verification: audio plays, visualizer renders
- plans/README.md row updated

## Risk

HIGH — this changes the entire GPU interface. No visual regression test
suite exists to catch rendering breakage. Manual verification is required.

## Escape hatch

If the upgrade proves too risky (e.g., visual regressions that can't be
diagnosed, or API changes that require fundamental restructuring):
- Revert to wgpu 22
- Consider upgrading incrementally (22 → 24 → 26 → 28 → 29)
- Or stay on 22 and document the decision
