# Plan 009: Initialize `EngineState::total_presets` to `0`, not `3`

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/engine/state.rs`
> If `src/engine/state.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: tech-debt
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`EngineState::new()` at `src/engine/state.rs:105-138` initializes
`total_presets: 3` with the comment `// 3 visual presets`. The comment
describes a state that no longer exists: there are now 2 builtins
(Equaliser Bars and Spectrogram, registered at `src/engine/app.rs:223-226`),
and the actual count is immediately overwritten by
`state.total_presets = gpu_renderer.effect_count();` at
`src/engine/app.rs:334` (and re-synced in `frame.rs:116`).

The default of `3` is misleading and a maintenance trap:
- A test that constructs an `EngineState::new()` and reads
  `total_presets` before the registry wires up sees a stale value of
  3 that doesn't match any real count.
- A future reader sees the literal `3` and assumes it carries meaning
  (e.g. "this app has 3 built-in presets") when it does not.

`cycle_preset` at `src/engine/state.rs:163-168` already guards against
`total_presets == 0`:

```rust
163:    pub fn cycle_preset(&mut self) {
164:        if self.total_presets > 0 {
165:            self.current_preset = (self.current_preset + 1) % self.total_presets;
166:        }
167:        // If total_presets == 0, silently no-op (avoids panic from modulo by zero)
168:    }
```

So `0` is already a valid initial value — the change is safe.

## Current state

`src/engine/state.rs:105-138` (excerpt of the constructor):

```rust
105:    pub fn new() -> Self {
106:        Self {
107:            app_state: AppState::Loading,
108:            current_file: None,
109:            current_preset: 0,
110:            total_presets: 3, // 3 visual presets
111:            elapsed: Duration::ZERO,
...
137:        }
138:    }
```

`EngineState::Default` at `src/engine/state.rs:411-426` delegates to
`new()` — no separate logic to update.

The two overwrite sites that need no change:
- `src/engine/app.rs:334` — `state.total_presets = gpu_renderer.effect_count();`
- `src/engine/frame.rs:116` — same assignment inside `sync_effects_state`.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass (incl. `engine::state::tests::test_previous_track_navigation` at `src/engine/state.rs:432-470`) |

## Scope

**In scope** (the only files you should modify):
- `src/engine/state.rs:110` — change `3` to `0`, drop the stale
  comment.

**Out of scope** (do NOT touch):
- `cycle_preset` (line 163-168) — already handles `0` correctly.
- The overwrite sites in `app.rs:334` and `frame.rs:116` — they
  remain the source of truth.
- The doctest at `src/engine/state.rs:417-422` (in `Default` impl) —
  it doesn't assert on `total_presets`; no change needed.

## Git workflow

- Branch: `advisor/009-total-presets-zero-default`
- One commit: `chore(state): default total_presets to 0, not 3`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Change the default

Edit `src/engine/state.rs:110`:

```rust
            total_presets: 3, // 3 visual presets
```

becomes:

```rust
            total_presets: 0,
```

No replacement comment — the field is now self-evidently zero until
the registry assigns the real count.

**Verify**: `cargo check` → exit 0.

### Step 2: Confirm `cycle_preset` and the overwrite sites still work

`src/engine/state.rs:163-168` already guards on `total_presets > 0`
and silently no-ops for `0`. The existing test
`test_previous_track_navigation` at `state.rs:432-470` doesn't touch
`total_presets`, so it must still pass.

The overwrite sites at `app.rs:334` and `frame.rs:116` set the field
unconditionally. The `0` is transient — by the time the main loop
runs, the registry has assigned the real count.

**Verify**: `cargo test --lib engine::state` → all pass.

### Step 3: Full test run

**Verify**: `cargo test --lib` → all 136+ tests pass.

## Test plan

No new tests. The change is a value-initialization tweak with
no semantic effect on the running app (the field is always
overwritten before it's used).

Optional follow-up (do not include in this plan): add a
characterization test that constructs `EngineState::default()` and
asserts `total_presets == 0`. This locks the invariant and prevents
regression if someone re-introduces a magic number. Punt to a
follow-up because the existing test coverage at
`src/engine/state.rs:432-470` already exercises the constructor.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; all tests pass
- [ ] `grep -n "total_presets: 3" src/engine/state.rs` returns no matches
- [ ] `grep -n "total_presets: 0" src/engine/state.rs` returns 1 match
  (in the `new()` constructor)
- [ ] `git status` shows only `src/engine/state.rs` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- A new caller in the last few commits now relies on
  `total_presets == 3` as a sentinel (extremely unlikely — the
  field is overwritten at startup). If found, the caller is the
  bug; STOP and report.
- The `Default` impl at `src/engine/state.rs:411-426` was changed
  to override `total_presets` (it currently delegates to `new()`
  with no override, so this should not happen).

## Maintenance notes

- If a future feature needs `total_presets` to reflect a real
  count before the registry wires up (e.g. for a unit test that
  exercises `cycle_preset` without spinning up the full app), the
  right pattern is to add a constructor `EngineState::with_preset_count(n)`
  rather than reintroduce a magic-number default.
- The `// 3 visual presets` comment deletion is intentional. The
  field's meaning is "total count, set by the registry"; a future
  reader who wants to know the built-in count should look at
  `src/engine/app.rs:223-226` (where they're registered) — which
  is the actual source of truth.
- The `app_state: AppState::Loading` default at line 107 is the
  correct startup state. Leave it.
