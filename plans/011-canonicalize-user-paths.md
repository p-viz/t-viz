# Plan 011: Canonicalize user-provided file paths to prevent symlink traversal

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md` — unless a reviewer dispatched you and told you they
> maintain the index.
>
> **Drift check (run first)**: `git diff --stat 83f0c46..HEAD -- src/engine/app.rs src/audio/scan.rs src/audio/loader.rs`
> If any of these files changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: security
- **Planned at**: commit `83f0c46`, 2026-06-11

## Why this matters

When a user provides `--media <path>`, the path is used directly without canonicalization. If the path is a symlink pointing to an arbitrary directory (e.g., `/etc`, sensitive project folders), the application follows it and opens files with audio-like extensions from that directory. The `scan_audio_files` function traverse symlinked directories, and `loader.rs` opens files from them. Files that happen to have audio extensions (`.mp3`, `.wav`, `.flac`, etc.) but contain non-audio data will be fed to the symphonia decoder, potentially leaking partial file contents through the visualizer output. The hot-reload handler already uses `canonicalize` — this fix extends that same pattern to the audio file path, making the codebase consistent.

## Current state

**`src/engine/app.rs:100-101`** — no canonicalization before use:

```rust
if let Some(ref path) = cli.media {
    if !path.exists() {
        return Err(format!("Specified path does not exist: {}", path.display()).into());
    }
```

**`src/audio/scan.rs:13-43`** — `scan_audio_files` follows symlinks implicitly via `read_dir` + `path.is_dir()` / `path.is_file()`:

```rust
pub fn scan_audio_files(dir: &Path, recursive: bool) -> Vec<String> {
    // ...
    for entry in &entries {
        let path = entry.path();
        if path.is_dir() && recursive {
            let sub_files = scan_audio_files(&path, true);
```

**`src/audio/scan.rs:86-133`** — `parse_m3u` resolves playlist paths against parent dir without canonicalization:

```rust
pub fn parse_m3u(path: &Path) -> Vec<String> {
    // ...
    let parent = path.parent().unwrap_or(Path::new("."));
    // ...
    let resolved = if Path::new(trimmed).is_absolute() {
        Path::new(trimmed).to_path_buf()
    } else {
        parent.join(trimmed)
    };
```

**`src/audio/loader.rs:79-81`** — opens file without canonicalization:

```rust
let file = File::open(path).map_err(|_| AudioError::NotFound)?;
```

Existing canonicalization pattern in `src/shaders/hot_reload.rs:39` (the pattern to follow):

```rust
let watch_file = watch_file.map(|p| std::fs::canonicalize(&p).unwrap_or(p));
```

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test`             | all 125 pass        |

## Scope

**In scope**:
- `src/engine/app.rs` — canonicalize `cli.media` path before use.
- `src/audio/scan.rs` — no changes needed (it receives already-canonicalized paths from callers).
- `src/audio/loader.rs` — no changes needed (it receives already-canonicalized paths from callers).

**Out of scope**:
- `src/shaders/hot_reload.rs` — already uses canonicalize, no change needed.
- `src/audio/player.rs` — no path handling.
- Any other files.

## Steps

### Step 1: Canonicalize the `cli.media` path at the single entry point

In `src/engine/app.rs`, after line 100 (`if let Some(ref path) = cli.media`), canonicalize the path before any directory scanning or file loading. The pattern matches the existing hot-reload code:

```rust
if let Some(ref path) = cli.media {
    // Canonicalize to resolve symlinks and prevent directory traversal
    let path = std::fs::canonicalize(path).map_err(|e| {
        format!("Failed to resolve path '{}': {}", path.display(), e)
    })?;

    if !path.exists() {
        return Err(format!("Specified path does not exist: {}", path.display()).into());
    }
```

Note: This creates a new `path` variable that shadows the original `cli.media` reference. The rest of the block (lines 105-148) uses `path` as a `PathBuf` (owned) rather than `&Path` (borrowed). The `scan_audio_files` function takes `&Path`, and `File::open` takes `AsRef<Path>`, so they will work with `&path` or `path.as_path()`.

**Verify**: `cargo check` exits 0.

### Step 2: Run test suite

**Verify**: `cargo test` exits 0 with all 125 tests passed.

## Test plan

No new tests needed. The change is a single-line addition at the audio entry point. The existing tests use synthetic paths and should be unaffected. However, the executor should verify that the test `audio::loader::tests::test_loader_file_not_found` still passes — it creates a non-existent path and expects `AudioError::NotFound`.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test` exits 0
- [ ] The `--media` path is canonicalized before any `scan_audio_files`, `parse_m3u`, or `engine.load()` call
- [ ] The error message for a non-resolvable path includes the original path (for debugging)
- [ ] No files outside `src/engine/app.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

- `std::fs::canonicalize()` fails on valid paths that existed before (e.g., paths with non-UTF8 characters on Windows). If this is a concern, use `path.canonicalize()` as a fallible step with a warning instead of an error.
- Any test fails that was passing before.

## Maintenance notes

- Any new code path that accepts user-provided file paths should canonicalize them at the entry point before passing them to internal functions.
- The hot-reload handler already follows this pattern at `hot_reload.rs:39`. New file-loading code should follow the same pattern.