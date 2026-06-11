# Plan 013: Replace per-frame `HashMap` with fixed-size slice for texture bindings

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 83f0c46..HEAD -- src/renderer/gpu.rs src/renderer/render_graph.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: performance
- **Planned at**: commit `83f0c46`, 2026-06-11

## Why this matters

At 8 sites inside `render_frame()`, a `HashMap::new()` is allocated per frame to pass a single texture binding (`"audio" → at_view`) to `graph.execute_with_callback`. Each allocation is ~72 bytes (HashMap header) + heap allocation, and it happens every frame at 60fps. The function only ever inserts one key-value pair. Replacing with a fixed-size `[(String, &TextureView); 1]` array eliminates the heap allocation entirely.

## Current state

8 sites across `src/renderer/gpu.rs` (lines 392, 423, 472, 507, 525, 551, 591, 620) with this pattern:

```rust
if let Some(graph) = old_effect.render_graph() {
    let mut external_textures = HashMap::new();
    external_textures.insert("audio".to_string(), at_view);
    graph.execute_with_callback(&mut encoder, &old_view, &external_textures, features, |enc, node_name| {
        if node_name == "Composite Pass" && old_effect.is_milkdrop() {
            old_effect.render_blurs(enc, &self.device);
        }
    });
}
```

## Steps

### Step 1: Update `execute_with_callback` signature

Find the `execute_with_callback` method in `src/renderer/render_graph.rs`. Change the `external_textures` parameter type from `&HashMap<String, &TextureView>` to `&[(String, &TextureView)]`. Update method body iteration accordingly.

**Verify**: `cargo check` — may fail until step 2 completes.

### Step 2: Replace HashMap at 8 call sites

In `src/renderer/gpu.rs`, replace each `HashMap::new()` pattern with a single-entry array:

```rust
let external_textures = [("audio".to_string(), at_view)];
graph.execute_with_callback(&mut encoder, &view, &external_textures, features, |enc, node_name| {
```

If the compiler expects `&[(String, &TextureView)]`, pass `&external_textures` (which coerces to a slice reference).

**Verify**: `cargo check` exits 0.

### Step 3: Run test suite

**Verify**: `cargo test` exits 0.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] Zero `HashMap::new()` calls in `src/renderer/gpu.rs`
- [ ] No files outside `src/renderer/` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## Maintenance notes

- If the render graph ever needs dynamically-keyed textures, restore the HashMap — but benchmark first.