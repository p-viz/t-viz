# Plan 003: Remove stale `naga-ir` feature flag from Cargo.toml

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- Cargo.toml`
> If `Cargo.toml` changed since this plan was written, verify line 20 still
> contains `"naga-ir"` before proceeding; on a mismatch, treat it as a STOP
> condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: deps
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`Cargo.toml:20` lists `"naga-ir"` as a feature for `wgpu = "29"`. The string `naga-ir` appears zero times in `Cargo.lock`, meaning this feature flag is silently ignored by Cargo (Cargo discards unknown feature flags in dependency specs). The build works today without it, but the manifest is misleading about what features are actually enabled and could become a hard error if wgpu ever adds a validation step.

## Current state

`Cargo.toml:20`:
```toml
wgpu = { version = "29", default-features = false, features = ["vulkan", "dx12", "metal", "wgsl", "naga-ir"] }
```

`grep "naga-ir" Cargo.lock` returns zero matches.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `Cargo.toml` — remove `"naga-ir"` from the wgpu features list

**Out of scope**:
- Any other feature flag for wgpu
- Changing the wgpu version

## Git workflow

- Branch: `advisor/003-remove-stale-naga-ir-feature`
- Commit message style: `chore: remove stale naga-ir feature flag from wgpu dep`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Remove `"naga-ir"` from the wgpu features array

In `Cargo.toml`, change:
```toml
wgpu = { version = "29", default-features = false, features = ["vulkan", "dx12", "metal", "wgsl", "naga-ir"] }
```
to:
```toml
wgpu = { version = "29", default-features = false, features = ["vulkan", "dx12", "metal", "wgsl"] }
```

**Verify**: `grep "naga-ir" Cargo.toml` → no output

### Step 2: Verify the build

Run `cargo check` — should compile clean.

**Verify**: `cargo check` → exit 0

## Test plan

Run `cargo test` to confirm no regression:
```
cargo test
```
→ All tests pass.

## Done criteria

- [ ] `grep "naga-ir" Cargo.toml` returns no matches
- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] No files outside `Cargo.toml` and `Cargo.lock` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- Line 20 of `Cargo.toml` does not match the excerpt above
- `cargo check` fails after removal

## Maintenance notes

If wgpu is upgraded past v29, the feature set should be reviewed against the new version's manifest. No reviewer scrutiny needed for this removal.