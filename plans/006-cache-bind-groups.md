# Plan 006: Cache bind groups across frames

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step.
>
> **Drift check (run first)**: `git diff --stat bde0326..HEAD -- src/vis/milkdrop_effect.rs src/vis/shadertoy_effect.rs src/vis/wgsl_effect.rs src/vis/dynamic_effect.rs src/renderer/gpu.rs`

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `bde0326`, 2026-06-14

## Why this matters

Every frame, `bind_textures()` is called on the active effect (`gpu.rs:687-694`), which recreates all bind groups via `recreate_bind_group()`, `recreate_milkdrop_bind_groups()`, etc. For MilkDrop, this means 3+ bind group allocations per frame (render nodes + 3 blur bind groups). During crossfade, both old and new effects have their bind groups recreated, doubling the cost. At 60fps this is ~240 GPU descriptor allocations/sec.

Bind groups are stateless references — they can be cached and only recreated when the underlying texture views change (on preset switch, resize, or feedback ping-pong toggle).

## Current state

- `src/vis/milkdrop_effect.rs:1195-1204` — `bind_textures()` calls `recreate_milkdrop_bind_groups()`
- `src/vis/shadertoy_effect.rs:291` — `recreate_shadertoy_bind_groups()` in `bind_textures()`
- `src/vis/wgsl_effect.rs:290` — `recreate_bind_group()` in `bind_textures()`
- `src/vis/milkdrop_effect.rs:1239-1293` — `render_blurs()` creates 3 blur bind groups via `make_blur_bg()` closure
- `src/renderer/gpu.rs:687-694` — `bind_textures()` called every frame
- `src/renderer/gpu.rs:422-429,483-490` — same during crossfade

## Commands you will need

| Purpose   | Command                           | Expected on success |
|-----------|-----------------------------------|---------------------|
| Typecheck | `cargo check`                     | exit 0              |
| Tests     | `cargo test`                      | all pass            |
| Clippy    | `cargo clippy -- -D warnings`     | exit 0              |

## Scope

**In scope**:
- `src/vis/dynamic_effect.rs` — add bind group caching infrastructure
- `src/vis/milkdrop_effect.rs` — cache blur bind groups, skip recreate when unchanged
- `src/vis/shadertoy_effect.rs` — cache bind groups
- `src/vis/wgsl_effect.rs` — cache bind groups

**Out of scope**:
- Changes to the `VisualEffect` trait
- Changes to `gpu.rs` calling patterns

## Steps

### Step 1: Add a texture-view version counter to track when bind groups need rebuild

Add a field to `DynamicEffect` (or each effect struct) that tracks the current feedback texture view identity. Since texture views don't have a stable ID, use a simple frame counter or a flag that's set when the feedback target is swapped.

Alternative simpler approach: store the bind groups and only call `recreate_*` when a flag `bind_groups_dirty` is set. The flag is set to `true` on preset switch and when render/feedback targets are swapped (which happens at `gpu.rs:390` for single-pass, `gpu.rs:864` for multi-pass). Set to `false` after recreation.

**Verify**: `cargo check` → exit 0

### Step 2: Add cached bind group fields to each effect struct

For MilkDropEffect:
- `cached_render_bind_groups: Vec<wgpu::BindGroup>` — for render graph nodes
- `cached_blur_bind_groups: [Option<wgpu::BindGroup>; 3]` — for blur1, blur2, blur3

For ShaderToyEffect / WgslEffect:
- `cached_bind_groups: Vec<wgpu::BindGroup>`

**Verify**: `cargo check` → exit 0

### Step 3: Modify bind_textures() to skip recreation when not dirty

```rust
fn bind_textures(&mut self, device: &wgpu::Device, ...) {
    if !self.bind_groups_dirty {
        return; // cached bind groups are still valid
    }
    self.recreate_bind_groups(device, ...);
    self.bind_groups_dirty = false;
}
```

Similarly for `render_blurs()` — skip `make_blur_bg()` if blur bind groups are cached and valid.

**Verify**: `cargo check` → exit 0

### Step 4: Set bind_groups_dirty on target swap

The feedback target is swapped at `gpu.rs:390` (single-pass) and `gpu.rs:864` (multi-pass). After the swap, the effects' bind groups reference the old target. The `bind_textures()` call happens after the swap, so the dirty flag approach handles this correctly — bind groups are recreated once per swap, not every frame.

No additional changes needed — the existing `bind_textures()` call after the swap will rebuild with the new target.

**Verify**: `cargo test` → all pass
**Verify**: `cargo clippy -- -D warnings` → exit 0

## Test plan

- `cargo test` — all pass
- Manual: run with MilkDrop and ShaderToy presets — visual output should be identical
- Manual: switch presets rapidly — no visual glitches from stale bind groups

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `cargo clippy -- -D warnings` exits 0
- [ ] `grep -c "create_bind_group" src/vis/milkdrop_effect.rs` — count reduced from ~4 to ~1 (only on dirty)
- [ ] `plans/README.md` status row updated

## STOP conditions

- Bind groups become stale (visual glitches) — the dirty flag is not being set correctly. STOP and report.
- The `VisualEffect` trait needs a new method — STOP and report; this should be avoided.

## Maintenance notes

- If dynamic texture loading (iChannel bindings changing at runtime) is added, the dirty flag must also be set when a channel binding changes.
- The blur bind groups depend on the feedback texture view, which only changes on target swap — this is the correct trigger.
