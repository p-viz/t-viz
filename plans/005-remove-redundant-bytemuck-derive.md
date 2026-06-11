# Plan 005: Remove redundant `bytemuck_derive` dependency

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 3807558..HEAD -- Cargo.toml`
> If `Cargo.toml` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: dependencies
- **Planned at**: commit `3807558`, 2026-06-11

## Why this matters

`Cargo.toml` lists both `bytemuck` (with `features = ["derive"]`) and `bytemuck_derive` as explicit dependencies. The `derive` feature on `bytemuck` already re-exports `bytemuck_derive` — no code in the project imports from `bytemuck_derive` directly. The explicit `bytemuck_derive = "1.8"` line is redundant and creates a version maintenance burden: both versions must be kept in sync. Removing it eliminates one line from the dependency list and lets Cargo manage the derive crate automatically.

## Current state

`Cargo.toml:23-24`:

```toml
bytemuck = { version = "1.19", features = ["derive"] }
bytemuck_derive = "1.8"
```

No source file imports from `bytemuck_derive` directly — confirmed via `grep -r "use bytemuck_derive" src/` (zero matches). All derive macros (`#[derive(Pod, Zeroable)]`) come through `bytemuck::*` re-exports.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all 125 pass        |

## Scope

**In scope**:
- `Cargo.toml` — remove the `bytemuck_derive` line.

**Out of scope**:
- Any source code files.
- Any other dependency changes.
- `Cargo.lock` will be updated automatically by `cargo update` or `cargo generate-lockfile` — that's expected and correct.

## Steps

### Step 1: Remove `bytemuck_derive` from Cargo.toml

Delete line 24 (`bytemuck_derive = "1.8"`) from `Cargo.toml`.

**Verify**: `cargo check` exits 0.

### Step 2: Run the test suite

**Verify**: `cargo test` exits 0 with 125 tests passed.

## Test plan

No new tests needed. The existing test suite plus `cargo check` are sufficient — if anything depended on `bytemuck_derive` directly, the build would fail.

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0 with 125 tests passed
- [ ] `grep -n "bytemuck_derive" Cargo.toml` returns zero matches
- [ ] No source files outside `Cargo.toml` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- Any source file imports `use bytemuck_derive` — the removal would break the build.
- `cargo test` reports fewer passing tests after the change.
- Any file outside `Cargo.toml` is modified (except `Cargo.lock` which Cargo may update).

## Maintenance notes

- If a future change needs derive macros from `bytemuck_derive` that aren't re-exported from `bytemuck`, add the dependency back at that point. The `bytemuck` crate's `derive` feature has been stable across all 1.x versions.