# Plan 002: Remove unused `half` crate from Cargo.toml

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- Cargo.toml`
> If `Cargo.toml` changed since this plan was written, verify line 27 still
> reads `half = "2"` before proceeding; on a mismatch, treat it as a STOP
> condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: deps
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`half = "2"` is declared as a direct dependency in `Cargo.toml:27` but is never imported anywhere in source code (`use half` or `half::` appears zero times). The f16 conversion that would use `half` is hand-rolled in `src/renderer/texture.rs:72-85`. The crate is already pulled in transitively by `naga`, so removing the direct declaration does not remove it from the tree. Unnecessary direct dependencies inflate the dependency surface and create a maintenance obligation (Dependabot/Renovate will flag updates for it).

## Current state

`Cargo.toml:27`:
```
half = "2"
```

No `use half` or `half::` appears in any `src/**/*.rs` file.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `Cargo.toml` — delete line containing `half = "2"`

**Out of scope**:
- Removing the hand-rolled `f32_to_f16_bits()` function in `src/renderer/texture.rs`
- Adding `half` as a transitive dep explicit

## Git workflow

- Branch: `advisor/002-remove-unused-half-crate`
- Commit message style: `chore: remove unused half crate from Cargo.toml`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Remove the `half` dependency line

In `Cargo.toml`, delete the line `half = "2"`.

**Verify**: `grep 'half' Cargo.toml` → no output (half will still appear in `Cargo.lock` via naga's transitive dep, but not in `Cargo.toml`)

### Step 2: Update Cargo.lock

Run `cargo check` — Cargo will regenerate the lockfile, removing the now-unnecessary direct-resolution entry for `half`.

**Verify**: `cargo check` → `Compiling t-viz v0.0.85 ... Finished \`dev\` profile` (exit 0)

## Test plan

No new tests — dependency removal only. Run `cargo test` to confirm no breakage:
```
cargo test
```
→ All tests pass.

## Done criteria

- [ ] `grep "^half " Cargo.toml` returns no matches
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `Cargo.toml` and `Cargo.lock` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- `Cargo.toml:27` does not contain `half = "2"` (the file has drifted)
- `cargo check` fails after the removal

## Maintenance notes

If the hand-rolled `f32_to_f16_bits()` in `texture.rs` is ever replaced by the `half` crate, the dependency should be re-added explicitly. No reviewer scrutiny needed for this removal.