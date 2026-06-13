# Plan 006: Extract TransientState from dual EngineState to eliminate phantom shared_state

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/engine/app.rs src/engine/state.rs src/renderer/gpu.rs src/shaders/hot_reload.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

`VisualizerApp` holds two `EngineState` instances:
- `self.state` — the real application state (playlist, presets, UI, elapsed time)
- `self.shared_state: Arc<Mutex<EngineState>>` — a fresh `EngineState::new()` that is NEVER synced from `self.state`

`shared_state` exists solely to transport `TransientState` (hot-reload errors, `effects_dirty` flag) to the GPU renderer and hot-reload thread. The rest of `shared_state` (playlist, preset, UI, core) is always at default values, creating confusion for anyone reading the code.

## Current state

- `src/engine/app.rs:46` — `pub(crate) state: EngineState` (the real state)
- `src/engine/app.rs:52` — `pub(crate) shared_state: Arc<Mutex<EngineState>>` (phantom)
- `src/engine/app.rs:308` — `let shared_state = Arc::new(Mutex::new(EngineState::new()));` (never synced)
- `src/engine/app.rs:309` — `gpu_renderer.set_engine_state(Arc::clone(&shared_state));`
- `src/engine/app.rs:329` — hot-reload watcher receives `Arc::clone(&shared_state)`
- `src/engine/app.rs:378,609,630` — other references to `self.shared_state`
- `src/engine/state.rs` — `TransientState` sub-struct contains `hot_reload_errors: Vec<String>`, `effects_dirty: bool`
- `src/engine/state.rs` — `EngineState` struct has 5 sub-structs: `PlaylistState`, `PresetState`, `UIState`, `TransientState`, `AppStateInner`

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/engine/app.rs`
- `src/engine/state.rs` (to ensure `TransientState` is importable independently)
- `src/renderer/gpu.rs` (if it reads from shared_state)
- `src/shaders/hot_reload.rs` (if it reads/writes shared_state)

**Out of scope**:
- Any changes to the audio or FFT layers
- Any behavioral changes

## Steps

### Step 1: Make TransientState a standalone shared type

In `src/engine/state.rs`, ensure `TransientState` is `pub` and has a constructor:

```rust
#[derive(Default)]
pub struct TransientState {
    pub hot_reload_errors: Vec<String>,
    pub effects_dirty: bool,
}

impl TransientState {
    pub fn new() -> Self {
        Self::default()
    }
}
```

(Verify the existing struct matches this shape — it may already be public.)

### Step 2: Replace shared_state: Arc<Mutex<EngineState>> with transient_state: Arc<Mutex<TransientState>>

In `src/engine/app.rs`:
- Change `pub(crate) shared_state: Arc<Mutex<EngineState>>` to `pub(crate) transient_state: Arc<Mutex<TransientState>>`
- Change `Arc::new(Mutex::new(EngineState::new()))` to `Arc::new(Mutex::new(TransientState::new()))`
- Update all 9 references to `shared_state` to `transient_state`

### Step 3: Update GPU renderer and hot-reload thread

Search for `set_engine_state` in `src/renderer/gpu.rs` and update the method signature to accept `Arc<Mutex<TransientState>>` instead of `Arc<Mutex<EngineState>>`.

Search for `shared_state` usage in `src/shaders/hot_reload.rs` and update accordingly.

The hot-reload thread currently reads/writes `TransientState` through the `EngineState` wrapper. After extraction, it will read/write `TransientState` directly — the field access patterns should remain identical.

### Step 4: Verify

```
cargo test && cargo clippy --all-targets
```
Expected: all tests pass, no clippy warnings.

## Test plan

- No new tests needed — this is a type-extraction refactoring
- Existing tests validate the hot-reload and effects-dirty paths

## Done criteria

- [ ] No `Arc<Mutex<EngineState>>` exists in `src/engine/app.rs`
- [ ] `transient_state: Arc<Mutex<TransientState>>` is the shared type
- [ ] `gpu_renderer.set_engine_state()` accepts `Arc<Mutex<TransientState>>`
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
- The GPU renderer or hot-reload thread reads fields from shared_state other than TransientState (if so, STOP and report — the extraction may be incomplete)
