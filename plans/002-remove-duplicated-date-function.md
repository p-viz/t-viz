# Plan 002: Remove duplicated `unix_epoch_to_utc_date` from `main.rs`

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 0b881e8..HEAD -- src/main.rs src/engine/app.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: correctness
- **Planned at**: commit `0b881e8`, 2026-06-11

## Why this matters

The function `unix_epoch_to_utc_date` exists in two identical copies:
- `src/main.rs:12-27` (private, with `#[allow(dead_code)]`)
- `src/engine/app.rs:31-45` (private, used at line 953)

The `main.rs` copy is dead code — it's never called from `main()`. Its tests (at `main.rs:69-104`) assert against the dead copy, **not** the live copy in `app.rs`. This means the tests pass on dead code and provide false confidence: a regression in the live copy goes undetected. Any future fix must be applied twice. This duplicates maintenance burden and deceives test coverage reporting.

## Current state

**Dead copy in `src/main.rs:12-27`**:

```rust
#[allow(dead_code)]
fn unix_epoch_to_utc_date(secs: i64) -> (i64, u32, u32) {
    const SECS_PER_DAY: i64 = 86_400;
    let days = secs.div_euclid(SECS_PER_DAY);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}
```

**Tests on the dead copy in `src/main.rs:69-104`**:

```rust
#[cfg(test)]
mod tests {
    use super::unix_epoch_to_utc_date;

    #[test]
    fn test_unix_epoch_to_utc_date_epoch() {
        assert_eq!(unix_epoch_to_utc_date(0), (1970, 1, 1));
    }
    // ... 2 more test functions with 10+ assertions
}
```

**Live copy in `src/engine/app.rs:31-45`** (identical implementation, used at line 953):

```rust
fn unix_epoch_to_utc_date(secs: i64) -> (i64, u32, u32) {
    // ... identical body
}
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all pass            |

## Scope

**In scope**:
- `src/main.rs` — remove the dead function and its `#[cfg(test)]` module, plus the `#[allow(dead_code)]` attribute.
- `src/engine/app.rs` — make the function `pub(crate)` and optionally add a `#[cfg(test)]` module with the moved tests.

**Out of scope**:
- Any other files.
- Changing the function's implementation.
- Adding or removing any other tests.

## Steps

### Step 1: Make the live copy `pub(crate)` in `app.rs`

In `src/engine/app.rs:31`, change `fn unix_epoch_to_utc_date` to `pub(crate) fn unix_epoch_to_utc_date`.

**Verify**: `cargo check` exits 0.

### Step 2: Remove the dead copy and its tests from `main.rs`

Remove from `src/main.rs`:
- Lines 5-27: the function body including doc comment and `#[allow(dead_code)]`
- Lines 69-104: the entire `#[cfg(test)] mod tests { ... }` block

After this, the only code in `main.rs` should be the `use` imports (lines 1-3), the `fn main()` (lines 39-67), and the blank line at the end.

**Verify**: `cargo check` exits 0 (no dead code references).

### Step 3: Move the tests into `app.rs`

Add a `#[cfg(test)]` module at the bottom of `src/engine/app.rs` (before the final closing brace of the `impl VisualizerApp` block or at file end) containing the tests from `main.rs:69-104`. Use `use super::unix_epoch_to_utc_date;` to reference the now-`pub(crate)` function.

```rust
#[cfg(test)]
mod tests {
    use super::unix_epoch_to_utc_date;

    #[test]
    fn test_unix_epoch_to_utc_date_epoch() {
        assert_eq!(unix_epoch_to_utc_date(0), (1970, 1, 1));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_known_dates() {
        assert_eq!(unix_epoch_to_utc_date(946_684_800), (2000, 1, 1));
        assert_eq!(unix_epoch_to_utc_date(1_709_205_296), (2024, 2, 29));
        assert_eq!(unix_epoch_to_utc_date(1_780_434_600), (2026, 6, 2));
    }

    #[test]
    fn test_unix_epoch_to_utc_date_rollover_boundaries() {
        assert_eq!(unix_epoch_to_utc_date(1_709_164_799), (2024, 2, 28));
        assert_eq!(unix_epoch_to_utc_date(1_709_164_800), (2024, 2, 29));
        assert_eq!(unix_epoch_to_utc_date(1_709_251_199), (2024, 2, 29));
        assert_eq!(unix_epoch_to_utc_date(1_709_251_200), (2024, 3, 1));
        assert_eq!(unix_epoch_to_utc_date(1_735_689_599), (2024, 12, 31));
        assert_eq!(unix_epoch_to_utc_date(1_735_689_600), (2025, 1, 1));
    }
}
```

**Verify**: `cargo test` exits 0 and includes the moved tests.

## Test plan

No new tests — the existing tests are preserved exactly and moved to the correct file. The three existing test functions (`test_unix_epoch_to_utc_date_epoch`, `test_unix_epoch_to_utc_date_known_dates`, `test_unix_epoch_to_utc_date_rollover_boundaries`) now assert against the live code path.

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0; at least 3 tests with `unix_epoch_to_utc_date` in their name run and pass
- [ ] `grep -n "unix_epoch_to_utc_date" src/main.rs` returns zero matches
- [ ] `grep -n "unix_epoch_to_utc_date" src/engine/app.rs` finds the function definition plus the moved test module
- [ ] `grep -n "allow(dead_code)" src/main.rs` returns zero matches (the stale attribute is gone)
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The function signature or body in either file differs from the excerpts above (the codebase drifted).
- `cargo test` reports fewer passing tests after the change than before.
- Any file outside `src/main.rs` or `src/engine/app.rs` is modified.
- The `unix_epoch_to_utc_date` function in `app.rs` is called from any module other than `app.rs` itself — the function must not be `pub` (only `pub(crate)`), and this change must not break external crate users.

## Maintenance notes

- If the `unix_epoch_to_utc_date` algorithm is ever updated, only the single copy in `app.rs` needs changing.
- The function is only used at `app.rs:953` for ShaderToy `iDate` computation. If `chrono` or `time` crate is introduced in the future, this function can be replaced entirely.