# Plan 017: Fix layering violation — move HotReloadHandler into vis layer

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/shaders/hot_reload.rs src/shaders/mod.rs src/vis/ src/engine/`
> If any file changed, verify `hot_reload.rs` still imports `crate::vis::effect_registry::EffectRegistry`
> at line 11; on a mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`src/shaders/hot_reload.rs:11` imports `crate::vis::effect_registry::EffectRegistry` — a dependency from the `shaders` layer into the `vis` layer. According to `AGENTS.md`, the dependency direction is `main → engine/fft → renderer → vis/shaders/transport`, meaning `vis` and `shaders` are at the same layer consumed by `renderer`. By reaching from `shaders` into `vis`, a cross-dependency cycle hazard is created: `vis/effect_registry.rs:4-6` already imports from `shaders` (`ShaderFormat`, `ShaderSource`), meaning the two layers are already mutually dependent.

`src/shaders/loader.rs:6` also re-exports `pub use crate::renderer::RenderConfig` — a smaller layering issue.

The fix: `HotReloadHandler` belongs in the `vis` layer (it manages effect lifecycle), not in `shaders` (which should be about shader source parsing and transpilation).

## Current state

`src/shaders/hot_reload.rs`, line 11:
```rust
use crate::vis::effect_registry::EffectRegistry;
```

`src/shaders/mod.rs` re-exports hot-reload types:
```rust
pub use hot_reload::{HotReloadHandler, watch_shader_directory};
```

`src/shaders/loader.rs` line 6:
```rust
pub use crate::renderer::RenderConfig;
```

Consumers of `HotReloadHandler`:
- `src/engine/app.rs` imports `use crate::shaders::HotReloadHandler;` and `use crate::shaders::hot_reload::watch_shader_directory;`
- `src/engine/frame.rs` imports `use crate::shaders::HotReloadHandler;`

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/shaders/hot_reload.rs` — move to `src/vis/hot_reload.rs`
- `src/shaders/mod.rs` — remove `pub use hot_reload::{...}`
- `src/vis/mod.rs` — add `pub mod hot_reload;` and re-export
- `src/engine/app.rs` — update import from `crate::shaders::HotReloadHandler` to `crate::vis::hot_reload::HotReloadHandler`
- `src/engine/frame.rs` — update import similarly

**Out of scope**:
- Moving `watch_shader_directory` function (keep it with the handler)
- Changing the `RenderConfig` re-export in `loader.rs`
- Refactoring the `HotReloadHandler` struct or any of its logic

## Git workflow

- Branch: `advisor/017-hot-reload-layering`
- Commit message style: `refactor: move HotReloadHandler from shaders to vis layer to fix layering violation`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Create `src/vis/hot_reload.rs`

Copy `src/shaders/hot_reload.rs` to `src/vis/hot_reload.rs`. Update the import line:

In the new file, change:
```rust
use crate::vis::effect_registry::EffectRegistry;
```
To (since `hot_reload.rs` is now inside `vis/`):
```rust
use crate::vis::effect_registry::EffectRegistry;
```
(No change needed — same absolute path works.)

But also change any `crate::shaders::` imports that the hot-reload code uses internally to remain `crate::shaders::` (for things like `ShaderFormat`, `ShaderSource` — those should stay as cross-module references since `shaders` is a peer).

**Verify**: `grep "use crate::" src/vis/hot_reload.rs` shows appropriate imports — the hot-reload handler is now in the vis module.

### Step 2: Update `src/vis/mod.rs`

Add at the end of `src/vis/mod.rs`:
```rust
pub mod hot_reload;
pub use hot_reload::{HotReloadHandler, watch_shader_directory};
```

**Verify**: `grep "hot_reload" src/vis/mod.rs` shows the new module declaration.

### Step 3: Remove from `src/shaders/mod.rs`

Remove the lines:
```rust
pub use hot_reload::{HotReloadHandler, watch_shader_directory};
```

And optionally remove `pub mod hot_reload;` from `src/shaders/mod.rs` (only if `hot_reload` is the only thing in that module — otherwise keep the module dir but mark it private).

**Verify**: `grep "hot_reload" src/shaders/mod.rs` returns no matches (or only the `pub mod` if keeping the old file as a private re-export).

### Step 4: Delete old file (optional)

Optionally remove `src/shaders/hot_reload.rs`. This is cleaner but risky if any import still references it. Safer: keep the old file but make it a private empty module or a re-export shim.

For safety, keep the old file with a deprecation notice:
```rust
// DEPRECATED: HotReloadHandler has moved to crate::vis
// This file kept temporarily to avoid breaking imports during transition.
```

**Verify**: `ls src/shaders/hot_reload.rs` still exists (or was properly removed).

### Step 5: Update importer files

In `src/engine/app.rs`:
- Find `use crate::shaders::HotReloadHandler;` → change to `use crate::vis::hot_reload::HotReloadHandler;`
- Find `use crate::shaders::hot_reload::watch_shader_directory;` → change to `use crate::vis::hot_reload::watch_shader_directory;`

In `src/engine/frame.rs`:
- Find `use crate::shaders::HotReloadHandler;` → change to `use crate::vis::hot_reload::HotReloadHandler;`

**Verify**: `grep "shaders::HotReloadHandler\|shaders::hot_reload" src/engine/*.rs` returns no matches.

### Step 6: Build and test

```
cargo check
cargo test
```
→ Both exit 0.

## Test plan

```
cargo test
```
→ All pass. The hot-reload tests (7 tests in the hot_reload module) will move with the file and should continue passing.

## Done criteria

- [ ] `src/vis/hot_reload.rs` exists and contains the `HotReloadHandler` struct + `watch_shader_directory`
- [ ] `src/vis/mod.rs` exports `pub mod hot_reload;` with `pub use`
- [ ] `src/shaders/hot_reload` is no longer publicly re-exported from `shaders/mod.rs`
- [ ] No file outside `src/shaders/` and `src/vis/` and `src/engine/` is modified
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The import at `hot_reload.rs:11` doesn't match the excerpt (dependencies may have changed)
- Any engine file still uses `crate::shaders::HotReloadHandler` after step 5
- `cargo test` fails — particularly the hot-reload tests

## Maintenance notes

This is a pure structural refactor. No logic changes. If `EffectRegistry` is later extracted behind a trait in `shaders` (as suggested in the AGENTS.md architecture), the `HotReloadHandler` could be made format-agnostic and moved back to `shaders`. Until then, it lives in `vis` where it has access to the registry. The `loader.rs` re-export of `RenderConfig` is a smaller layering issue not addressed by this plan — consider moving it separately.