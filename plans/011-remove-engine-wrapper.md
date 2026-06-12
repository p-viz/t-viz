# Plan 011: Remove the `Engine` newtype wrapper, use `AudioEngine` directly

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/engine src/audio`
> If either directory changed since this plan was written, compare the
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

`src/engine/mod.rs:19-108` defines `Engine { audio: AudioEngine }` with
11 methods, every one a one-line forward to the inner `AudioEngine`.
`AGENTS.md:314-317` already flags this as an anti-pattern: "Engine
wraps AudioEngine with thin delegation." The wrapper adds zero
behavior — no caching, no batching, no state composition. The one
consumer, `VisualizerApp` at `src/engine/app.rs:48`, uses `self.engine.X`
24 times across `app.rs` and `frame.rs` (verified by grep), all of
which are simple forwards. Removing the wrapper deletes a layer of
indirection and one redundant public API.

## Current state

`src/engine/mod.rs` (full file, 114 lines):

```rust
1:  pub mod app;
2:  pub mod frame;
3:  pub mod state;
4:
5:  pub use app::VisualizerApp;
6:  pub use state::{AppState, EngineState};
7:
8:  use std::sync::{Arc, Mutex};
9:  use std::time::Duration;
10:
11: use ringbuf::HeapRb;
12:
13: use crate::audio::{AudioEngine, AudioFormat};
14:
15: /// Main engine orchestration.
16: ///
17: /// Wraps the AudioEngine and provides a unified interface for the main loop.
18: /// Exposes ring buffer access for FFT processor in the main loop.
19: pub struct Engine {
20:     pub audio: AudioEngine,
21: }
22:
23: impl Engine {
24:     /// Create a new Engine with a fresh AudioEngine.
25:     pub fn new() -> Self {
26:         Self {
27:             audio: AudioEngine::new(),
28:         }
29:     }
30:
31:     /// Load an audio file from the given path.
32:     pub fn load(&mut self, path: &str) -> Result<AudioFormat, crate::audio::AudioError> {
33:         self.audio.load(path)
34:     }
35:
36:     /// Start playback.
37:     pub fn play(&mut self) -> Result<(), crate::audio::PlayerError> {
38:         self.audio.play()?;
39:         Ok(())
40:     }
41:
42:     /// Pause playback.
43:     pub fn pause(&mut self) {
44:         self.audio.pause();
45:     }
46:
47:     /// Stop playback.
48:     pub fn stop(&mut self) {
49:         self.audio.stop();
50:     }
51:
52:     /// Start loopback capture from the default output device.
53:     pub fn start_loopback(&mut self) -> Result<(), crate::audio::PlayerError> {
54:         self.audio.start_loopback()
55:     }
56:
57:     /// Move playback position to the specified absolute time within the loaded audio.
58:     /// On success returns the actual position (as `Duration`) that playback was moved to.
59:     /// On success returns the actual position (as `Duration`) that playback was moved to.
60:     /// On failure returns a `crate::audio::SeekError` which contains the actual seeked position when applicable.
61:     ///
62:     /// # Examples
63:     ///
64:     /// ```
65:     /// use std::time::Duration;
66:     /// use t_viz::engine::Engine;
67:     /// let mut engine = Engine::new();
68:     /// // Attempt to seek to 10 seconds; callers should handle the Result according to their needs.
69:     /// let _ = engine.seek(Duration::from_secs(10));
70:     /// ```
71:     pub fn seek(&mut self, position: Duration) -> Result<Duration, crate::audio::SeekError> {
72:         self.audio.seek(position)
73:     }
74:
75:     /// Expose ring buffer reference for cpal playback callback access.
76:     pub fn player_ring_buffer(&self) -> Arc<Mutex<HeapRb<f32>>> {
77:         self.audio.player_ring_buffer()
78:     }
79:
80:     /// Check if the current track has ended (EOF detected by decode thread).
81:     pub fn track_ended(&self) -> bool {
82:         self.audio.track_ended()
83:     }
84:
85:     /// Get the sample rate of the currently loaded audio.
86:     pub fn sample_rate(&self) -> u32 {
87:         self.audio.sample_rate()
88:     }
89:
90:     /// Get the number of channels of the currently loaded audio.
91:     pub fn channels(&self) -> u16 {
92:         self.audio.channels()
93:     }
94:
95:
96:     /// Expose dedicated FFT snapshot buffer.
97:     ///
98:     /// Updated by the decode thread each cycle. The main loop reads from this
99:     /// instead of the ring buffer, eliminating consumer competition with cpal.
100:    pub fn player_fft_buffer(&self) -> Arc<Mutex<Vec<f32>>> {
101:        self.audio.player_fft_buffer()
102:    }
103:
104:    /// Get the track metadata of the currently loaded audio.
105:    pub fn get_track_meta(&self) -> Option<crate::audio::TrackMeta> {
106:        self.audio.get_track_meta()
107:    }
108:}
109:
110:impl Default for Engine {
111:    fn default() -> Self {
112:        Self::new()
113:    }
114:}
```

The 24 call sites of `self.engine.X` in `app.rs` and `frame.rs`:

```
src\engine\app.rs:440:  self.engine.pause();
src\engine\app.rs:443:  self.engine.track_ended()
src\engine\app.rs:444:  self.engine.seek(Duration::ZERO)
src\engine\app.rs:447:  self.engine.play()
src\engine\app.rs:457:  self.engine.stop()
src\engine\app.rs:463:  self.engine.stop()
src\engine\app.rs:477:  self.engine.seek(new_pos)
src\engine\app.rs:494:  self.engine.seek(new_pos)
src\engine\app.rs:511:  self.engine.stop()
src\engine\app.rs:513:  self.engine.load(&next_path)
src\engine\app.rs:517:  self.engine.get_track_meta()
src\engine\app.rs:520:  self.engine.play()
src\engine\app.rs:538:  self.engine.stop()
src\engine\app.rs:540:  self.engine.load(&track_path)
src\engine\app.rs:544:  self.engine.get_track_meta()
src\engine\app.rs:547:  self.engine.play()
src\engine\app.rs:617:  self.engine.track_ended()
src\engine\app.rs:620:  self.engine.stop()
src\engine\app.rs:622:  self.engine.load(&next_path)
src\engine\app.rs:626:  self.engine.get_track_meta()
src\engine\app.rs:629:  self.engine.play()
src\engine\app.rs:640:  self.engine.stop()
src\engine\frame.rs:165: self.engine.sample_rate()
src\engine\frame.rs:172: self.engine.player_fft_buffer()
src\engine\frame.rs:176: self.engine.channels()
```

Also: `src/audio/scan.rs:7, 47` imports `Engine` and uses it in
`load_default_music(state: &mut EngineState, engine: &mut Engine) -> bool`.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib`       | all pass |

## Scope

**In scope** (the only files you should modify):
- `src/engine/mod.rs` — delete the `Engine` struct, all 11 methods,
  the `Default` impl, and the `use AudioEngine` / `use HeapRb` imports
  (the latter is only used by `Engine`).
- `src/engine/app.rs` — rename `engine: Engine` field to
  `audio: AudioEngine`; mechanical `self.engine.X` → `self.audio.X`
  across the file.
- `src/engine/frame.rs` — same mechanical rename.
- `src/audio/scan.rs:7, 47` — change the `Engine` parameter to
  `AudioEngine`.

**Out of scope** (do NOT touch, even though they look related):
- `src/audio/mod.rs` (the underlying `AudioEngine` impl) — that's
  the source of truth; no change.
- `src/lib.rs` — no change (it re-exports `pub mod engine;`, not
  `Engine` directly).
- `AGENTS.md` — the anti-pattern entry should be removed as a
  follow-up; see plan 004 for the broader doc-cleanup context.

## Git workflow

- Branch: `advisor/011-remove-engine-wrapper`
- One commit: `refactor(engine): drop Engine newtype wrapper, use AudioEngine directly`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Update `src/engine/app.rs` field and all 21 call sites

In `src/engine/app.rs:48`, change:

```rust
    pub(crate) engine: Engine,
```

to:

```rust
    pub(crate) audio: AudioEngine,
```

Update the import on line 11 from:
```rust
use crate::engine::Engine;
```
to:
```rust
use crate::audio::AudioEngine;
```

Then do a mechanical search-and-replace within the file: every
`self.engine.X` becomes `self.audio.X`. There are 21 such sites in
`app.rs` (per the table above). The constructor at line 91
(`let mut engine = Engine::new();`) becomes
`let mut audio = AudioEngine::new();`. The struct literal at lines
346-347 (`engine,` → `audio,`) follows.

After the rename, re-read the file to make sure no `self.engine` or
`Engine` reference remains:
- `grep -n "self\.engine\|::new\|Engine" src/engine/app.rs` should
  return no `self.engine` matches and only the import line for
  `AudioEngine`.

**Verify**: `cargo check` → exit 0, no errors.

### Step 2: Update `src/engine/frame.rs` field references

In `src/engine/frame.rs`, no field rename is needed (the file uses
`self.engine.X` but the field belongs to `VisualizerApp`). Update
the 3 call sites at lines 165, 172, 176 to `self.audio.X` instead.

`grep -n "self\.engine" src/engine/frame.rs` should return no
matches after the edit.

**Verify**: `cargo check` → exit 0.

### Step 3: Update `src/audio/scan.rs` to take `AudioEngine`

In `src/audio/scan.rs:7`:
```rust
use crate::engine::Engine;
```
becomes:
```rust
use crate::audio::AudioEngine;
```

In `src/audio/scan.rs:47`:
```rust
pub fn load_default_music(state: &mut EngineState, engine: &mut Engine) -> bool {
```
becomes:
```rust
pub fn load_default_music(state: &mut EngineState, audio: &mut AudioEngine) -> bool {
```

Then update the 4 `engine.X` call sites in the function body
(`engine.load`, `engine.get_track_meta`, `engine.play`) to
`audio.X`. The function is at `scan.rs:47-77`; the calls are
`engine.load(&first)` (line 60), `engine.get_track_meta()` (line 64),
`engine.play()` (line 66).

After the edit, `grep -n "engine\." src/audio/scan.rs` should return
no `engine.X` matches (other modules' references don't appear
here).

**Verify**: `cargo check` → exit 0.

### Step 4: Delete `Engine` from `src/engine/mod.rs`

Replace the file content (114 lines) with the minimal module:

```rust
pub mod app;
pub mod frame;
pub mod state;

pub use app::VisualizerApp;
pub use state::{AppState, EngineState};
```

This removes:
- `Engine` struct (lines 19-21)
- `impl Engine` block (lines 23-108)
- `impl Default for Engine` (lines 110-114)
- The 3 imports: `use std::sync::{Arc, Mutex};`, `use std::time::Duration;`,
  `use ringbuf::HeapRb;`, `use crate::audio::{AudioEngine, AudioFormat};`
  (all of which were used only by `Engine`)

**Verify**: `cargo check` → exit 0.

### Step 5: Run the full test suite

**Verify**: `cargo test --lib` → all 136 tests pass.

## Test plan

No new tests. The refactor is a pure rename; semantics are
preserved 1:1. The existing audio tests (loader.rs, player.rs,
seek.rs) all exercise the underlying `AudioEngine` methods
directly, so they catch any break in the rename.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; all 136 tests pass
- [ ] `grep -rn "self\.engine\." src/` returns no matches
- [ ] `grep -rn "Engine\b" src/engine/mod.rs` returns no matches
  (the struct is gone)
- [ ] `grep -rn "use crate::engine::Engine" src/` returns no matches
- [ ] `git status` shows only `src/engine/mod.rs`, `src/engine/app.rs`,
  `src/engine/frame.rs`, `src/audio/scan.rs` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- A new caller of `Engine` exists outside the in-scope list
  (search via `grep -rn "crate::engine::Engine\|engine::Engine" src/`
  after the edits).
- A doctest at `src/audio/mod.rs:45-49, 88-94, 137-141` references
  `AudioEngine` — they already do, and don't reference `Engine`;
  double-check by reading those lines. No action needed if so.
- The `Default` impl for `Engine` is referenced anywhere else
  (e.g. via `Engine::default()` in a test or fixture). It is not —
  `grep -n "Engine::default" src/` returns no matches — but check
  before deleting.

## Maintenance notes

- After this plan lands, the "Engine wraps AudioEngine" anti-pattern
  entry in `AGENTS.md:314-317` is stale. Plan 004 (stale-doc cleanup)
  should be re-run; it currently still includes the deletion of this
  anti-pattern, so no additional doc edit is needed.
- The `Engine` struct is fully removed in this plan. If a future
  need arises for actual orchestration logic (e.g. coordinating
  multiple players, or wrapping the FFT snapshot buffer with
  derived state), a new `Engine` struct in the same file is
  appropriate. Do not re-introduce the wrapper for delegation
  purposes alone.
- The rename `engine → audio` is intentionally local. If the
  project ever moves to a different naming convention (e.g.
  `audio_engine` to disambiguate from the engine-as-orchestrator),
  that is a separate refactor.
