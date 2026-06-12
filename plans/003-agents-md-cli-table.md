# Plan 003: Fix the AGENTS.md CLI flags table to match `src/config/cli.rs`

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- AGENTS.md src/config/cli.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: docs
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`AGENTS.md` is the project memory that agents and contributors read first
(GSD workflow). The CLI flags table at `AGENTS.md:84-96` documents three
flags that do not exist (`PATH` positional, `--resolution`, `--grid`) and
is missing the real `--media` flag. Any agent or contributor following the
doc will write `t-viz ./track.mp3 --resolution 640x480` and get a clap
error. The real `Cli` struct at `src/config/cli.rs:7-44` is the source of
truth and is what `README.md:41-51` (the user-facing table) already shows.

## Current state

`AGENTS.md:83-96` (table excerpt):

```
## Configuration
| Arg | Type | Default | Description |
|---|---|---|---|
| `PATH` | Positional | optional | Audio file, folder, or `.m3u` playlist |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--resolution` | string | 320x240 | Render resolution |
| `--grid` | string | auto-detect | Character grid size |
| `--transition-speed` | string | standard | slow/standard/fast |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10-60) |
| `--preset` | string | presets/ | Preset directory or file |
| `--no-builtins` | bool | false | Skip built-in presets |
| `--preset-interval` | u64 | 60 | Preset auto-advance seconds |
| `--dev-mode` | bool | false | Hot-reload + error shaders |
| `--scale` | u32 | 4 | Rendering texture resolution scaling factor (1-8) |
```

`src/config/cli.rs:7-44` (the real struct, in full):

```rust
7:  pub struct Cli {
8:      /// Path to an audio file, folder of audio files, or .m3u playlist
9:      #[arg(long)]
10:     pub media: Option<PathBuf>,
11:
12:     /// FFT bin gain multiplier
13:     #[arg(long, default_value = "1.0")]
14:     pub gain: f32,
15:
16:
17:     /// Transition speed between presets (slow/standard/fast)
18:     #[arg(long, default_value = "standard")]
19:     pub transition_speed: String,
20:
21:     /// Terminal output refresh rate in FPS (10-60, default: 60)
22:     #[arg(long, default_value = "60")]
23:     pub refresh_rate: u32,
24:
25:     /// Path to a preset directory or file (default: presets/). Loads all presets from a directory or a single preset file.
26:     #[arg(long, default_value = "presets", alias = "shader-dir", alias = "shader")]
27:     pub preset: String,
28:
29:     /// Skip registering built-in presets (Equaliser Bars, Spectrogram).
30:     #[arg(long)]
31:     pub no_builtins: bool,
32:
33:     /// Preset auto-advance interval in seconds (0 = disabled, default: 60).
34:     #[arg(long, default_value = "60")]
35:     pub preset_interval: u64,
36:
37:     /// Enable developer mode: hot-reload updates modified files and shows error shaders on failure.
38:     #[arg(long)]
39:     pub dev_mode: bool,
40:
41:     /// Resolution scale multiplier (1-8, default: 4). Higher values improve visual fidelity of fine lines/shapes but increase GPU load.
42:     #[arg(long, default_value = "4")]
43:     pub scale: u32,
44: }
```

Mismatches in the AGENTS.md table:
- `PATH` (positional) does not exist. The real flag is `--media` (no
  positional, no default).
- `--resolution` does not exist. The real flag is `--scale` (1-8
  multiplier), which the table lists separately with a different name.
- `--grid` does not exist. Terminal size is auto-detected at startup
  (`src/engine/app.rs:184`).

`README.md:41-51` is already correct — it lists `--media` and matches
the real struct.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Read      | `type src\config\cli.rs` | (read-only)         |
| Read      | `type AGENTS.md`         | (read-only)         |

(No compile/test gate — this is a documentation-only change.)

## Scope

**In scope** (the only files you should modify):
- `AGENTS.md` lines 83-96 — replace the table with the correct one.

**Out of scope** (do NOT touch):
- `README.md` — already correct.
- `src/config/cli.rs` — the source of truth; do not change flags.
- The rest of `AGENTS.md` (anti-patterns, architecture) — that's a
  separate plan (plan 004).

## Git workflow

- Branch: `advisor/003-agents-md-cli-table`
- One commit: `docs(agents): fix CLI table to match src/config/cli.rs`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Replace the table

In `AGENTS.md`, replace lines 83-96 (the table header through the `--scale`
row) with the following content. Preserve the `## Configuration` heading
(line 83) and the surrounding `RUST_LOG` and `COLORTERM` environment
variable notes (line 97+) — only the table body changes.

The replacement table (copy exactly, including the `|---|` separator
formatting):

```markdown
## Configuration
| Arg | Type | Default | Description |
|---|---|---|---|
| `--media` | path | optional | Audio file, folder of audio files, or `.m3u` playlist (was the positional `PATH` in older versions) |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--transition-speed` | string | `standard` | Crossfade speed: `slow`, `standard`, `fast` |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10–60) |
| `--preset` | string | `presets` | Preset directory, single file, or shader file. Aliases: `--shader-dir`, `--shader` (deprecated) |
| `--no-builtins` | bool | false | Skip registering built-in presets (Equaliser Bars, Spectrogram) |
| `--preset-interval` | u64 | 60 | Preset auto-advance interval in seconds; `0` disables auto-advance |
| `--dev-mode` | bool | false | Enable hot-reload file watching and error shader display |
| `--scale` | u32 | 4 | Rendering texture resolution scaling factor (1–8) |
```

The aliases note for `--preset` is important — the deprecation
warning at `src/main.rs:25-34` only fires if a user actually passes
the old names, and the doc should make the migration path obvious.

**Verify**: open `AGENTS.md` and confirm:
- The table has 10 rows (one per real field in `Cli`).
- `PATH`, `--resolution`, `--grid` do not appear.
- `--media`, `--preset` (with aliases), `--scale` all appear with
  their real defaults.

### Step 2: Spot-check the doc

Run `grep -n "\-\-resolution\|\-\-grid\|^| \`PATH" AGENTS.md` →
expected: **no matches** (the old flags are gone).

Run `grep -n "\-\-media" AGENTS.md` → expected: **at least 1 match**
(the new row).

## Test plan

No code-test changes. The verification is purely textual. A reviewer
should be able to read both `AGENTS.md` (the table) and `src/config/cli.rs`
(the struct) and confirm the rows correspond 1:1.

## Done criteria

- [ ] `AGENTS.md` lines 83-96 (the table) match the real `Cli` struct
  field-by-field
- [ ] `grep -n "\-\-resolution\|\-\-grid" AGENTS.md` returns no matches
- [ ] `grep -n "\-\-media" AGENTS.md` returns at least 1 match
- [ ] `git status` shows only `AGENTS.md` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- A new flag has been added to `Cli` that this plan doesn't cover
  (treat as drift, not a fix-on-the-fly).
- The agent doing the work discovers a separate doc inconsistency
  outside the CLI table (note it in the executor report; do not
  attempt to fix it under this plan).

## Maintenance notes

- Whenever a new field is added to `Cli`, this table must be updated
  in the same commit. Add a maintenance note to the `Cli` struct
  doc comment if you can (e.g. a `// Keep AGENTS.md configuration
  table in sync` line). Optional but high-leverage.
- The aliases for `--preset` (`--shader-dir`, `--shader`) are
  deprecation handholds; the eventual goal is to drop them. When
  they're removed, update both the `Cli` struct and the AGENTS.md
  table in lockstep.
