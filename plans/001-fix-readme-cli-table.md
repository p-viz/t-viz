# Plan 001: Fix README CLI table to match actual CLI arguments

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 0b881e8..HEAD -- README.md src/config/cli.rs`
> If either file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: docs
- **Planned at**: commit `0b881e8`, 2026-06-11

## Why this matters

The README `## CLI Reference` table lists `PATH` as a positional argument, but the actual `cli.rs` defines it as `--media` (a named `--long` flag). Users following the README examples verbatim will get an error about unrecognized positional arguments on first run. The table is also missing `--scale` and lists no `--media` entry. Fixing this removes the single biggest onboarding friction point: a README that doesn't match what the binary does.

## Current state

The actual CLI struct in `src/config/cli.rs:1-44`:

```rust
pub struct Cli {
    #[arg(long)]
    pub media: Option<PathBuf>,
    #[arg(long, default_value = "1.0")]
    pub gain: f32,
    #[arg(long, default_value = "standard")]
    pub transition_speed: String,
    #[arg(long, default_value = "60")]
    pub refresh_rate: u32,
    #[arg(long, default_value = "presets", alias = "shader-dir", alias = "shader")]
    pub preset: String,
    #[arg(long)]
    pub no_builtins: bool,
    #[arg(long, default_value = "60")]
    pub preset_interval: u64,
    #[arg(long)]
    pub dev_mode: bool,
    #[arg(long, default_value = "4")]
    pub scale: u32,
}
```

The current README CLI table (`README.md:40-49`):

```
| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `PATH` | Positional | optional | Audio file, folder, or `.m3u` playlist |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--transition-speed` | string | standard | slow/standard/fast crossfade |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10-60) |
| `--preset` | string | presets/ | Preset directory or file |
| `--no-builtins` | bool | false | Skip built-in presets |
| `--preset-interval` | u64 | 60 | Preset auto-advance seconds |
| `--dev-mode` | bool | false | Hot-reload + error shaders |
```

The README usage examples (`README.md:31-36`) use positional syntax:

```
cargo run --release -- <audio-file>
```

But the actual binary requires `--media <path>`.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |

## Scope

**In scope**:
- `README.md`

**Out of scope** (do NOT touch):
- `src/config/cli.rs` — the CLI struct is correct; only the docs are wrong.
- Any other `.md` files in `docs/`.
- Any source code files.
- The Usage examples block must use `--media` syntax, not positional.

## Steps

### Step 1: Fix the CLI Reference table

Replace the table at `README.md:40-49` with one that exactly matches `src/config/cli.rs`. Every `arg` in the struct must have a corresponding row. The columns stay the same: Arg, Type, Default, Description.

The new table should be:

```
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

The `--scale` row is the one currently missing from the README. Descriptions should match the `///` doc comments in `cli.rs`.

**Verify**: `cargo check` exits 0.

### Step 2: Fix the Usage examples

Replace the four usage examples at `README.md:31-36` with `--media` syntax:

    ```
    cargo run --release
    cargo run --release --media ~/music/track.mp3
    cargo run --release --media ~/music/track.mp3 --preset my-shader.glsl
    cargo run --release --media ~/music/track.mp3 --preset ./shaders
    ```

The first example (no `--media`) should come first, since running without arguments activates loopback capture (the default mode).

**Verify**: `cargo check` exits 0 (no code changed, but confirms the repo is still consistent).

## Test plan

No new tests needed — this is a documentation-only change. The build command `cargo check` ensures no inadvertent source changes were made.

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo check` exits 0
- [ ] `grep -n "PATH" README.md` returns zero matches (the stale `PATH` row is gone)
- [ ] `grep -n "\-\-media" README.md` finds at least the table row and usage examples
- [ ] `grep -n "\-\-scale" README.md` returns at least one match (the new row)
- [ ] No files outside `README.md` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The README has been substantially restructured since this plan was written (compare against the "Current state" excerpts).
- Any file outside `README.md` is modified during the fix.
- A `grep` done criterion doesn't match after a reasonable attempt.

## Maintenance notes

- When a new CLI argument is added to `Cli` in `src/config/cli.rs`, the README table must be updated in the same PR.
- The `--preset` aliases (`--shader-dir`, `--shader`) are already handled by clap's `alias` attribute and do not need README entries.