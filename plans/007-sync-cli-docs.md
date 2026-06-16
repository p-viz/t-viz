# Plan 007: Sync README.md and AGENTS.md CLI docs with actual CLI implementation

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- README.md AGENTS.md src/config/cli.rs`
> If any file changed, compare the excerpts below against live code; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: docs
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

The README.md and AGENTS.md CLI documentation tables disagree with the actual CLI implementation (`src/config/cli.rs`) in multiple ways:
- A non-existent flag (`--gain`) is documented as existing
- Wrong defaults are advertised (`--preset-interval` says 60, actually 15)
- Wrong flag names (`--no-builtins` is actually `--builtins`, different semantics)
- Missing entries: 4 CLI flags are entirely undocumented (`--config`, `--hard-cuts`, `--glitch-cuts`, `--mic`)

Users following the README will use flags that don't exist or expect defaults that don't apply — wasted debugging time.

## Current state

`README.md` CLI table (lines 41–52):
```markdown
## CLI Reference

| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `--media` | Path | optional | Audio file, folder, or `.m3u` playlist |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--transition-speed` | string | standard | Crossfade speed: slow, standard, fast |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10–60) |
| `--preset` | string | presets/ | Preset directory, single file, or shader file |
| `--no-builtins` | bool | false | Skip built-in presets (Equaliser Bars, Spectrogram) |
| `--preset-interval` | u64 | 60 | Preset auto-advance interval in seconds (0 = disabled) |
| `--dev-mode` | bool | false | Enable hot-reload file watching and error shader display |
| `--scale` | u32 | 4 | Resolution scale multiplier (1–8) |
```

`AGENTS.md` Configuration table (lines 81–91) has the same stale data.

`src/config/cli.rs` actual implementation:
```rust
// --gain does NOT exist (removed, replaced by --sensitivity)
// --sensitivity (string, default "default") — not in docs
// --preset-interval default is 15, not 60
// --no-builtins does NOT exist — replaced by --builtins (Toggle, default "on")
// --preset default is "presets", not "presets/"
// Missing entirely: --config, --hard-cuts (Toggle), --glitch-cuts (Toggle), --mic (Toggle)
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Doc build | `cargo doc --no-deps 2>&1 | tail -5` | exit 0 (documentation builds) |

## Scope

**In scope**:
- `README.md` — the CLI reference table (lines 41–52)
- `AGENTS.md` — the Configuration table (lines 81–91)

**Out of scope**:
- Any other content in README.md or AGENTS.md
- The CLI source code (`src/config/cli.rs`)
- The `docs/DEVELOPMENT.md` or `docs/COMPATIBILITY.md`

## Git workflow

- Branch: `advisor/007-sync-cli-docs`
- Commit message style: `docs: sync README.md and AGENTS.md CLI tables with actual implementation`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Verify the current CLI source truth

Read `src/config/cli.rs` and make a note of the actual flags, defaults, and descriptions.

Key values from the code:
- `--config` (long, `Option<String>`, no default)
- `--sensitivity` (long, default `"default"`, value parser: very-low=0.1, low=0.5, default=1.0, high=2.0, or numeric)
- `--transition-speed` (long, default `"random"`, not `"standard"`)
- `--refresh-rate` (long, default `60`)
- `--preset` (long, default `"presets"`, aliases: `--shader-dir`, `--shader`) — NOTE: no trailing slash
- `--builtins` (long, default `"on"`, value parser: `parse_toggle`)
- `--preset-interval` (long, default `15`)
- `--dev-mode` (long, default `"off"`, value parser: `parse_toggle`)
- `--scale` (long, default `4`)
- `--hard-cuts` (long, default `"on"`, value parser: `parse_toggle`)
- `--glitch-cuts` (long, default `"off"`, value parser: `parse_toggle`)
- `--mic` (long, default `"off"`, value parser: `parse_toggle`)

### Step 2: Update README.md

Replace the CLI reference table (lines 41–52) with an accurate table. Use the format:
```markdown
## CLI Reference

| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `--media` | Path | optional | Audio file, folder, or `.m3u` playlist |
| `--config` | Path | optional | Path to a TOML config file |
| `--sensitivity` | string | default | FFT sensitivity: very-low, low, default, high, or numeric value |
| `--transition-speed` | string | random | Crossfade speed: slow (1000ms), standard (500ms), fast (200ms), random (250-1000ms), or custom ms value |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10–60) |
| `--preset` | path | presets | Preset directory, single file, or shader file; aliases `--shader-dir`, `--shader` |
| `--builtins` | toggle | on | Enable/disable built-in presets (Equaliser Bars, Spectrogram) |
| `--preset-interval` | u64 | 15 | Preset auto-advance interval in seconds (0 = disabled) |
| `--dev-mode` | toggle | off | Enable hot-reload file watching and error shader display |
| `--scale` | u32 | 4 | Resolution scale multiplier (1–8) |
| `--hard-cuts` | toggle | on | Beat-triggered instant preset switches |
| `--glitch-cuts` | toggle | off | Beat-triggered glitch effect + preset switch |
| `--mic` | toggle | off | Microphone input capture |
```

**Verify**: `grep "| \`--" README.md` counts 13 flags and they match the CLI source.

### Step 3: Update AGENTS.md

Replace the Configuration table (lines 81–91) with the same accurate table.

**Verify**: `grep "| \`--" AGENTS.md` counts 13 flags and they match.

### Step 4: Build docs

```
cargo doc --no-deps 2>&1 | tail -5
```
→ exit 0

## Test plan

No new tests — documentation only. Verify with `cargo doc --no-deps`.

## Done criteria

- [ ] `README.md` CLI reference table has 13 entries matching `cli.rs`
- [ ] `AGENTS.md` Configuration table has 13 entries matching `cli.rs`
- [ ] No instance of `--gain` remains in either file (`grep "\-\-gain" README.md AGENTS.md`)
- [ ] No instance of `--no-builtins` remains in either file
- [ ] `--preset-interval` default is `15` in both docs
- [ ] `cargo doc --no-deps` succeeds
- [ ] No files outside `README.md` and `AGENTS.md` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- `cli.rs` has changed since this plan was written (the source truth has moved)
- The two doc files don't have the tables where expected

## Maintenance notes

Every time a CLI flag is added, changed, or removed, BOTH `README.md` and `AGENTS.md` must be updated in the same commit. Consider adding a CI step that validates the README table against `cli.rs` to prevent future drift.