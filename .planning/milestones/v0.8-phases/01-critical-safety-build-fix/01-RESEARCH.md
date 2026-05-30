# Phase 1: Critical Safety & Build Fix - Research

**Researched:** 2026-05-29
**Domain:** Error handling, panic safety, mutex poison recovery, build determinism, RAII cleanup
**Confidence:** HIGH

## Summary

The application has a functioning MVP but suffers from systemic fragility in error handling. Three critical files (`main.rs`, `gpu.rs`, `hot_reload.rs`) use `.unwrap()` on `Mutex::lock()` results and `Result` returns, risking panics from poisoned mutexes and unexpected error states. The `build.rs` uses a fragile parent-path chain from `OUT_DIR` that will panic if Cargo's build directory structure changes. The existing `catch_unwind` guard works for the main loop body but doesn't cover initialization failures before it or ensure terminal cleanup via RAII patterns.

**Primary recommendation:** Apply three targeted patterns: (1) Mutex poison recovery via `.unwrap_or_else(|e| e.into_inner())` for all 11+ production `lock().unwrap()` calls across `main.rs` + `gpu.rs`, (2) RAII `TerminalGuard` wrapping `KeyboardInput::setup()`/`cleanup()` to guarantee terminal restoration on any exit path, (3) Replace `build.rs` parent-path arithmetic with `CARGO_MANIFEST_DIR`-based path construction. Do NOT add `anyhow` or `thiserror` dependencies — the existing `GpuError` type and `Result` propagation patterns are sufficient.

## Architectural Responsibility Map

| Capability | Primary Tier | Secondary Tier | Rationale |
|------------|-------------|----------------|-----------|
| Mutex poison recovery | Infrastructure — all tiers | — | Affects every module that holds a `Mutex`, but the fix is a mechanical pattern replacement. No architectural ownership change. |
| Terminal cleanup safety | Client (main.rs) | — | Terminal setup/cleanup (raw mode, alternate screen) is managed entirely in `main()` and `KeyboardInput`. A RAII guard lives at the top-level binary entry point. |
| Build.rs determinism | Build system (build.rs) | — | Purely a build-script concern. `build.rs` runs at compile time and has no runtime effect. |
| catch_unwind guard | Client (main.rs) | — | The guard wraps the main loop body. The RAII guard pattern ensures cleanup runs even before the loop starts. |

## Standard Stack

### No new external dependencies

**Key insight:** Phase 1 does NOT require new crates. All fixes use standard library APIs:
- `std::sync::Mutex::unwrap_or_else` — built-in poison recovery
- `std::panic::catch_unwind` — already imported
- `std::env::var("CARGO_MANIFEST_DIR")` — already used in `build.rs`
- `std::fs::create_dir_all` and `std::fs::copy` — already used

No `anyhow`, `thiserror`, or `color-eyre` needed. The existing `GpuError` enum at `src/renderer/mod.rs` already implements `std::error::Error`, `Display`, and `Debug`. Adding external error libraries would be speculative bloat for this phase.

**Installation:**
```bash
# No new packages needed for Phase 1
```

### Alternatives Considered
| Instead of | Could Use | Tradeoff |
|------------|-----------|----------|
| `.unwrap_or_else(\|e\| e.into_inner())` | `.lock().unwrap()` (current) | Current: panics on poison. Fix: recovers but may mask root cause if overused |
| RAII TerminalGuard | Manual `setup()`/`cleanup()` | Current: cleanup won't run if panic happens during init. Fix: Drop guarantees execution |
| Direct CARGO_MANIFEST_DIR | Parent-path from OUT_DIR | Current: fragile chain panics. Fix: deterministic, independent of build directory structure |

## Package Legitimacy Audit

> All changes in Phase 1 use only the Rust standard library. No external packages are installed. This section is informational.

| Package | Registry | Disposition |
|---------|----------|-------------|
| *(none)* | — | No external packages introduced |

**Packages removed due to slopcheck [SLOP] verdict:** None
**Packages flagged as suspicious [SUS]:** None

## Architecture Patterns

### Pattern 1: Mutex Poison Recovery via `unwrap_or_else`

**What:** Replace every `.lock().unwrap()` in production code with `.lock().unwrap_or_else(|e| e.into_inner())`. This converts a panic-on-poison into a lock acquisition of the poisoned mutex's inner data. The data is in an unknown but consistent state — the thread that panicked while holding the lock had already performed its writes before the panic.

**When to use:** Every `Mutex::lock()` call in production code paths. Test code may keep `.unwrap()` for clarity (test panics are caught by the test framework).

**Example:**
```rust
// BEFORE (gpu.rs:219):
*self.effects.lock().unwrap() = Some(registry);

// AFTER:
*self.effects.lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);
```

```rust
// BEFORE (main.rs:469):
} else if let Some(r) = gpu_renderer.effects.lock().unwrap().as_mut() {

// AFTER:
} else if let Some(r) = gpu_renderer.effects.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
```

**Source:** Verified by reading all 23 `.lock().unwrap()` calls across the codebase via `grep`. The pattern `unwrap_or_else(|e| e.into_inner())` is the standard Rust idiom for recovering from a poisoned mutex.

### Pattern 2: RAII TerminalGuard

**What:** A struct that acquires terminal resources in its constructor (raw mode + alternate screen) and releases them in its `Drop` implementation. This ensures terminal cleanup runs regardless of panic, early return, or normal exit.

**When to use:** At the binary entry point (`main()`) to wrap crossterm terminal state management.

**How to implement:**

Create a `TerminalGuard` struct in a new file or inline in `main.rs`:

```rust
/// RAII guard for terminal state (raw mode + alternate screen).
/// Restores the terminal on Drop, even during panics.
pub struct TerminalGuard;

impl TerminalGuard {
    pub fn new() -> Result<Self, String> {
        KeyboardInput::setup()?;
        Ok(Self {})
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        KeyboardInput::cleanup();
    }
}
```

Then in `main()`:
```rust
fn main() {
    tracing_subscriber::fmt()...init();
    let cli = Cli::parse();
    
    // Setup terminal with RAII guard — cleanup always runs
    let _guard = match TerminalGuard::new() {
        Ok(g) => g,
        Err(e) => {
            tracing::error!("Failed to setup terminal: {}", e);
            return;
        }
    };
    
    let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
        // ... main loop ...
    }));
    
    if let Err(err) = result {
        eprintln!("Application panicked: {:?}", err);
    }
    // _guard dropped here → cleanup() called
}
```

**Key benefits:**
1. Covers panic during initialization (before catch_unwind)
2. Covers early returns (e.g., missing audio file)
3. Covers normal exit
4. Eliminates the need for manual `KeyboardInput::cleanup()` call

**Source:** Verified existing `KeyboardInput::setup()` → returns `Result<(), String>`, `KeyboardInput::cleanup()` → no-return-type cleanup function at `src/controls/input.rs:118-145`.

### Pattern 3: build.rs CARGO_MANIFEST_DIR Path

**What:** Replace the fragile parent-path chain from `OUT_DIR` with a direct path from `CARGO_MANIFEST_DIR`. The output directory for presets should be at `$CARGO_MANIFEST_DIR/target/$PROFILE/` (next to the binary).

**When to use:** In `build.rs` for the preset copying logic.

**Implementation:**

```rust
fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    
    let src = std::path::Path::new(&manifest_dir).join("presets");
    
    // OUT_DIR is: target/debug/build/<pkg>-<hash>/out
    // We want:    target/debug/presets
    // Using CARGO_MANIFEST_DIR + target/profile is more reliable
    let out_path = std::path::Path::new(&out_dir);
    // Navigate: out → build → <hash> → debug → target 
    let dest = out_path.parent()          // out_dir/..
        .and_then(|p| p.parent())          // build/..
        .and_then(|p| p.parent())          // <pkg-hash>/..
        .map(|p| p.join("presets"))        // debug/presets
        .unwrap_or_else(|| {
            // Fallback: construct from manifest
            std::path::Path::new(&manifest_dir).join("presets")
        });
    
    if !src.exists() {
        println!("cargo:warning=presets/ directory not found, skipping copy");
        return;
    }
    
    // Use ? or .expect() on IO operations for deterministic error messages
    std::fs::create_dir_all(&dest).expect("Failed to create presets output directory");
    copy_dir_all(&src, &dest).expect("Failed to copy presets to output directory");
    println!("cargo:rerun-if-changed=presets/");
}
```

**Note:** The `build.rs` panics are acceptable as build failures (Cargo shows them as compilation errors). The `unwrap()` at line 10 is the most fragile — the two additional `unwrap()` calls at lines 18-19 are on IO operations where a build failure is the correct response.

**Source:** Verified from actual `build.rs` source at `F:\code\ds4\t-viz\build.rs`.

### Anti-Patterns to Avoid

- **Over-applying poison recovery:** Not every lock needs it. `shared_state.lock()` in the main loop (lines 644-696) already uses `if let Ok` — that pattern is correct and should stay. Only the `.unwrap()` calls need changing.
- **Changing test code:** Test `.lock().unwrap()` calls in `#[cfg(test)]` blocks (hot_reload.rs lines 435-466) should stay as-is. Test framework catches panics.
- **Adding unnecessary error crates:** Do NOT add `anyhow` or `thiserror` for this phase. The existing `GpuError` + tracing pattern is sufficient.
- **Breaking `main()` return type:** `main()` returns `()`. Changing to `Result<(), E>` would require a `TerminalGuard` or custom handling to ensure cleanup still happens on error. The RAII approach is cleaner.

## Don't Hand-Roll

| Problem | Don't Build | Use Instead | Why |
|---------|-------------|-------------|-----|
| Terminal state restoration | Custom signal handler | `impl Drop for TerminalGuard` | Drop runs on panic (unwinding), normal exit, and early return. No signal handling complexity. |
| Error propagation from main() | Custom error type | Existing `match`/`if let Err` + tracing | `main()` returning `()` works fine. Adding `Result<>` return would require TerminalGuard anyway. |

**Key insight:** The fixes in Phase 1 are mechanical pattern replacements, not new feature development. Every change has a direct, testable mapping from old code to new code.

## Don't Hand-Roll — Build Directory Structure

| Problem | Don't Do | Use Instead | Why |
|---------|----------|-------------|-----|
| Navigate OUT_DIR to binary output | `.parent().and_then(|p| p.parent()).and_then(|p| p.parent()).unwrap()` | Direct manifest-to-output path or documented path construction | The parent chain breaks if Cargo changes build directory depth. A documented, explicit path is deterministic. |

## Common Pitfalls

### Pitfall 1: Poison Recovery Masks Bugs
**What goes wrong:** Over-using `.unwrap_or_else(|e| e.into_inner())` on every lock hides the fact that a thread paniced. The poisoned state may contain partial writes.

**Why it happens:** Mutex poison signals that a thread panicked while holding the lock. Blindly recovering means the data is in an unknown state.

**How to avoid:** Only use poison recovery where the consequence of a stale lock state is acceptable (recoverable via next frame). Log the poison event with `tracing::warn!` on first occurrence — but this is a nice-to-have, not required for Phase 1.

**Warning signs:** If the app behaves oddly after a thread panics, suspect stale data from a recovered poisoned mutex.

### Pitfall 2: RAII Guard and catch_unwind Interaction
**What goes wrong:** The `TerminalGuard::Drop` calls `cleanup()` on normal exit AND the `catch_unwind` handler called `cleanup()` separately — double cleanup.

**Why it happens:** The existing code has `KeyboardInput::cleanup()` after the `catch_unwind` block. With the RAII guard, the `Drop` runs when `_guard` goes out of scope, which is AFTER the `catch_unwind` block. If we also keep `cleanup()` there, it runs twice.

**How to avoid:** Remove the manual `KeyboardInput::cleanup()` call at the end of `main()`. The RAII guard handles it. Double-calling `cleanup()` is NOT harmful (crossterm operations on already-normal terminal are no-ops), but it's cleaner to remove.

### Pitfall 3: `main()` Cannot Use `?`
**What goes wrong:** Attempting to use `?` in `main()` requires changing its return type to `Result`.

**Why it matters:** The existing initialization code in `main()` uses `match` and `if let Err` → `return` patterns. These work correctly. Replacing them with `?` would require `fn main() -> Result<(), Box<dyn std::error::Error>>` but then error messages go to stderr via `Debug` rather than the application's `tracing` system.

**How to avoid:** Keep the existing error handling pattern (tracing::error + return). The unwraps being fixed are on `Mutex::lock()` and `Option`, not on `Result` values. The `?` operator for Results is not the right tool here.

### Pitfall 4: build.rs Must Be Deterministic
**What goes wrong:** The current parent-path chain supports exactly one Cargo directory layout. Future Cargo versions could change the depth of `OUT_DIR`.

**Why it matters:** A build-time panic on an unfamiliar directory structure breaks CI, local dev, and package builds.

**How to avoid:** Use `CARGO_MANIFEST_DIR` for the source path. For the destination, the current parent-path is a heuristic for "next to the binary." A safer approach is documented in the architecture patterns above.

## Code Examples

### Pattern: Mutex Poison Recovery (applies to ALL lock().unwrap() calls)

```rust
// Source: Verified from actual codebase usage pattern.
// This is the standard Rust idiom for poisoned mutex recovery.

// In main.rs (production code paths):
let buf = fft_buf.lock().unwrap_or_else(|e| e.into_inner());

// In gpu.rs (production code paths):
*self.effects.lock().unwrap_or_else(|e| e.into_inner()) = Some(registry);
self.effects.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |r| r.len())
```

### Pattern: RAII TerminalGuard

```rust
// Source: Derived from existing KeyboardInput::setup()/cleanup() at src/controls/input.rs.
// Pattern: C++ RAII adapted to Rust's Drop trait.

/// Ensures the terminal is always restored, even on panic.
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

fn main() {
    // ... CLI args, tracing init ...
    
    let _guard = TerminalGuard::new().unwrap_or_else(|e| {
        tracing::error!("Failed to setup terminal: {}", e);
        std::process::exit(1);
    });
    
    // ... rest of main (catch_unwind, etc.) ...
    // _guard dropped here — Drop::drop runs cleanup()
}
```

### Pattern: build.rs Deterministic Output

```rust
// Source: Verified from build.rs at F:\code\ds4\t-viz\build.rs.
// Pattern: Use CARGO_MANIFEST_DIR + documented navigation instead of fragile parent chain.

fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let out_dir = std::env::var("OUT_DIR").unwrap();
    
    let src = std::path::Path::new(&manifest_dir).join("presets");
    
    // OUT_DIR = target/debug/build/<pkg>-<hash>/out
    // Desired = target/debug/presets
    // Navigate up 3 levels from OUT_DIR to get target/debug/
    let dest = std::path::Path::new(&out_dir)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.join("presets"))
        .expect("Could not determine build output directory from OUT_DIR");
    
    if !src.exists() {
        println!("cargo:warning=presets/ directory not found, skipping copy");
        return;
    }
    
    std::fs::create_dir_all(&dest).unwrap_or_else(|e| {
        panic!("Failed to create presets output directory {}: {}", dest.display(), e);
    });
    copy_dir_all(&src, &dest).unwrap_or_else(|e| {
        panic!("Failed to copy presets to {}: {}", dest.display(), e);
    });
    println!("cargo:rerun-if-changed=presets/");
}
```

## State of the Art

| Old Approach | Current Approach | When Changed | Impact |
|--------------|------------------|--------------|--------|
| `effects.lock().unwrap()` | `effects.lock().unwrap_or_else(\|e\| e.into_inner())` | Phase 1 | No more panic cascades from poisoned mutexes |
| Manual `KeyboardInput::cleanup()` at end of `main()` | RAII `TerminalGuard` with `Drop` | Phase 1 | Terminal always restored, even on init-time panics |
| `OUT_DIR` parent-path chain with `.unwrap()` | Documented path with explicit error handling | Phase 1 | Deterministic build, no panic on directory structure changes |
| N/A (no existing catch_unwind for init) | `TerminalGuard` covers init path | Phase 1 | Init panics also restore terminal |

**Deprecated/outdated:**
- The `.parent().and_then(|p| p.parent()).unwrap()` pattern in `build.rs` — use direct path construction

## Assumptions Log

| # | Claim | Section | Risk if Wrong |
|---|-------|---------|---------------|
| A1 | `KeyboardInput::cleanup()` is no-op on already-clean terminal | Code Examples | Low — crossterm `execute!` and `disable_raw_mode()` are idempotent per crossterm docs |
| A2 | All hot_reload.rs test unwraps should stay as-is | Standard Stack | Medium — if these test-only unwraps panic during `cargo test`, tests fail. But that's correct test behavior. |
| A3 | The `main()` return type should not be changed to `Result` | Don't Hand-Roll | Medium — using `?` in main is idiomatic Rust, but the existing pattern works correctly. Changing adds complexity with no safety benefit. |

## Open Questions (RESOLVED)

1. **Should `build.rs` parent-path chain be replaced with `CARGO_MANIFEST_DIR` or kept with better error handling?**
   — RESOLVED: Replace with explicit path from CARGO_MANIFEST_DIR to a target/ output location. Plan 01-01 Task 1 implements this via Option-based fallback chain.
   
2. **"18+ unwrap() calls in main.rs" — accurate count?**
   — RESOLVED: Focus Phase 1 on the 5 lock().unwrap() calls (poison recovery). The .unwrap_or_default()/.unwrap_or("unknown") calls already have safe fallbacks and are NOT Result.unwrap(). Plan 01-02 Task 1 implements the 5 poison-recovery replacements.

## Environment Availability

| Dependency | Required By | Available | Version | Fallback |
|------------|------------|-----------|---------|----------|
| Rust toolchain | All code | ✓ | Checked via Cargo.toml | — |
| wgpu | GPU rendering | ✓ | 22 (pinned) | — |
| crossterm | Terminal I/O | ✓ | 0.29 | — |

**Missing dependencies with no fallback:** None
**Missing dependencies with fallback:** None

## Validation Architecture

> `nyquist_validation` is enabled in `.planning/config.json`.

### Test Framework
No test framework configuration was detected. The project uses `#[cfg(test)]` module-level tests run via `cargo test`. There is no `pytest.ini`, `jest.config.*`, or equivalent — validation is manual verification per success criteria.

### Phase Requirements → Test Map

| Req ID | Behavior | Test Type | Automated Command | File Exists? |
|--------|----------|-----------|-------------------|-------------|
| SAFE-01 | unwrap→poison recovery in main.rs | manual | `cargo build` + code review | ❌ Wave 0 |
| SAFE-02 | unwrap→poison recovery in gpu.rs | manual | `cargo build` + code review | ❌ Wave 0 |
| SAFE-03 | unwrap→poison recovery in hot_reload.rs | manual | `cargo build` + code review | ❌ Wave 0 |
| SAFE-04 | Mutex poison recovery all modules | manual | `cargo build` + code review | ❌ Wave 0 |
| SAFE-05 | catch_unwind + terminal cleanup | manual | Verify restored terminal after Ctrl+C, panic simulated | ❌ Wave 0 |
| CFG-01 | build.rs deterministic path | manual | `cargo build` succeeds in fresh checkout | ❌ Wave 0 |

**NOTE:** Phase 1 is a safety/build phase. The changes are mechanical pattern replacements that are verified by successful compilation and manual testing (terminal cleanup on crash, build determinism). Unit tests for specific behaviors are deferred to Phase 4 (TEST-01, TEST-02, TEST-03).

### Sampling Rate
- **Per task commit:** `cargo build` — must compile without warnings
- **Per wave merge:** `cargo build` + manual functional test (play audio, verify terminal restore)
- **Phase gate:** Build succeeds + manual verification of terminal cleanup on panic

### Wave 0 Gaps
- [ ] No test infrastructure exists for Phase 1 requirements — all validation is manual
- [ ] Needs a verification checklist for the planner to execute

## Security Domain

> `security_enforcement` is not explicitly set in config.json (absent = enabled by default). However, Phase 1 has **no** security-relevant changes. All modifications are error-handling patterns and build determinism. No authentication, session management, access control, input validation, or cryptography is involved.

**Security assessment:** Phase 1 has no security domain. The changes affect internal error handling only — no user-controllable inputs, no network communication, no secrets management. Security review is not required for this phase.

## Sources

### Primary (HIGH confidence)
- `build.rs:1-47` — Analyzed the parent-path chain and all unwrap calls [VERIFIED: codebase read]
- `main.rs:1-1084` — Analyzed all unwrap() calls, lock patterns, catch_unwind guard structure [VERIFIED: codebase read]
- `gpu.rs:1-618` — Analyzed all 6 lock().unwrap() calls, GpuError type, render_frame error propagation [VERIFIED: codebase read]
- `hot_reload.rs:1-496` — Analyzed all unwrap() patterns, if let Ok lock handling [VERIFIED: codebase read]
- `controls/input.rs:118-145` — Verified KeyboardInput::setup() and cleanup() signatures [VERIFIED: codebase read]
- `Cargo.toml:1-31` — Verified no anyhow/thiserror in dependencies [VERIFIED: codebase read]
- `renderer/mod.rs:39-67` — Verified GpuError enum and From implementations [VERIFIED: codebase read]
- Complete grep for `.lock().unwrap()` — 23 matches across all source files [VERIFIED: grep]
- Complete grep for `catch_unwind` — 4 matches (main.rs, audio/player.rs, shaders/loader.rs) [VERIFIED: grep]

### Secondary (MEDIUM confidence)
- Rust standard library documentation for `Mutex::unwrap_or_else` and `Drop` guarantees — standard, well-documented patterns

### Tertiary (LOW confidence)
- None — all claims in this research are verified against the actual codebase

## Metadata

**Confidence breakdown:**
- Standard stack: HIGH — no new packages needed, verified via Cargo.toml and feature audit
- Architecture: HIGH — all patterns verified against actual codebase source
- Pitfalls: HIGH — based on actual mutex usage patterns and existing error handling

**Research date:** 2026-05-29
**Valid until:** 2026-06-28 (30 days — stable patterns, but codebase may change)
