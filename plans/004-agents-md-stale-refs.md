# Plan 004: Remove stale references in AGENTS.md (`build.rs`, `settings.rs`, 1084-line `main.rs`)

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- AGENTS.md src/main.rs`
> If either file changed since this plan was written, compare the "Current
> state" excerpts against the live code before proceeding; on a mismatch,
> treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: docs
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`AGENTS.md` (project memory, read first by agents and contributors per the
GSD workflow) is factually stale in three places:

1. **Line 99** claims `build.rs:1-47 — copies presets directory`. Commit
   `86b7f96` removed `build.rs` ("Tidy-Up: Removed build.rs for preset
   copy, unneeded and inflated build logs").
2. **Line 118** claims `src/config/settings.rs` exists as a 1-liner
   location. No such file exists (verified via `glob "src/**/settings*"`
   → no results); the real `src/config/mod.rs` is 5 lines and re-exports
   `Cli` only.
3. **Lines 118, 311** claim `src/main.rs` is 1084 lines with a monolithic
   main loop. `src/main.rs` is 57 lines and delegates to
   `VisualizerApp::new(cli).run()`. The main loop was refactored into
   `src/engine/app.rs:run_loop` + `src/engine/frame.rs:process_frame`
   (commits `05e63e8 017: Extract frame processing from monolithic app.rs
   into focused modules` and `19e7bf5 016`).

A contributor following the doc will hunt for a non-existent file or
plan a "monolithic main" refactor that's already done.

## Current state

`AGENTS.md:99` (in the configuration table footnotes):
```
- `build.rs:1-47` — copies presets directory (`.wgsl`, `.glsl`, `.fs`, `.milk`, `.json` files) to output directory during build
```

`AGENTS.md:116-119` (Code Style):
```
- No `rustfmt.toml` or `clippy.toml` found — standard `rustfmt` defaults assumed.
- No linting configuration detected (no `.cargo/config.toml` override).
- Functions range from 1-liners (`src/config/settings.rs`) to very large (`src/main.rs` at 1084 lines, `src/shaders/transpile.rs` at 792 lines, `src/shaders/math_engine.rs` at 1702 lines).
- Large monolithic functions are present in `src/main.rs` (e.g., the main loop and preset loading logic is a single continuous block within `catch_unwind`).
```

`AGENTS.md:309-313` (Anti-Patterns):
```
### Main loop is monolithic
- **What happens:** `src/main.rs` is 1084 lines with the main loop containing keyboard handling, audio processing, FFT analysis, feature extraction, GPU rendering, and terminal output all inline.
- **Why it's wrong:** Hard to test, hard to modify individual concerns without risk of breaking others.
- **Do this instead:** Extract frame processing into a separate `App::run_frame()` or similar orchestrator in a dedicated module.
```

`AGENTS.md:318-321` (the third anti-pattern, also stale):
```
### Config layer underutilized
- **What happens:** `Settings` in `src/config/settings.rs` exists with default values but is never imported or used by the rest of the codebase. Configuration is done entirely via CLI args and inline constants.
- **Why it's wrong:** Dead code that adds maintenance burden and confusion.
- **Do this instead:** Either remove the config module or integrate it into the initialization path.
```

Real file lengths (verified by `find /c /v "" <file>`):
- `src/main.rs` — 57 lines
- `src/shaders/transpile.rs` — 1127 lines
- `src/shaders/math_engine.rs` — 1190 lines
- `src/engine/app.rs` — 678 lines
- `src/engine/frame.rs` — 556 lines
- `src/config/mod.rs` — 5 lines (re-exports `Cli` and `MILKDROP_DEFAULTS`)

`src/main.rs:36-40` shows the new structure:
```rust
    let handle = std::thread::Builder::new()
        .name("visualizer-main".to_string())
        .stack_size(4 * 1024 * 1024)
        .spawn(move || {
            match t_viz::engine::VisualizerApp::new(cli) {
                Ok(mut app) => {
                    app.run();
                }
                ...
            }
        })
        .expect("Failed to spawn visualizer thread");
```

The "Config layer underutilized" anti-pattern is also wrong on its
substance: `MILKDROP_DEFAULTS` in `src/config/defaults.rs` is used by
56 call sites across the vis/shaders modules (verified via grep).

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Read      | `type AGENTS.md`         | (read-only)         |
| List      | `dir src /b /a`          | no `build.rs`       |
| List      | `dir src\config /b /a`   | no `settings.rs`    |
| Linecount | `find /c /v "" < src\main.rs` | 57                |

(No compile/test gate — docs only.)

## Scope

**In scope** (the only files you should modify):
- `AGENTS.md` — four edits: line 99 footnote; line 118 line-count note;
  line 119 monolithic-functions bullet; lines 309-313 anti-pattern
  block; lines 318-321 "Config layer underutilized" anti-pattern.

**Out of scope**:
- `docs/DEVELOPMENT.md:16` also references the removed `build.rs` —
  that's a separate concern (smaller file, but the `build.rs` removal
  needs to be documented there too). The executor may add a brief
  follow-up to `plans/README.md` as "STALE-DOC-DEVELOPMENT-MD" if it
  notices the same bug, but should not edit it under this plan.
- `README.md` — does not reference `build.rs`; no change needed.
- `src/config/*` — do not touch; the anti-pattern is being removed,
  not the files.

## Git workflow

- Branch: `advisor/004-agents-md-stale-refs`
- One commit: `docs(agents): remove stale build.rs/settings.rs/main-1084 references`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Remove the `build.rs` footnote

Delete `AGENTS.md:99` in its entirety. The bullet list immediately above
(the env-var bullets at lines 97-98) stays; the build-script bullet
goes.

After deletion, the area looks like:

```
- `RUST_LOG` — controls tracing log level (e.g., `RUST_LOG=info`)
- `COLORTERM` / `TERM` — auto-detect terminal capabilities (true color, unicode, braille)
- No `tsconfig.json`, no JS/TS build chain
- No linter/formatter config files detected (no `.rustfmt.toml`, no `clippy.toml`, no `.eslintrc`, no `biome.json`)
```

**Verify**: `grep -n "build.rs" AGENTS.md` returns no matches.

### Step 2: Fix the Code Style line-count bullet

Replace `AGENTS.md:118`:
```
- Functions range from 1-liners (`src/config/settings.rs`) to very large (`src/main.rs` at 1084 lines, `src/shaders/transpile.rs` at 792 lines, `src/shaders/math_engine.rs` at 1702 lines).
```

with (using real line counts):
```
- Functions range from 1-liners (`src/config/mod.rs` re-exports) to very large (`src/shaders/milkdrop.rs` at ~2010 lines, `src/shaders/math_engine.rs` at ~1190 lines, `src/shaders/transpile.rs` at ~1127 lines).
```

**Verify**: `grep -n "1084\|1702\|792\|settings.rs" AGENTS.md` returns no matches.

### Step 3: Strike the stale "monolithic main loop" bullets

Delete `AGENTS.md:119` in its entirety:
```
- Large monolithic functions are present in `src/main.rs` (e.g., the main loop and preset loading logic is a single continuous block within `catch_unwind`).
```

The doc comment at `src/main.rs:7-9` is also misleading (it claims
orchestration happens in `main()`) but that's a code comment, out of
scope. Note it as a follow-up if you wish.

**Verify**: `grep -n "single continuous block" AGENTS.md` returns no matches.

### Step 4: Remove the two anti-pattern entries

Delete `AGENTS.md:309-313` (the "Main loop is monolithic" section
header + 3 bullets).

Delete `AGENTS.md:318-321` (the "Config layer underutilized" section
header + 3 bullets).

After deletion, the "Anti-Patterns" section retains only "Engine wraps
AudioEngine with thin delegation" (lines 314-317 in the current file,
becoming the only entry under the heading). The heading
`## Anti-Patterns` stays.

Optional: add a parenthetical next to the surviving entry noting its
status, e.g. `### Engine wraps AudioEngine with thin delegation (open)`.
This makes the section's housekeeping status visible at a glance. If
added, do it as a single-line edit.

**Verify**:
- `grep -n "Main loop is monolithic\|monolithic main\|Config layer underutilized\|settings.rs" AGENTS.md` returns no matches.
- `grep -n "Engine wraps AudioEngine" AGENTS.md` returns 1 match (the
  surviving entry).

### Step 5: Update the top-of-file Project Constraints block

`AGENTS.md:13` says `**GPU**: wgpu 22 (pinned)`. This is current and
correct — leave it.

`AGENTS.md:8` (Core Value) and surrounding text are accurate — leave
them.

(No change to the project-start or stack-start blocks.)

## Test plan

No code-test changes. Reviewer should be able to read `AGENTS.md` and
confirm:
- No reference to a removed `build.rs`
- No reference to a non-existent `src/config/settings.rs`
- `src/main.rs` is described as a small bootstrapper, not 1084 lines
- Only the "Engine wraps AudioEngine" anti-pattern remains under the
  "Anti-Patterns" heading (or that entry is explicitly marked open)

## Done criteria

- [ ] `grep -n "build.rs" AGENTS.md` returns no matches
- [ ] `grep -n "settings.rs" AGENTS.md` returns no matches
- [ ] `grep -n "1084" AGENTS.md` returns no matches
- [ ] `grep -n "Main loop is monolithic" AGENTS.md` returns no matches
- [ ] `grep -n "Config layer underutilized" AGENTS.md` returns no matches
- [ ] The "Engine wraps AudioEngine" anti-pattern entry survives
- [ ] `git status` shows only `AGENTS.md` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The excerpts in "Current state" don't match the live file (treat as
  drift; do not attempt to reconcile by hand).
- A new anti-pattern has been added to the section since this plan was
  written (preserve it; only delete the two specific stale ones).
- The 4MB-stack workaround at `src/main.rs:36-40` is also missing from
  AGENTS.md (note it as a follow-up; do not fix it under this plan —
  that's plan 010's territory).

## Maintenance notes

- `AGENTS.md` is a GSD-generated file (note the `<!-- GSD:project-start
  source:PROJECT.md -->` HTML comment at line 1). It is auto-regenerated
  from the project's `.planning/` source files. If a "GSD refresh" is
  run, this plan's edits will be overwritten. The right long-term fix
  is to update the source markdown in `.planning/` (out of scope for
  this plan — flag it as a follow-up so a future maintainer knows).
- The surviving "Engine wraps AudioEngine" anti-pattern is also
  scheduled for removal in plan 011 of this audit. After that plan
  lands, the "Anti-Patterns" section will be empty. The maintainer
  may want to either delete the section heading or convert it to a
  "Resolved" history.
