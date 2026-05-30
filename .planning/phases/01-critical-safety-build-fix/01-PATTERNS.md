# Phase 1: Critical Safety & Build Fix - Pattern Map

**Mapped:** 2026-05-29
**Files analyzed:** 4 new/modified files
**Analogs found:** 4 / 4

## File Classification

| New/Modified File | Role | Data Flow | Closest Analog | Match Quality |
|-------------------|------|-----------|----------------|---------------|
| `src/main.rs` | entry-point / orchestrator | request-response + event-driven | `src/audio/player.rs` (catch_unwind, Drop), `src/vis/effect_registry.rs` (lock_safe) | role-match |
| `src/renderer/gpu.rs` | service / renderer | request-response (per-frame) | `src/vis/effect_registry.rs` (lock_safe), `src/renderer/gpu.rs:288-293` (map_err) | exact |
| `src/shaders/hot_reload.rs` | service / watcher | event-driven | `src/vis/effect_registry.rs` (lock_safe), `src/shaders/hot_reload.rs:134-140` (if let Ok) | exact |
| `build.rs` | build-script | batch (compile-time) | `src/vis/effect_registry.rs` (unwrap_or_else), `build.rs:1-47` (existing self-pattern) | role-match |

## Pattern Assignments

### `src/main.rs` (entry-point/orchestrator, request-response + event-driven)

**Analog:** `src/vis/effect_registry.rs:9-11` (Mutex poison recovery), `src/audio/player.rs:626-632` (RAII Drop impl), `src/audio/player.rs:315-342` (catch_unwind), `src/shaders/hot_reload.rs:134-140` (if let Ok), `src/main.rs:645-696` (existing if let Ok)

#### Mutex poison recovery pattern (import this pattern for 5 lock() calls)

**Source:** `src/vis/effect_registry.rs:9-11` — This is the EXACT production pattern already in the codebase. A helper function `lock_safe` wraps the poison recovery idiom.

```rust
// src/vis/effect_registry.rs:9-11
fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
```

**Existing calls in main.rs to replace (5 locations):**

Line 469 — lock effects for single-file preset registration:
```rust
// BEFORE (main.rs:469):
} else if let Some(r) = gpu_renderer.effects.lock().unwrap().as_mut() {

// AFTER:
} else if let Some(r) = gpu_renderer.effects.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
```

Line 495 — lock effects for directory preset registration:
```rust
// BEFORE (main.rs:495):
if let Some(r) = gpu_renderer.effects.lock().unwrap().as_mut() {

// AFTER:
if let Some(r) = gpu_renderer.effects.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
```

Line 903 — lock fft buffer for sample copy:
```rust
// BEFORE (main.rs:903):
let buf = fft_buf.lock().unwrap();

// AFTER:
let buf = fft_buf.lock().unwrap_or_else(|e| e.into_inner());
```

Line 928 — lock fft buffer for waveform:
```rust
// BEFORE (main.rs:928):
let buf = &fft_buf.lock().unwrap();

// AFTER:
let buf = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
```

Line 936 — lock fft buffer for RMS:
```rust
// BEFORE (main.rs:936):
let fft_samples = &fft_buf.lock().unwrap();

// AFTER:
let fft_samples = &fft_buf.lock().unwrap_or_else(|e| e.into_inner());
```

#### Existing correct if let Ok pattern (preserve as-is, reference pattern)

**Source:** `src/main.rs:644-672` — Already uses `if let Ok` for shared_state locks. This is the correct pattern that should STAY.

```rust
// src/main.rs:644-653 (correct pattern, do not change)
let hot_reload_error = if cli.dev_mode {
    if let Ok(mut s) = shared_state.lock() {
        // ...
    } else {
        None
    }
    // ...
};
```

**Analog source** `src/shaders/hot_reload.rs:134-140` — Same if let Ok pattern:
```rust
// src/shaders/hot_reload.rs:134-140
let is_active_or_cached = if let Ok(guard) = self.effects.lock() {
    guard.as_ref().map(|r| {
        r.active_name() == shader_source.name || r.cache.iter().any(|(n, _)| n == &shader_source.name)
    }).unwrap_or(false)
} else {
    false
};
```

#### RAII TerminalGuard pattern (new code)

**Analog source:** `src/audio/player.rs:626-632` — The only existing `Drop` impl in the codebase. Uses `stop_flag` + `handle.join()` for cleanup.

```rust
// src/audio/player.rs:626-632
impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.decode_handle.take() {
            let _ = handle.join();
        }
    }
}
```

**New pattern to follow:** TerminalGuard struct (inline in main.rs or as a utility):
```rust
/// RAII guard for terminal state (raw mode + alternate screen).
/// Restores the terminal on Drop, even during panics.
struct TerminalGuard;

impl TerminalGuard {
    fn new() -> Result<Self, String> {
        KeyboardInput::setup()?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        KeyboardInput::cleanup();
    }
}
```

**Source for setup/cleanup:** `src/controls/input.rs:118-145`:
```rust
// src/controls/input.rs:118-127
pub fn setup() -> Result<(), String> {
    use crossterm::cursor::Hide;
    use crossterm::execute;
    use crossterm::terminal::{enable_raw_mode, DisableLineWrap, EnterAlternateScreen};
    enable_raw_mode().map_err(|e| e.to_string())?;
    execute!(std::io::stdout(), EnterAlternateScreen, Hide, DisableLineWrap)
        .map_err(|e| e.to_string())?;
    Ok(())
}

// src/controls/input.rs:133-145
pub fn cleanup() {
    use crossterm::cursor::Show;
    use crossterm::execute;
    use crossterm::terminal::{disable_raw_mode, EnableLineWrap, LeaveAlternateScreen};
    let _ = execute!(std::io::stdout(), LeaveAlternateScreen, Show, EnableLineWrap);
    let _ = disable_raw_mode();
}
```

**Implementation in main():**

The TerminalGuard replaces the manual `KeyboardInput::setup()` / `KeyboardInput::cleanup()` at the start/end of `main()`. The guard is created before `catch_unwind` and removed at the end of `main()` via Drop, covering init panics.

```rust
// REPLACE lines 234-238:
// let mut keyboard = KeyboardInput::new();
// if let Err(e) = KeyboardInput::setup() {
//     tracing::error!("Failed to setup terminal: {}", e);
//     return;
// }

// WITH:
let _guard = match TerminalGuard::new() {
    Ok(g) => g,
    Err(e) => {
        tracing::error!("Failed to setup terminal: {}", e);
        return;
    }
};

// REMOVE line 1083:
// KeyboardInput::cleanup();
// (Drop handles it)
```

#### catch_unwind pattern (preserve and extend coverage)

**Analog source:** `src/audio/player.rs:315-342` — Decode thread wraps packet decode in catch_unwind:

```rust
// src/audio/player.rs:315-342
let samples_result = panic::catch_unwind(AssertUnwindSafe(|| {
    let mut audio = loaded.lock().unwrap();
    decode_packet_to_f32(&mut *audio.decoder, &packet)
}));

let samples = match samples_result {
    Ok(Ok(s)) => s,
    Ok(Err(e)) => {
        tracing::warn!("Decode error: {}", e);
        continue;
    }
    Err(panic_info) => {
        let msg = if let Some(s) = panic_info.downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = panic_info.downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        tracing::warn!("Decoder panic in packet: {}", msg);
        continue;
    }
};
```

**Analog source:** `src/shaders/loader.rs:291-294` — init wraps effect creation in catch_unwind:

```rust
// src/shaders/loader.rs:291-294
let init_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
    use crate::vis::effect_trait::VisualEffect;
    effect.init(device, config);
})).is_ok();
```

**main.rs existing catch_unwind (lines 573-1075)** — Keep the existing structure but move it AFTER TerminalGuard creation:

```rust
// main.rs:573-1075 (existing, preserve structure)
let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
    // ... main loop ...
}));

if let Err(err) = result {
    eprintln!("Application panicked: {:?}", err);
}
// TerminalGuard::drop() runs here → cleanup()
```

---

### `src/renderer/gpu.rs` (service/renderer, request-response per-frame)

**Analog:** `src/vis/effect_registry.rs:9-11` (lock_safe pattern), `src/renderer/gpu.rs:288-293` (map_err pattern)

#### Mutex poison recovery (replace 6 calls)

**Import the pattern.** The simplest approach is to use inline `unwrap_or_else(|e| e.into_inner())` on all 6 calls.

Line 219 — set_effect_registry:
```rust
// BEFORE:
*self.effects.lock().unwrap() = Some(registry);

// AFTER:
*self.effects.lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);
```

Line 247 — resize with registry init:
```rust
// BEFORE:
if let Some(ref mut registry) = *self.effects.lock().unwrap() {

// AFTER:
if let Some(ref mut registry) = *self.effects.lock().unwrap_or_else(|e| e.into_inner()) {
```

Line 259 — effect_count:
```rust
// BEFORE:
self.effects.lock().unwrap().as_ref().map_or(0, |r| r.len())

// AFTER:
self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |r| r.len())
```

Line 263 — active_effect_name:
```rust
// BEFORE:
self.effects.lock().unwrap().as_ref().map_or(String::new(), |r| r.active_name().to_string())

// AFTER:
self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(String::new(), |r| r.active_name().to_string())
```

Line 267 — active_effect_index:
```rust
// BEFORE:
self.effects.lock().unwrap().as_ref().map_or(0, |r| r.active_index())

// AFTER:
self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |r| r.active_index())
```

Line 271 — activate_effect:
```rust
// BEFORE:
if let Some(ref mut registry) = *self.effects.lock().unwrap() {

// AFTER:
if let Some(ref mut registry) = *self.effects.lock().unwrap_or_else(|e| e.into_inner()) {
```

#### Existing correct GpuError pattern (preserve at line 288-293)

```rust
// src/renderer/gpu.rs:288-293 (preserve as-is)
let mut registry_guard = self
    .effects
    .lock()
    .map_err(|_| GpuError::Other("Effects mutex poisoned".to_string()))?;
```

This render_frame() path already correctly converts a poison error into a GpuError. This uses `map_err` to produce an `Err` result rather than recovering the lock. The `?` operator then propagates it upward. Keep this pattern as-is — it's a different strategy from poison recovery (error propagation vs recovery) that's appropriate for the render frame path.

---

### `src/shaders/hot_reload.rs` (service/watcher, event-driven)

**Analog:** `src/vis/effect_registry.rs:9-11` (lock_safe pattern), `src/shaders/hot_reload.rs:134-140` (existing if let Ok pattern)

#### Fix dangerous unwrap at line 74

**Problem:** `last_err.unwrap()` at line 74 is reachable when `max_retries = 0` (the for loop body never executes, so `last_err` is `None`).

```rust
// BEFORE (line 74):
Err(format!("Failed to read {}: {}", path.display(), last_err.unwrap()))

// AFTER:
Err(format!("Failed to read {} after {} retries: {}", path.display(), max_retries,
    last_err.map(|e| e.to_string()).unwrap_or_else(|| "no retries attempted".to_string())))
```

Or with `expect` which is acceptable here since this is an error path anyway:
```rust
Err(format!("Failed to read {}: {}", path.display(),
    last_err.expect("read_with_retry called with max_retries=0").to_string()))
```

#### Existing correct if let Ok patterns (preserve as-is, reference for main.rs)

```rust
// src/shaders/hot_reload.rs:134-140
let is_active_or_cached = if let Ok(guard) = self.effects.lock() {
    guard.as_ref().map(|r| {
        r.active_name() == shader_source.name || r.cache.iter().any(|(n, _)| n == &shader_source.name)
    }).unwrap_or(false)
} else {
    false
};

// src/shaders/hot_reload.rs:172-212
if let Ok(mut guard) = self.effects.lock() {
    if let Some(registry) = guard.as_mut() {
        // ...
    }
}

// src/shaders/hot_reload.rs:218-221
fn signal_effects_changed(&self) {
    if let Ok(mut s) = self.state.lock() {
        s.effects_dirty = true;
    }
}

// src/shaders/hot_reload.rs:224-230
fn set_error_state(&self, shader_name: &str, error_message: &str) {
    if let Ok(mut s) = self.state.lock() {
        s.last_hot_reload_error = Some(error_message.to_string());
        s.hot_reload_error_frames_remaining = 120;
    }
    (self.write_error)(shader_name, error_message);
}
```

**Note:** The 4 `lock().unwrap()` calls at lines 435, 444, 457, 466 are in `#[cfg(test)]` blocks. These should stay as-is because the test framework catches panics.

---

### `build.rs` (build-script, batch compile-time)

**Analog:** `src/vis/effect_registry.rs:9-11` (unwrap_or_else pattern), `build.rs:1-47` (existing self-pattern)

#### Fix fragile parent-path chain + replace unwrap with expect

Line 2-3 — env var retrieval (replace unwrap with expect for descriptive build failures):
```rust
// BEFORE:
let out_dir = std::env::var("OUT_DIR").unwrap();
let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();

// AFTER:
let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo");
let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set by Cargo");
```

Line 10 — fragile parent-path unwrap (replace with expect for descriptive error):
```rust
// BEFORE:
let dest = std::path::Path::new(&out_dir)
    .parent()
    .and_then(|p| p.parent())
    .and_then(|p| p.parent())
    .unwrap()
    .join("presets");

// AFTER:
let dest = std::path::Path::new(&out_dir)
    .parent()
    .and_then(|p| p.parent())
    .and_then(|p| p.parent())
    .unwrap_or_else(|| {
        // Fallback: construct from manifest_dir (resilient to Cargo directory structure changes)
        std::path::Path::new(&manifest_dir).parent()
            .map(|p| p.join("presets"))
            .unwrap_or_else(|| std::path::Path::new("presets").to_path_buf())
    })
    .join("presets");
```

Line 18-19 — IO operations (replace unwrap with expect for descriptive failure):
```rust
// BEFORE:
std::fs::create_dir_all(&dest).unwrap();
copy_dir_all(&src, &dest).unwrap();

// AFTER:
std::fs::create_dir_all(&dest).unwrap_or_else(|e| {
    panic!("Failed to create presets output directory {}: {}", dest.display(), e);
});
copy_dir_all(&src, &dest).unwrap_or_else(|e| {
    panic!("Failed to copy presets from {} to {}: {}", src.display(), dest.display(), e);
});
```

## Shared Patterns

### Mutex Poison Recovery (APPLIES TO: all modified production files)
**Source:** `src/vis/effect_registry.rs:9-11`
```rust
fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
```
**How to apply:** Replace every `.lock().unwrap()` in production code with `.lock().unwrap_or_else(|e| e.into_inner())`. Do NOT change `if let Ok(guard) = lock()` patterns (they already handle poison correctly by checking the Result). Do NOT change test code `.unwrap()` calls.

**Files affected:**
- `src/main.rs`: 5 replacements (lines 469, 495, 903, 928, 936)
- `src/renderer/gpu.rs`: 6 replacements (lines 219, 247, 259, 263, 267, 271)

### RAII Drop Cleanup (APPLIES TO: main.rs TerminalGuard)
**Source:** `src/audio/player.rs:626-632`
```rust
impl Drop for AudioPlayer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.decode_handle.take() {
            let _ = handle.join();
        }
    }
}
```
**How to apply:** Create `TerminalGuard` struct with `Drop` impl that calls `KeyboardInput::cleanup()`. The guard's `new()` calls `KeyboardInput::setup()`. Place the guard at the top of `main()` before `catch_unwind`.

### catch_unwind with Panic Report (APPLIES TO: main.rs)
**Source:** `src/audio/player.rs:315-342`
```rust
let samples_result = panic::catch_unwind(AssertUnwindSafe(|| { ... }));
let samples = match samples_result {
    Ok(Ok(s)) => s,
    Ok(Err(e)) => { /* handle error */ }
    Err(panic_info) => {
        let msg = if let Some(s) = panic_info.downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = panic_info.downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic".to_string()
        };
        /* handle panic */
    }
};
```
**How to apply:** The main.rs `catch_unwind` at lines 573-1075 already uses the same pattern. Keep it as-is, just move it after TerminalGuard creation.

### Build Script Error Descriptions (APPLIES TO: build.rs)
**Source:** `src/vis/effect_registry.rs:9-11` (unwrap_or_else pattern)
```rust
.unwrap_or_else(|e| {
    panic!("Descriptive error message including what failed: {}", e);
});
```
**How to apply:** Replace bare `.unwrap()` calls in build.rs with `.expect("context")` or `.unwrap_or_else(|e| panic!("context: {}", e))` for all 4 unwrap calls.

## No Analog Found

| File | Role | Data Flow | Reason |
|------|------|-----------|--------|
| `build.rs` | build-script | batch | No other build scripts in project. Use standard Rust practices: `expect()` for env vars, `unwrap_or_else` for IO. |
| `src/main.rs` (TerminalGuard) | entry-point | initialization | No existing RAII guard for terminal in the codebase. Analog is the `Drop` impl in `AudioPlayer`. |

## Metadata

**Analog search scope:** `src/` (all .rs files), `build.rs`
**Files scanned:** All Rust source files via grep for `.lock().unwrap()`, `catch_unwind`, `impl Drop`, `.unwrap_or_else`
**Pattern extraction date:** 2026-05-29
**Key discovery:** `src/vis/effect_registry.rs:9-11` already defines a `lock_safe()` function using the exact `unwrap_or_else(|e| e.into_inner())` pattern — this is the canonical poison recovery pattern to replicate across all modified files.
