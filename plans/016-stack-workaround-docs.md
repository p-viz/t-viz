# Plan 016: Document the 4 MB stack workaround

## Status

- **Priority**: P1
- **Effort**: XS
- **Risk**: LOW
- **Depends on**: none
- **Category**: dx
- **Finding**: #25

## Why this matters

`src/main.rs:36-40` spawns the visualizer thread with a 4 MB stack:
```rust
std::thread::Builder::new()
    .stack_size(4 * 1024 * 1024)
    .spawn(move || { ... })
```

Without this, the default 2 MB stack overflows during shader compilation
(the MilkDrop math engine and GLSL transpiler use deep recursive calls).
A future contributor who moves the `spawn` or removes the `stack_size` will
hit "stack overflow in spawn point" with no indication why.

The workaround is invisible — no comment in the code, no mention in AGENTS.md.

## Scope

**In scope**:
- `src/main.rs` — add a comment explaining the stack size
- `AGENTS.md` — add a note in the Platform Requirements or Architecture section

**Out of scope**:
- Changing the stack size value
- Making the stack size configurable via CLI

## Steps

### Step 1: Add comment in main.rs

Above the `std::thread::Builder::new()` line, add:

```rust
// 4 MB stack: the MilkDrop math engine and GLSL transpiler use deep
// recursion that overflows the default 2 MB thread stack during
// shader compilation. Do not remove or reduce without testing with
// a full MilkDrop preset load.
```

### Step 2: Add note in AGENTS.md

In the `## Architecture` or `## Platform Requirements` section, add a bullet:

```
- **Thread stack size:** The visualizer thread uses a 4 MB stack
  (`src/main.rs:36`) to avoid stack overflow during shader compilation.
  The default 2 MB is insufficient for MilkDrop math engine recursion.
```

### Step 3: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass
- Grep confirms the comment exists:
  `Select-String -Path src/main.rs -Pattern "4 MB stack"` → 1 match

## Done criteria

- Comment exists in main.rs explaining the 4 MB stack
- Note exists in AGENTS.md
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated
