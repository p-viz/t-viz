# Plan 008: Optimize MilkDrop composite vertex buffer upload

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/vis/milkdrop_effect.rs`

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-04-14
- **Completed at**: 2026-06-14

## Why this matters

Every frame, the full composite vertex buffer (32×24 = 768 vertices × 10 floats × 4 bytes = ~30KB) is uploaded via `queue.write_buffer()` (`milkdrop_effect.rs:936-940`), even though only the hue color components (indices 6-9, 4 floats per vertex) change per frame. The position, texcoord, rad, and ang data are static after `init()`. This wastes ~1.8MB/sec of CPU→GPU bandwidth and CPU-side iteration over all 768 vertices.

## Current state

- `src/vis/milkdrop_effect.rs:922-941` — full vertex buffer rewrite every frame
- `src/vis/milkdrop_effect.rs:924-929` — hue is computed from `time` (4 trig operations)
- `src/vis/milkdrop_effect.rs:930-935` — loop over all 768 vertices updating indices 6-9

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/vis/milkdrop_effect.rs` — separate hue into a small uniform buffer or use partial buffer write

**Out of scope**:
- The composite vertex generation logic in `init()`
- The render graph structure

## Steps

### Step 1: Extract hue into a separate 16-byte uniform buffer

Add a `hue_buffer: wgpu::Buffer` field to `MilkDropEffect`, created during `init()` with size `4 * 4 = 16` bytes (4 f32 values).

In `update()`, replace the full vertex buffer write with:

```rust
// Only upload the 16-byte hue data
queue.write_buffer(&self.hue_buffer, 0, bytemuck::cast_slice(&hue));
```

**Verify**: `cargo check` → exit 0

### Step 2: Update the composite render pass to use the hue buffer

The composite render pass currently reads hue from the vertex buffer. Update it to read from the hue uniform buffer instead. This may require a small shader change or a bind group update.

Check how the composite vertex shader accesses the hue data. If it reads from vertex attributes, the vertex buffer must still contain the full data. In that case, use a partial buffer write instead:

```rust
// Write only the hue components (bytes 24-39 of each vertex row)
// For vertex i: hue starts at offset i * 40 + 24
for v in &mut self.composite_vertices {
    v[6] = hue[0];
    v[7] = hue[1];
    v[8] = hue[2];
    v[9] = hue[3];
}
// Use write_buffer with offset to write only changed region
// OR keep the full write but skip the loop by pre-computing hue into a separate buffer
```

If the vertex layout makes partial writes impractical (stride mismatch), the simpler approach is to keep the full `write_buffer` but move the hue computation to avoid the per-vertex loop — compute hue once and use `chunks_mut` or direct memory writes.

**Verify**: `cargo check` → exit 0
**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: run with MilkDrop preset — composite colors should animate correctly

## Done criteria

- [x] `cargo check` exits 0
- [x] `cargo test` exits 0
- [x] `cargo clippy -- -D warnings` exits 0
- [ ] Visual: composite hue animation is smooth and correct
- [x] `plans/README.md` status row updated

## STOP conditions

- The vertex shader requires all 10 floats per vertex in the vertex buffer — cannot use a separate uniform. In that case, the optimization is limited to avoiding the per-vertex loop (use pre-computed hue slice).
- The render graph structure makes it impossible to change the vertex buffer layout.

## Maintenance notes

- If the composite geometry changes (more/fewer vertices), the hue buffer size must be updated.
- This is a low-priority optimization — the 30KB upload is small compared to the noise textures (896KB).
