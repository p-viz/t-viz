# Plan 001: Remove stale `build.rs` reference from DEVELOPMENT.md

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- docs/DEVELOPMENT.md`
> If `docs/DEVELOPMENT.md` changed since this plan was written, compare the
> "Current state" excerpt against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: docs
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`docs/DEVELOPMENT.md:16` lists `build.rs` in the project structure tree, but no `build.rs` exists at the project root. Anyone reading the doc to understand the project structure is misled. This erodes trust in the document's accuracy for the rest of the structure diagram.

## Current state

File: `docs/DEVELOPMENT.md`, line 16:

```
├── build.rs                # Preset directory copy during build
```

The file does not exist — `ls build.rs` returns nothing.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `docs/DEVELOPMENT.md` — single line deletion

**Out of scope**:
- Any other content in DEVELOPMENT.md
- Checking whether a `build.rs` SHOULD exist

## Git workflow

- Branch: `advisor/001-stale-buildrs-doc`
- Commit message style: `docs: remove stale build.rs reference from DEVELOPMENT.md`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Remove the `build.rs` line

In `docs/DEVELOPMENT.md`, delete the line containing `├── build.rs                # Preset directory copy during build`.

**Verify**: `grep "build.rs" docs/DEVELOPMENT.md` → no output

### Step 2: Confirm the file still makes sense

Read lines 13–39 of `docs/DEVELOPMENT.md` and visually confirm the remaining project tree entries line up.

**Verify**: `grep "├──" docs/DEVELOPMENT.md | wc -l` → 10 (one fewer than before, no gaps)

## Test plan

No new tests — documentation only.

## Done criteria

- [ ] `grep "build.rs" docs/DEVELOPMENT.md` returns no matches
- [ ] `cargo check` exits 0 (ensures no accidental Cargo.toml edits)
- [ ] No files outside `docs/DEVELOPMENT.md` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The line at `docs/DEVELOPMENT.md:16` does not match the excerpt above (the doc has shifted since this plan was written).
- `cargo check` fails (indicates an accidental edit beyond the scope).

## Maintenance notes

If a `build.rs` is added later, the DEVELOPMENT.md tree should be updated to match at that time. No reviewer scrutiny needed for this change.