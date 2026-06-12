# Plan 010: Add CI workflow and tighten Rust lint configuration

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- Cargo.toml .github`
> If either changed since this plan was written, compare the "Current state"
> excerpts against the live code before proceeding; on a mismatch, treat it
> as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: dx
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

The repo has no CI, no `rustfmt.toml`, no `clippy.toml`, and no
`[lints]` table in `Cargo.toml`. Symptom: an unused-import warning
at `src/renderer/pipeline.rs:171` (visible by running
`cargo test --lib`) has been there for at least one commit and went
unnoticed. There are 4 `#[allow(clippy::too_many_arguments)]` sites
(`src/vis/dynamic_effect.rs:591`, `src/vis/bind_group.rs:9, 94`,
`src/vis/milkdrop_pipelines.rs:47`, `src/vis/milkdrop_effect.rs:54`)
that are invisible without `clippy::pedantic` in CI. A contributor
can't tell from a PR whether the test suite or the formatter will
object.

This plan adds the minimum useful guardrails:
1. A GitHub Actions workflow that runs `cargo fmt --check`,
   `cargo clippy --all-targets -- -D warnings`, and `cargo test` on
   push and PR.
2. A `[lints]` table in `Cargo.toml` that fails the build on
   `unused_imports` and `clippy::correctness` (the safety floor).
3. Fix the existing `src/renderer/pipeline.rs:171` unused-import so
   CI is green on first run.

It does **not** add a `clippy::pedantic` layer (that would touch
hundreds of lines) or a `rustfmt.toml` (style choice is out of scope
— `cargo fmt` without a config uses stable defaults, which the
codebase already appears to follow).

## Current state

`Cargo.toml:1-30` (full content):

```toml
1:  [package]
2:  name = "t-viz"
3:  version = "0.0.8"
4:  edition = "2024"
5:
6:  [dependencies]
7:  symphonia = { version = "0.6", features = ["mp3", "flac", "ogg", "wav", "isomp4", "aac"] }
8:  cpal = "0.16"
...
29: serde = { version = "1.0.228", features = ["derive"] }
30: evalexpr = "8.0"
```

(No `[lints]` section. No `[workspace.lints]` either.)

`src/renderer/pipeline.rs:169-173` (the test module — the unused
import is inside the test module):

```rust
169: #[cfg(test)]
170: mod tests {
171:     use super::*;
...
```

The `use super::*;` import is marked unused by the compiler
(current warning: `unused import: super::*`). The tests still pass
because the import isn't actually needed — the tests don't use any
parent-module items.

`cargo test --lib` output (from the recon phase):
```
warning: unused import: `super::*`
   --> src\renderer\pipeline.rs:171:9
    |
171 |     use super::*;
    |         ^^^^^^^^
    |
    = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default

warning: `t-viz` (lib test) generated 1 warning (run `cargo fix --lib -p t-viz --tests` to apply 1 suggestion)
     Finished `test` profile [unoptimized + debuginfo] target(s) in 0.29s
  Executable unittests src\lib.rs (target\debug\deps\t_viz-ef872bfe54fda18e.exe)
  Executable unittests src\main.rs (target\debug\deps\t_viz-a355bdae58216685.exe)

test result: ok. 136 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.88s
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass |
| Fmt check | `cargo fmt --check`      | exit 0 |
| Lint      | `cargo clippy --all-targets` | exit 0 (after lints are added) |

## Scope

**In scope** (the only files you should create or modify):
- `.github/workflows/ci.yml` (new file) — CI workflow
- `Cargo.toml` — add a `[lints]` table
- `src/renderer/pipeline.rs:171` — fix the unused import so CI is
  green on first run

**Out of scope** (do NOT touch, even though they look related):
- The 4 `#[allow(clippy::too_many_arguments)]` sites — out of scope;
  enabling `clippy::pedantic` is a much larger refactor.
- A `rustfmt.toml` — the codebase already uses stable `cargo fmt`
  defaults; adding a config would be a style change, not a
  guardrail.
- A pre-commit hook — CI is sufficient; local pre-commit is a
  different kind of guardrail.
- The `wgpu`/`naga` version pin comment in `Cargo.toml` — separate
  concern (plan 030 of the larger index).

## Git workflow

- Branch: `advisor/010-ci-and-lints`
- Three commits (one per step below) OR one squash commit; either is
  fine. Style: `chore(ci): ...`, `chore(cargo): add lints table`,
  `fix(renderer): drop unused super::* import in pipeline tests`.
- Do NOT push or open a PR unless the operator instructed it.
- **Do not** set up branch protection or required-status-checks as
  part of this plan — that's a GitHub-side setting the user must
  enable after merging.

## Steps

### Step 1: Fix the existing warning

Edit `src/renderer/pipeline.rs:171` to remove the unused
`use super::*;`. The full test module at lines 169-176 is:

```rust
169: #[cfg(test)]
170: mod tests {
171:     use super::*;
172:     use crate::renderer::pipeline;
173:
174:     #[test]
175:     fn test_pipeline_module_types_exist() {
176:         ...
177:     }
178: }
```

(Read the actual lines 169-178 to confirm; the test may use
`super::*` somewhere — if so, narrow the import to the specific
items used, e.g. `use super::{Foo, Bar};`.)

**Verify**: `cargo test --lib` → 0 warnings, all 136 tests pass.

### Step 2: Add the `[lints]` table to `Cargo.toml`

Append a new section at the end of `Cargo.toml` (after the existing
`[dependencies]` block at line 30):

```toml
[lints.rust]
unused_imports = "warn"
unused_must_use = "deny"

[lints.clippy]
correctness = "deny"
```

Notes:
- `unused_imports = "warn"` keeps the existing behaviour but allows
  the build to pass; this is the current default. We're being
  explicit.
- `unused_must_use = "deny"` is a safety floor: it forces callers to
  handle `Result`s and other must-use returns. This is already the
  default in Rust 2024, but being explicit lets future maintainers
  see the policy.
- `clippy::correctness = "deny"` is the safety floor for clippy —
  it catches real bugs (wrong API usage, data races, etc.) without
  style noise.

Do NOT add `clippy::pedantic` or `clippy::nursery` in this plan —
those would produce hundreds of warnings and need a separate cleanup
effort.

**Verify**: `cargo check` → exit 0; the lints are now in force.

### Step 3: Add the CI workflow

Create `.github/workflows/ci.yml` with the following content:

```yaml
name: CI

on:
  push:
    branches: [main, master, 'advisor/*']
  pull_request:
    branches: [main, master]

env:
  CARGO_TERM_COLOR: always
  RUSTFLAGS: -D warnings

jobs:
  test:
    name: test (${{ matrix.os }})
    runs-on: ${{ matrix.os }}
    strategy:
      fail-fast: false
      matrix:
        os: [ubuntu-latest, windows-latest]
    steps:
      - uses: actions/checkout@v4
      - name: Install Rust toolchain
        uses: dtolnay/rust-toolchain@stable
      - name: Cache cargo registry & target
        uses: Swatinem/rust-cache@v2
      - name: cargo fmt --check
        run: cargo fmt --all -- --check
      - name: cargo clippy
        run: cargo clippy --all-targets -- -D warnings
      - name: cargo test
        run: cargo test --lib
        env:
          RUSTFLAGS:
```

Notes on the workflow:
- `RUSTFLAGS: -D warnings` is the inline way to fail the build on
  any compiler warning. This is what `clippy -- -D warnings` does
  for clippy lints; applying the same to compiler warnings makes
  CI consistent.
- The `env` block is split: `RUSTFLAGS` is set globally for `cargo
  clippy` and `cargo fmt`; it's **unset** for `cargo test` because
  some tests legitimately need to compile with warnings (e.g., the
  audio callbacks have unused fields for documentation). If you
  prefer strictness, drop the empty-env override and let it apply
  to test builds too — but expect a small chance of breakage that
  this plan would need to follow up on. **Recommendation:** leave
  the empty-env override for `cargo test` to keep this plan small.
- `Swatinem/rust-cache@v2` caches the cargo registry and the
  `target/` dir, which cuts CI time from ~10 min (cold) to ~3 min
  (warm) on a single-PR basis.
- The matrix has ubuntu + windows. macOS is omitted because the
  project has no macOS-specific code paths and CI minutes are
  finite; add it later if a contributor reports a macOS-specific
  issue.

**Verify**: 
- `dir .github\workflows\ci.yml` → file exists.
- The YAML is well-formed (use a `python -c "import yaml; yaml.safe_load(open('.github/workflows/ci.yml'))"` check, or just
  trust your editor's YAML highlighting).

### Step 4: Local dry-run

Run the same commands the workflow runs, locally, to confirm the
green path:

```
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

**Verify**: all three exit 0.

(Note: `cargo fmt` may reformat the code on first run if the
codebase has drifted from stable defaults. If it does, this is
a *real* formatting issue the codebase has accumulated. In that
case, run `cargo fmt --all` once and commit the result as part of
step 4. The CI workflow's `cargo fmt --check` will then pass.)

## Test plan

No new Rust tests — the CI workflow is itself the test. The plan
verifies by running the three commands locally that the workflow
will run.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; 0 warnings; 136+ tests pass
- [ ] `cargo fmt --all -- --check` exits 0
- [ ] `cargo clippy --all-targets -- -D warnings` exits 0
- [ ] `dir .github\workflows\ci.yml` → file exists
- [ ] `grep -n "lints" Cargo.toml` returns at least 2 matches
  (`[lints.rust]` and `[lints.clippy]`)
- [ ] `git status` shows the three in-scope files (or four, if
  `cargo fmt` reformatted anything)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- `cargo fmt --check` reformats hundreds of lines (style drift is
  more severe than expected). In that case, run `cargo fmt --all`
  once, commit, and continue — but flag the volume in the executor
  report so the maintainer knows.
- `cargo clippy --all-targets -- -D warnings` produces warnings
  that aren't fixed by this plan. The `clippy::correctness` deny
  rule should be cheap; if `clippy::style` or other lints fire by
  default, the `Cargo.toml` change is broader than intended. STOP
  and report.
- The CI workflow file needs secrets or other GitHub-side config
  that you can't set from this plan. Note the gap; don't try to
  set it.

## Maintenance notes

- The CI workflow uses `dtolnay/rust-toolchain@stable`. If the
  project ever needs a pinned toolchain (e.g. for edition-2024
  features that change), switch to `rust-toolchain.toml` and pin
  the version there.
- The `RUSTFLAGS: -D warnings` global env is strict. If a future
  PR legitimately needs to suppress a warning (e.g., a documented
  unsafe block), the contributor can use `#[allow(...)]` on the
  specific item. Don't weaken the lint policy to accommodate
  individual warnings.
- The CI matrix doesn't include macOS. If a contributor files a
  macOS-specific bug, add `macos-latest` to the matrix in a
  follow-up. The risk of macOS breakage today is low (no macOS-only
  code paths in the wgpu 22 / cpal 0.16 stack).
- This plan does not enable `cargo audit`. Add it as a follow-up
  plan if dependency-vulnerability scanning is desired — it's a
  separate job, ~3 lines, and `cargo install cargo-audit` once per
  CI run.
