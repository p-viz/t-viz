# Plan 012: Reduce effect registry lock scope during frame rendering

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 83f0c46..HEAD -- src/renderer/gpu.rs`
> If `gpu.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: performance
- **Planned at**: commit `83f0c46`, 2026-06-11

## Why this matters

`render_frame()` acquires `self.effects.lock()` at line 344 and holds it until the explicit `drop(registry_guard)` at line 687 — roughly 343 lines of GPU work including command encoder creation, effect compilation (`get_or_compile_effect`), shader updates, texture binding, and render pass encoding. During this entire window the hot-reload thread cannot update the effect registry. If `get_or_compile_effect` triggers a Naga transpilation (10-100ms for MilkDrop presets), the render thread blocks the hot-reload thread for a noticeable duration. The fix: narrow the lock scope to only the registry operations that actually need it.

## Current state

`src/renderer/gpu.rs:344-687`:

```rust
let mut registry_guard = self
    .effects
    .lock()
    .map_err(|_| GpuError::Other("Effects mutex poisoned".to_string()))?;
let registry = registry_guard.as_mut()
    .ok_or_else(|| GpuError::Other("No effects registered".to_string()))?;

// ... 340 lines of GPU work using `registry` ...

drop(registry_guard);    // line 687
self.queue.submit(std::iter::once(encoder.finish()));
```

## Steps

### Step 1: Move `drop(registry_guard)` earlier in the function

The lock is needed for registry operations (lookups, compilation, effect metadata queries). It is NOT needed for:
- Audio texture writes (lines 665-681) — these use `self.queue` directly
- `encoder.finish()` and `self.queue.submit()` (line 688)
- Feedback target swap (lines 683-685)

Move `drop(registry_guard)` from line 687 to right after the last registry-dependent operation, which is the `is_milkdrop` check at line 662. The new position:

```rust
    // line 662-681:
    let bins_l = if is_milkdrop { &features.milkdrop_bins_l } else { &features.linear_bins_l };
    let bins_r = if is_milkdrop { &features.milkdrop_bins_r } else { &features.linear_bins_r };

    at.write_combined_data(&self.queue, bins_l, bins_r, &features.waveform);
    at_fft.write_isf_fft_data(&self.queue, bins_l, bins_r);
    at_wave.write_isf_wave_data(&self.queue, &features.waveform_l, &features.waveform_r);

    drop(registry_guard);  // moved here — no registry access below this line
}

if use_multi_pass {
    std::mem::swap(&mut self.feedback_target, &mut self.intermediate_target);
}

// No drop here — already dropped above
self.queue.submit(std::iter::once(encoder.finish()));
```

Remove the old `drop(registry_guard);` at line 687.

**Verify**: `cargo check` exits 0.

### Step 2: Run test suite

**Verify**: `cargo test` exits 0 with all 125 tests passed.

## Test plan

No new tests needed. The change is purely scoping — no logic change. The existing test `test_gpu_renderer_async_readback` in `gpu.rs` exercises the render path and should continue to pass.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `drop(registry_guard)` appears before line 685 (before `use_multi_pass` and `self.queue.submit`)
- [ ] No files outside `src/renderer/gpu.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- Any test fails that was passing before.
- `registry_guard` or `registry` is used after the moved `drop()` call.
- The `is_milkdrop` variable depends on `registry` (it does NOT — it's derived from `use_multi_pass` which was determined at lines 352-364, before the heavy work).

## Maintenance notes

- Any new code added between the drop point and the end of `render_frame()` must not access `registry` or `registry_guard`.
- The lock is still held during `get_or_compile_effect` calls (lines 386-620), which is the biggest contributor to lock contention. A future plan could address that by extracting indices before locking and compiling outside the lock.



# Plan 013: Replace per-frame `HashMap` with fixed-size slice for texture bindings

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 83f0c46..HEAD -- src/renderer/gpu.rs`
> If `gpu.rs` changed since this plan was written, compare the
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

The `graph.execute_with_callback` signature accepts `HashMap<String, &wgpu::TextureView>`.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `src/renderer/gpu.rs` — replace HashMap at 8 sites with a fixed-size array.
- `src/renderer/render_graph.rs` — if `execute_with_callback` accepts `&HashMap<String, &TextureView>`, change to accept `&[(String, &TextureView)]` to accommodate the new type.

**Out of scope**:
- Any other render graph methods.
- Any other files.

## Steps

### Step 1: Update `execute_with_callback` signature in `render_graph.rs`

Find the `execute_with_callback` method signature and change the `external_textures` parameter from `&HashMap<String, &TextureView>` to `&[(String, &TextureView)]`. Inside the method, update any iteration over the map to iterate over the slice instead.

The internal iteration likely does something like:
```rust
for (name, view) in external_textures.iter() {
```
Change to:
```rust
for (name, view) in external_textures {
```

**Verify**: `cargo check` — may fail until step 2 is complete.

### Step 2: Replace HashMap at 8 call sites

At each of the 8 call sites, replace:

```rust
let mut external_textures = HashMap::new();
external_textures.insert("audio".to_string(), at_view);
graph.execute_with_callback(&mut encoder, &view, &external_textures, features, |enc, node_name| {
```

With:

```rust
let external_textures = [("audio".to_string(), at_view)];
graph.execute_with_callback(&mut encoder, &view, &external_textures, features, |enc, node_name| {
```

If `execute_with_callback` still needs to borrow the slice, pass it as `&external_textures[..]`.

**Verify**: `cargo check` exits 0.

### Step 3: Run test suite

**Verify**: `cargo test` exits 0 with all 125 tests passed.

## Test plan

The existing `render_graph::tests::test_topological_sort_*` tests exercise the graph's topological sort logic. If `execute_with_callback` or any related top-level method signature changed, those tests verify correctness.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] Zero `HashMap::new` calls in `src/renderer/gpu.rs` (verify via `grep -c "HashMap::new"`)
- [ ] No files outside `src/renderer/gpu.rs` or `src/renderer/render_graph.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- Any test fails that was passing before.
- The `execute_with_callback` signature change breaks any external usage (check for callers outside `gpu.rs`).
- The `HashMap` signature is used by other render graph methods that call `execute_with_callback`.

## Maintenance notes

- The single-entry array pattern is simpler and cheaper than a HashMap. Future usage can extend the array to 2 or 3 entries without allocating.
- If the render graph ever needs dynamically-keyed textures, the HashMap can be restored — but benchmark first.