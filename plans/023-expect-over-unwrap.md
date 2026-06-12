# Plan 023: Replace `.as_ref().unwrap()` with `expect()` on init-only fields

## Status

- **Priority**: P1
- **Effort**: M
- **Risk**: LOW
- **Depends on**: 021
- **Category**: debt
- **Finding**: #29

## Why this matters

48 `.as_ref().unwrap()` calls across the effect files. These are on
GPU-resource fields guaranteed to be `Some` after `init()`. If `init()`
is ever skipped, the panic message is just "called `Option::unwrap()` on
a `None` value" — no indication of what went wrong.

Full typestate would eliminate the `Option` entirely but requires changing
the `VisualEffect` trait signature and all implementors. The pragmatic
improvement: replace `.unwrap()` with `.expect("descriptive message")`.

This gives:
- Better panic messages when something does go wrong
- Self-documenting code (the expect message explains the invariant)
- Compiler-enforced documentation of the init contract

## Scope

**In scope**:
- `src/vis/wgsl_effect.rs` — 15 unwrap sites
- `src/vis/milkdrop_effect.rs` — 14 unwrap sites
- `src/vis/dynamic_effect.rs` — 4 unwrap sites
- `src/vis/isf_effect.rs` — 4 unwrap sites
- `src/vis/shadertoy_effect.rs` — 4 unwrap sites

**Out of scope**:
- `src/shaders/milkdrop.rs` and `src/shaders/loader.rs` — different pattern (function-argument optionality)
- `src/audio/mod.rs` — different pattern
- Actual typestate refactor (future plan)

## Steps

### Step 1: Replace unwraps in each effect file

For each `.as_ref().unwrap()` call, replace with:
```rust
.as_ref().expect("field initialized in init()")
```

Use the field name in the message for clarity:
```rust
self.bind_group_layout.as_ref().expect("bind_group_layout set in init()")
```

### Step 2: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass

## Done criteria

- Zero `.unwrap()` calls in the 5 effect files
- All replaced with `.expect("descriptive message")`
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated
