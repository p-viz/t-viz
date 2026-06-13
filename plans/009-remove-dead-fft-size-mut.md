# Plan 009: Remove dead `fft_size_mut()` method

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- src/fft/processor.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

`fft_size_mut()` at `src/fft/processor.rs:116-118` exposes a mutable reference to `self.fft_size` without re-initializing the FFT plan, input buffer, spectrum buffer, or Hann window. If any caller writes through it, the pre-allocated buffers would be the wrong size relative to `fft_size`, causing truncation or out-of-bounds reads. The method is currently dead code (no callers), but it's a public API hazard that could break things silently if someone uses it.

## Current state

- `src/fft/processor.rs:116-118`:
  ```rust
  /// Returns mutable reference to FFT size for reconfiguration.
  pub fn fft_size_mut(&mut self) -> &mut usize {
      &mut self.fft_size
  }
  ```
- No callers exist (verified by searching for `fft_size_mut` across the codebase)

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `src/fft/processor.rs`

**Out of scope**:
- Any other files

## Steps

### Step 1: Delete `fft_size_mut()`

Remove lines 115-118 from `src/fft/processor.rs`:
```rust
    /// Returns mutable reference to FFT size for reconfiguration.
    pub fn fft_size_mut(&mut self) -> &mut usize {
        &mut self.fft_size
    }
```

### Step 2: Verify

```
cargo test && cargo clippy --all-targets
```

## Test plan

- No new tests needed — removing dead code

## Done criteria

- [ ] `fft_size_mut` does not exist in `src/fft/processor.rs`
- [ ] `cargo test` exits 0
- [ ] `cargo clippy --all-targets` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
- A caller is discovered that wasn't found in recon (if so, STOP — the method may need to be kept or replaced with a proper `reconfigure` method)
