# Plan 008: Fix docs (AGENTS.md, README), expand CI to cross-platform, add cargo audit, remove redundant deprecated-flag check

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 8b4f442..HEAD -- AGENTS.md README.md .github/workflows/ci.yml src/main.rs`
> If any in-scope file changed, compare excerpts before proceeding.

## Status

- **Priority**: P2
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: dx
- **Planned at**: commit `8b4f442`, 2026-06-13

## Why this matters

1. `AGENTS.md` documents a non-existent `Settings` struct and claims cache capacity is 10 (actual: `15.max(presets/2)`)
2. `README.md` claims "wgpu 22" but the project uses wgpu 29
3. CI only runs on `windows-latest` despite the project claiming cross-platform support
4. CI runs `cargo test --lib` only, skipping doc tests
5. `main.rs` manually checks for deprecated `--shader-dir`/`--shader` flags that clap already handles via aliases

## Current state

- `AGENTS.md:235-240` — documents "Configuration Layer" with `Settings` struct in `src/config/`. No `Settings` struct exists; only `Cli` and `defaults`.
- `AGENTS.md:264` — "Cache limit: 10 entries (MRU eviction)" but `src/vis/effect_registry.rs:355-357` uses `15.max(self.presets.len() / 2)`
- `README.md:10` — "3 built-in WGSL shader effects via wgpu 22"
- `.github/workflows/ci.yml:19` — `os: [windows-latest]`
- `.github/workflows/ci.yml:31` — `cargo test --lib`
- `src/main.rs:23-34` — manual deprecated-flag check
- `src/config/cli.rs:28-29` — clap already has `alias = "shader-dir"` and `alias = "shader"`

## Commands you will need

| Purpose   | Command                        | Expected on success |
|-----------|--------------------------------|---------------------|
| Build     | `cargo build`                  | exit 0              |
| Tests     | `cargo test`                   | 187+ pass           |
| Lint      | `cargo clippy --all-targets`   | exit 0, no warnings |

## Scope

**In scope**:
- `AGENTS.md`
- `README.md`
- `.github/workflows/ci.yml`
- `src/main.rs`

**Out of scope**:
- `src/config/cli.rs` (clap aliases stay as-is)
- Any behavioral changes

## Steps

### Step 1: Fix AGENTS.md

Remove the "Configuration Layer" / `Settings` struct section. Replace with accurate documentation:

Replace lines 235-240 with:
```markdown
### Configuration Layer (`src/config/`)
- **Purpose:** CLI argument parsing and default values
- **Location:** `src/config/`
- **Contains:** `Cli` (clap derive struct), `defaults` module (MilkDrop preset defaults)
- **Dependencies:** `clap`
- **Used by:** `main.rs` (CLI parsing)
```

Update line 264 from "Cache limit: 10 entries" to:
```markdown
- **Cache limit:** Dynamic — `15.max(presets.len() / 2)` entries (scales with preset count)
```

### Step 2: Fix README.md

In `README.md:10`, change:
```
- **GPU Effects** — 3 built-in WGSL shader effects via wgpu 22: Equaliser Bars, Spectrogram, Glitch
```
to:
```
- **GPU Effects** — 3 built-in WGSL shader effects via wgpu 29: Equaliser Bars, Spectrogram, Glitch
```

### Step 3: Expand CI to cross-platform

In `.github/workflows/ci.yml:19`, change:
```yaml
os: [windows-latest]
```
to:
```yaml
os: [windows-latest, ubuntu-latest, macos-latest]
```

### Step 4: Add doc tests to CI

In `.github/workflows/ci.yml:31`, change:
```yaml
run: cargo test --lib
```
to:
```yaml
run: cargo test
```

### Step 5: Add cargo audit to CI

Add a new step after `cargo test` in `.github/workflows/ci.yml`:
```yaml
      - name: Install cargo-audit
        run: cargo install cargo-audit
      - name: cargo audit
        run: cargo audit
```

### Step 6: Remove redundant deprecated-flag check

In `src/main.rs`, delete lines 23-34 (the manual deprecated-flag detection block). Clap already handles these via aliases in `src/config/cli.rs:28-29` and will accept `--shader-dir`/`--shader` as aliases for `--preset`. The manual check only emits a warning but doesn't prevent usage, making it redundant.

### Step 7: Verify

```
cargo test && cargo clippy --all-targets
```

## Test plan

- No new tests needed — documentation and CI changes

## Done criteria

- [ ] AGENTS.md no longer references `Settings` struct
- [ ] AGENTS.md cache capacity matches actual code
- [ ] README.md says "wgpu 29"
- [ ] CI matrix includes `ubuntu-latest` and `macos-latest`
- [ ] CI runs `cargo test` (not `cargo test --lib`)
- [ ] CI has `cargo audit` step
- [ ] `src/main.rs` no longer has manual deprecated-flag check
- [ ] `cargo test` exits 0

## STOP conditions

- The code doesn't match the excerpts
- A step's verification fails twice
