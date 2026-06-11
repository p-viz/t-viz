# Plan 010: Replace `AssertUnwindSafe` wrapper around main loop with structured error handling

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 753e3ed..HEAD -- src/engine/app.rs`
> If `app.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: M
- **Risk**: MED
- **Depends on**: none
- **Category**: correctness
- **Planned at**: commit `753e3ed`, 2026-06-11

## Why this matters

The entire main loop at `app.rs:1165-1173` is wrapped in `std::panic::catch_unwind(AssertUnwindSafe(...))`. The `AssertUnwindSafe` wrapper tells the compiler "I promise this closure is safe to resume after a panic" — but the closure captures `&mut self` (the `VisualizerApp` struct with GPU state, audio engine, terminal transport, and shared state mutexes). If a panic occurs mid-frame, the application:

1. Logs the panic to stderr
2. Drops the `VisualizerApp` struct
3. Exits

The problem: `AssertUnwindSafe` removes the compiler's ability to catch unsound behavior during partial state corruption. The `catch_unwind` itself is not the issue — it's a reasonable last-resort guard. The issue is that `AssertUnwindSafe` suppresses warnings about which state is NOT safe to unwind. A better approach: scope the `catch_unwind` to only wrap the per-frame processing (where a panic means "skip this frame, continue next frame"), and remove `AssertUnwindSafe` by scoping the captured state to only what's actually unwind-safe.

## Current state

`src/engine/app.rs:1165-1173`:

```rust
pub fn run(&mut self) {
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        self.run_loop();
    }));

    if let Err(err) = result {
        eprintln!("Application panicked: {:?}", err);
    }
}
```

The entire `self.run_loop()` is captured by the closure — that's all frame processing, terminal output, audio, and GPU state. `AssertUnwindSafe` suppresses the compiler's `UnwindSafe` trait check on `&mut self`.

## Steps

### Step 1: Scope `catch_unwind` to per-frame processing only

Replace the outer `run()` method's `catch_unwind` wrapper with per-frame guarding inside `run_loop()`. The strategy: each frame iteration is wrapped individually. If a frame panics, the error is caught, state is cleaned up, and the loop continues (or exits gracefully).

In `run_loop()` (around line 1118), wrap the frame processing block. The frame processing covers approximately lines 1120-1160 (the per-frame work from FFT processing through terminal output). Remove the `catch_unwind` from `run()`.

**New `run()`:**
```rust
pub fn run(&mut self) {
    // Terminal cleanup is handled by TerminalGuard and Drop impls
    self.run_loop();
}
```

**New per-frame guard in `run_loop()`:**
Around line 1120, where frame processing begins (the main work between `loop {` and `}`), wrap the frame body:

```rust
// Per-frame panic guard — if a single frame panics, log and continue
let frame_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
    // ... existing frame body (FFT, features, render, output) ...
}));

if let Err(panic_err) = frame_result {
    tracing::error!("Frame processing panicked: {:?}", panic_err);
    // Continue the loop — GPU state may be corrupt, but next frame re-initializes
}
```

Using `AssertUnwindSafe` on a per-frame basis is safer than on the entire loop because:
- A single frame panic doesn't take down the application
- GPU resources are recreated on each frame's `render()` call
- Audio decode thread continues independently
- Terminal output state is reconstructed next frame

The per-frame scope is also much narrower — it captures local frame variables (buffers, features) rather than `&mut self`.

**Verify**: `cargo check` exits 0. May need to adjust the closure to avoid capturing `self` — instead pass what the frame needs as separate variables.

### Step 2: Refine the closure to avoid capturing `&mut self`

The `run_loop()` method accesses `self` extensively (GPU renderer, audio engine, transport, state, keyboard, CLI config). The simplest approach that avoids `AssertUnwindSafe` on the full `self` is to extract the frame body into a function that takes individual `&mut` references to the components it needs, rather than `&mut self`:

```rust
fn process_frame(
    audio_engine: &mut AudioEngine,
    fft_processor: &mut FFTProcessor,
    state: &mut EngineState,
    gpu_renderer: &mut GpuRenderer,
    transport: &mut Transport,
    keyboard: &mut KeyboardInput,
    config: &Cli,
) -> Result<(), Box<dyn std::any::Any + Send>> {
    std::panic::catch_unwind(AssertUnwindSafe(|| {
        // frame body
    }))
}
```

This is a larger refactor. If this feels too risky, a lighter alternative:

```rust
// Minimal panic boundary: wrap only the GPU render + transport output
let frame_result = std::panic::catch_unwind(AssertUnwindSafe(|| {
    self.gpu_renderer.render_frame(...)?;
    self.transport.render(...);
}));
```

**Lighter approach (recommended):** Only wrap the GPU render + transport output (the most likely panic sites from wgpu errors and buffer operations). The audio processing and FFT analysis stay outside the guard.

**Verify**: `cargo check` exits 0.

### Step 3: Run test suite

**Verify**: `cargo test` exits 0 with all 125+ tests passed.

## Test plan

No new tests needed for this change — it's a restructuring of the error boundary. The existing tests verify that individual components work correctly.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] The outer `run()` method no longer wraps `self.run_loop()` in `catch_unwind`
- [ ] The per-frame guard uses `AssertUnwindSafe` only on the minimal closure, not on `&mut self`
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- A refactor to extract frame processing into a separate function would affect many call sites — if this proves too invasive, fall back to the lighter approach (wrapping only GPU + transport).
- Any test fails that was passing before.

## Maintenance notes

- If a new panic-prone component is added to the frame loop (e.g., network I/O for streaming), its call should be inside the per-frame guard.
- The `AssertUnwindSafe` in the per-frame guard is still technically suppressing the `UnwindSafe` trait, but the scope is small enough that manual audit of captured variables is feasible.