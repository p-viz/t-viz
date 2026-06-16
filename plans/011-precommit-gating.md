# Plan 011: Add pre-commit gating for fmt/clippy

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- .pre-commit-config.yaml verify.sh`
> If either file already exists, verify you're not duplicating effort; on a
> match, treat as a STOP condition (they may have been added by another plan).

## Status

- **Priority**: P3
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: dx
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

There is no local gating for `cargo fmt` or `cargo clippy`. The CI runs these checks, but a developer won't know about formatting or lint failures until they push. Adding a pre-commit hook (via `pre-commit` framework) or a simple `verify.sh` script gives developers the fastest possible feedback loop.

## Current state

No `.pre-commit-config.yaml`, no `Makefile`, no `justfile`, no shell scripts in the repo root. CI (`.github/workflows/ci.yml`) runs `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` but only on push.

## Commands you will need

| Purpose       | Command                     | Expected on success |
|---------------|-----------------------------|---------------------|
| Check fmt     | `cargo fmt --all -- --check` | exit 0              |
| Check clippy  | `cargo clippy --all-targets -- -D warnings` | exit 0 |
| Pre-commit    | `pre-commit run --all-files` (if installed) | exit 0 |

## Scope

**In scope**:
- `.pre-commit-config.yaml` — create with fmt and clippy hooks
- OR a simple `verify.sh` script (if pre-commit framework is too heavy for this repo)

**Out of scope**:
- Adding GitHub Actions CI changes (the CI is fine as-is)
- Adding `rustfmt.toml` or `clippy.toml` (not needed — defaults work)

## Git workflow

- Branch: `advisor/011-precommit-gating`
- Commit message style: `dx: add pre-commit config for fmt and clippy`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Choose approach — `pre-commit` framework or shell script

**Option A (recommended)**: Create `.pre-commit-config.yaml`:

```yaml
repos:
  - repo: https://github.com/pre-commit/pre-commit-hooks
    rev: v4.6.0
    hooks:
      - id: trailing-whitespace
      - id: end-of-file-fixer
  - repo: https://github.com/doublify/pre-commit-rust
    rev: v1.0
    hooks:
      - id: fmt
      - id: clippy
        args: ["--all-targets", "--", "-D", "warnings"]
```

**Option B**: Create `verify.sh` at repo root:

```bash
#!/usr/bin/env bash
set -euo pipefail
echo "Running cargo fmt..."
cargo fmt --all -- --check
echo "Running cargo clippy..."
cargo clippy --all-targets -- -D warnings
echo "Running cargo test..."
cargo test
echo "All checks passed."
```

Make it executable: `chmod +x verify.sh`

**Verify**: The chosen file exists at the repo root.

### Step 2: Document in README

Add a short "Development" section to `README.md` after the CLI Reference table mentioning the development workflow:
```
## Development

Run `./verify.sh` (or `pre-commit run --all-files`) before pushing to run fmt, clippy, and tests locally.
```

Alternatively, this can be a separate commit with message `docs: add development section to README`.

**Verify**: `grep -i "Development\|verify\|pre-commit" README.md` shows the new section.

### Step 3: Test

Run the verification to confirm it works:

```
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All should pass.

## Test plan

No new tests — this is tooling configuration. Run the verify commands to confirm they work.

## Done criteria

- [ ] `.pre-commit-config.yaml` OR `verify.sh` exists at repo root
- [ ] `cargo fmt --all -- --check` exits 0
- [ ] `cargo clippy --all-targets -- -D warnings` exits 0
- [ ] `cargo test` exits 0
- [ ] No source files are modified (`git status` should show only the new config file and README)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The chosen approach (`pre-commit` or `verify.sh`) is not appropriate for this repo based on its conventions
- Any verification command fails (means pre-existing lint or test failures — those should be fixed separately)

## Maintenance notes

If the CI workflow gains new checks (e.g., `cargo audit`), the local gating script should mirror them. If using `pre-commit`, developers need to run `pre-commit install` after cloning — document this in the setup instructions.