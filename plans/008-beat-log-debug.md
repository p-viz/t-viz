# Plan 008: Demote per-beat `tracing::info!` to `debug!`

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/engine/frame.rs`
> If `src/engine/frame.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: XS
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`src/engine/frame.rs:439-441` emits a `tracing::info!` event for every
detected beat. The `BeatDetector::detect` at `src/fft/features.rs:210-259`
enforces a 15-frame minimum interval (`min_beat_interval = 15`, line
198), which at 60 FPS caps the rate at 4 beats/s — but a typical 120 BPM
track sits at 2 beats/s sustained. Every event goes through the
`tracing-subscriber` formatter and the env-filter pipeline. With
`RUST_LOG=info` (the project default per `src/main.rs:18-21`), every
beat floods stderr, drowning the actual state transitions a user is
interested in (preset switches, audio errors, init milestones). The
fix is a one-line demotion to `debug!`, which is suppressed at the
default log level.

## Current state

`src/engine/frame.rs:436-441`:

```rust
        let is_beat = self.beat_detector.detect(&features);
        features = features.with_beat(is_beat);

        if is_beat {
            tracing::info!("Beat detected!");
        }
```

(The `features = features.with_beat(is_beat)` line will be replaced
with `features.set_beat(is_beat)` by plan 005. If plan 005 lands
first, adjust this plan's diff accordingly — the `tracing::info!` is
the only line this plan touches.)

`BeatDetector::min_beat_interval` at `src/fft/features.rs:198`:
```rust
        min_beat_interval: 15, // ~250ms at 60fps
```

## Commands you will needed

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass |

## Scope

**In scope** (the only files you should modify):
- `src/engine/frame.rs:441` — change `tracing::info!` to
  `tracing::debug!`.

**Out of scope**:
- `BeatDetector` tuning (`min_beat_interval` etc.) — out of scope;
  the rate itself is a separate product question.
- Adding a beat counter / aggregated beat log — that's a feature,
  not a fix; punt to a follow-up.
- Other `tracing::info!` calls in `frame.rs` (e.g. preset cycle
  info, audio errors) — those are state transitions and should
  stay at `info!`.

## Git workflow

- Branch: `advisor/008-beat-log-debug`
- One commit: `chore(frame): demote per-beat log to debug`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Demote the log level

Replace `src/engine/frame.rs:441`:
```rust
            tracing::info!("Beat detected!");
```
with:
```rust
            tracing::debug!("Beat detected!");
```

That's the entire change.

**Verify**: `cargo check` → exit 0.

### Step 2: Confirm the test suite still passes

`tracing::debug!` is suppressed by the default `RUST_LOG=info` env
filter (which is what the tests use — see `src/main.rs:18-21` for
the init code; tests don't override the env, so the default applies
or the test subscriber sees nothing depending on whether the
subscriber is installed in the test process). Either way, the
`tracing::debug!` change is a no-op for the test suite.

**Verify**: `cargo test --lib` → all 136+ tests pass.

### Step 3: Manual smoke check (optional)

If you want to confirm the log actually appears at `RUST_LOG=debug`,
you can do `RUST_LOG=debug cargo run --release` briefly and listen
for the beat events. Optional — the executor does not need to
do this.

## Test plan

No new tests. The change is observability-only and has no
semantic effect on the program.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; all tests pass
- [ ] `grep -n "Beat detected" src/engine/frame.rs` returns a match
  on the `tracing::debug!` line (and no `tracing::info!` line for
  the same message)
- [ ] `git status` shows only `src/engine/frame.rs` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- A reviewer objects to `debug!` and prefers a counter or rate-limited
  info log — note the disagreement in the executor report; do not
  implement the alternative without re-planning.

## Maintenance notes

- If a future `BeatStats` feature is added (e.g. a per-second beat
  count surfaced in the info bar), the right pattern is to update
  the counter at this site and emit a single `tracing::info!` per
  second. Don't move this back to per-beat info logging.
- The default `RUST_LOG=info` (set by `tracing_subscriber::EnvFilter::from_default_env()`
  at `src/main.rs:18-21`) means future contributors will need to set
  `RUST_LOG=debug` to see beats in development. That's intentional —
  beats are too frequent for info level.
