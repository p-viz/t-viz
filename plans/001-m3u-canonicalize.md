# Plan 001: Canonicalize and confine paths in `.m3u` playlist entries

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/audio/scan.rs`
> If `src/audio/scan.rs` changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: security
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

A user opening a malicious `.m3u` playlist can convince `t-viz` to read any
file on the filesystem that has an audio extension (`.mp3`, `.flac`, `.wav`,
`.ogg`, `.m4a`, `.mp4`). The audio loader (`AudioLoader::load` at
`src/audio/loader.rs:79-104`) probes the file with symphonia and surfaces
metadata (ID3/Vorbis tags) into the on-screen info bar; the file's existence
is also implicitly disclosed. This is a local information-disclosure vector
gated only on the user opening a playlist. The fix is one canonicalization
call plus a contains-check that confines resolved paths to the playlist's
parent directory.

## Current state

`src/audio/scan.rs:79-133` — the `parse_m3u` function builds a path per
playlist line without canonicalization or scope check:

```rust
86: pub fn parse_m3u(path: &Path) -> Vec<String> {
87:     let content = match std::fs::read_to_string(path) {
88:         Ok(c) => c,
89:         Err(e) => {
90:             eprintln!("Error reading playlist {}: {}", path.display(), e);
91:             return Vec::new();
92:         }
93:     };
94:
95:     let parent = path.parent().unwrap_or(Path::new("."));
96:     const SUPPORTED: &[&str] = &["mp3", "flac", "wav", "ogg", "m4a", "mp4"];
97:     let mut files = Vec::new();
98:
99:     for line in content.lines() {
100:        let trimmed = line.trim();
101:        if trimmed.is_empty() || trimmed.starts_with('#') {
102:            continue;
103:        }
104:
105:        if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
106:            tracing::warn!("Skipping URL entry in playlist: {}", trimmed);
107:            continue;
108:        }
109:
110:        let resolved = if Path::new(trimmed).is_absolute() {
111:            Path::new(trimmed).to_path_buf()
112:        } } else {
113:            parent.join(trimmed)
114:        };
115:
116:        let ext = resolved.extension()
117:            .and_then(OsStr::to_str)
118:            .map(|s| s.to_lowercase())
119:            .unwrap_or_default();
120:        if !SUPPORTED.contains(&ext.as_str()) {
121:            tracing::warn!("Skipping unsupported file type in playlist: {} (ext: {})", resolved.display(), ext);
122:            continue;
123:        }
124:
125:        if resolved.exists() {
126:            files.push(resolved.to_string_lossy().to_string());
127:        } else {
128:            tracing::warn!("File not found in playlist: {}", resolved.display());
129:        }
130:    }
131:
132:    files
133: }
```

The .m3u file itself is canonicalized at `src/engine/app.rs:100`, but the
entries inside are not.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass (including 2 new tests) |
| One test  | `cargo test --lib scan`  | `parse_m3u::*` ok   |

## Scope

**In scope** (the only files you should modify):
- `src/audio/scan.rs` — add canonicalization + confinement to `parse_m3u`,
  and add tests in the existing `#[cfg(test)] mod tests` block.

**Out of scope** (do NOT touch, even though they look related):
- `src/audio/loader.rs` — the loader's `path` argument is now guaranteed to
  be inside the playlist's parent. Loader behavior is unchanged.
- `src/engine/app.rs:100` — the .m3u top-level canonicalization is already
  in place; leave it alone.
- Any other file under `src/`.

## Git workflow

- Branch: `advisor/001-m3u-canonicalize`
- One commit per step, message style: `fix(audio): ...` (lowercase, scoped)
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Add the canonicalize-and-confine helper in `parse_m3u`

Replace the block from line 110 (`let resolved = ...`) to line 129 (the
`else` branch on missing file) with code that:

1. Joins the trimmed entry against `parent` (unchanged for relative paths,
   unchanged for absolute paths).
2. Calls `std::fs::canonicalize(&resolved)`. If it errors (file doesn't
   exist, permission denied), `tracing::warn!` with the entry text and
   `continue`.
3. Calls `std::fs::canonicalize(parent)` once *before* the loop (or
   compute it lazily on first relative entry) and stores it in
   `let parent_canon = ...`.
4. Verifies `resolved.canonicalize().starts_with(&parent_canon)`. If not,
   `tracing::warn!("Skipping playlist entry outside parent dir: {}", entry)`
   and `continue`.
5. Re-checks the extension against `SUPPORTED` (defence-in-depth — the
   extension check stays where it is).
6. On success, push the canonicalized path's `to_string_lossy().to_string()`
   (so downstream code gets a real path, not the raw entry text).

Also hoist `parent_canon` to be computed **outside the loop** with a
fallback to the raw parent if canonicalize fails (and skip the confinement
check in that fallback case so the existing call sites keep working when
the parent is a relative path under cwd).

The final block in the loop body should look approximately like:

```rust
let resolved = if Path::new(trimmed).is_absolute() {
    Path::new(trimmed).to_path_buf()
} else {
    parent.join(trimmed)
};

let resolved_canon = match std::fs::canonicalize(&resolved) {
    Ok(p) => p,
    Err(_) => {
        tracing::warn!("File not found in playlist: {}", resolved.display());
        continue;
    }
};

if let Ok(ref pc) = parent_canon_opt {
    if !resolved_canon.starts_with(pc) {
        tracing::warn!(
            "Skipping playlist entry outside parent dir: {}",
            trimmed
        );
        continue;
    }
}

let ext = resolved_canon.extension()
    .and_then(OsStr::to_str)
    .map(|s| s.to_lowercase())
    .unwrap_or_default();
if !SUPPORTED.contains(&ext.as_str()) {
    tracing::warn!("Skipping unsupported file type in playlist: {} (ext: {})", resolved_canon.display(), ext);
    continue;
}

files.push(resolved_canon.to_string_lossy().to_string());
```

(The exact form is a guideline — match the existing style; the existing
`scan.rs` uses two-space indentation and `tracing::warn!` for similar skips.)

**Verify**: `cargo check` → exit 0, no warnings added.

### Step 2: Add tests

In `src/audio/scan.rs`, find the existing `#[cfg(test)] mod tests` block.
Add two new tests:

1. `test_parse_m3u_confinement_rejects_escape` — write a temp `.m3u`
   containing a line `../../../somewhere/else/secret.mp3` (the file does
   NOT need to exist as a real mp3; canonicalize will fail and the
   test asserts it's not added). Also include one valid relative entry
   pointing to a real mp3 — but for simplicity, point it at the test
   binary itself or a known existing path. Assert the result has 0
   entries (or only the valid one, depending on what you wrote).
2. `test_parse_m3u_canonicalizes_absolute` — write a temp `.m3u` with
   an absolute path to a real file (e.g. the test binary), verify the
   returned path is a canonicalized string (does not contain `..` or
   mixed separators on Windows).

Use `tempfile::tempdir()` or `std::env::temp_dir()` for the temp path
(no new dep — `std::env::temp_dir()` is enough; the existing
`audio/loader.rs` tests at lines 256-355 use this pattern with
`std::env::temp_dir().join("test.wav")`).

**Verify**: `cargo test --lib scan` → both new tests pass, no
regressions in existing tests.

### Step 3: Full lib test run

**Verify**: `cargo test --lib` → all 136+ tests pass, plus the 2 new
tests = 138+ total.

## Test plan

- `test_parse_m3u_confinement_rejects_escape` — tempdir + write a `.m3u`
  with one `..` escape entry; assert the result is empty.
- `test_parse_m3u_canonicalizes_absolute` — tempdir + write a `.m3u`
  pointing at an existing file via absolute path; assert the returned
  path equals the canonicalized form.
- Existing tests must still pass (no regression in `parse_m3u` happy
  path used by `app.rs:128-141`).

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; 138+ tests pass (136 + 2 new)
- [ ] `grep -n "resolved.exists" src/audio/scan.rs` returns no matches
  (the old unbounded existence check is gone)
- [ ] `grep -n "starts_with(parent_canon" src/audio/scan.rs` (or
  equivalent) returns a match
- [ ] No files outside the in-scope list are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts
  (the codebase has drifted since this plan was written).
- A step's verification fails twice after a reasonable fix attempt.
- The fix appears to require touching an out-of-scope file.
- You discover the assumption "`parent` is always a real directory" is
  false in any existing call site (it might be `Path::new(".")` for
  relative paths — that's fine, the helper should handle it).

## Maintenance notes

- The fix is intentionally narrow: it confines `.m3u` entries to the
  playlist's parent directory. If future product needs allow entries
  anywhere on the filesystem (e.g. a "merge with my whole music
  library" feature), the `parent_canon` check should become a
  configurable allow-list, not be deleted.
- The `parent_canon_opt` fallback handles the case where the playlist
  itself was passed as a relative path (e.g. `t-viz --media my.mix.m3u`).
  In that mode the entries are confined to the process CWD, which is
  the natural interpretation. Document this in the `parse_m3u` doc
  comment.
- Watch for callers that pass the returned paths to
  `AudioLoader::load` (in `app.rs:140` and `audio/scan.rs:60` via
  `load_default_music`). They expect an absolute, canonical path now —
  the loader doesn't re-canonicalize. If a future refactor moves
  canonicalization to the caller side, this is the line to update.
