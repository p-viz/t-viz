# Plan 020: Decompose EngineState into orthogonal concerns

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: 019
- **Category**: arch
- **Finding**: #28

## Why this matters

`EngineState` has 30 fields spanning 5 orthogonal concerns: app state
machine, playlist management, preset cycling, UI mode, and transient
notifications. Every mutation clones the entire struct. Splitting into
focused sub-structs:
- Makes each concern independently testable
- Reduces clone cost (clone only the changed sub-struct)
- Makes the state machine explicit

## Scope

**In scope**:
- `src/engine/state.rs` — split EngineState into sub-structs
- `src/engine/app.rs` — update field accesses
- `src/engine/frame.rs` — update field accesses

**Out of scope**:
- Changing the state machine transitions
- Changing the threading model (Arc<Mutex<>>)

## Sub-structs

### PlaylistState
```
current_file, track_duration, track_format, track_meta,
playlist, playlist_index, shuffle_order, repeat_mode
```

### PresetState
```
current_preset, total_presets, preset_shuffle, preset_shuffle_order,
preset_repeat_mode, preset_interval
```

### UIState
```
info_bar_mode, info_scroll, demo_message_frames_remaining
```

### TransientState
```
hot_reload_error_frames_remaining, last_hot_reload_error,
effects_dirty
```

### AppState (the remaining)
```
app_state, elapsed, is_loopback, is_demo
```

## Steps

### Step 1: Define sub-structs in state.rs

Create the 5 sub-structs with their fields. Add `Default` impls.

### Step 2: Compose EngineState from sub-structs

Replace the 30 individual fields with 5 sub-struct fields + a
`state: AppState` for the core state machine.

### Step 3: Update access patterns

Mechanical replace: `self.state.current_file` → `self.state.playlist.current_file`, etc.

### Step 4: Verify

- `cargo check` — exit 0
- `cargo test --lib` — all tests pass

## Done criteria

- 5 sub-structs defined
- EngineState composed from sub-structs
- All access patterns updated
- `cargo check` and `cargo test --lib` pass
- plans/README.md row updated
