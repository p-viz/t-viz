# Requirements: t-viz v0.81

**Defined:** 2026-05-31
**Core Value:** Users see real-time GPU-accelerated audio visualization in their terminal from local audio files.

## v0.81 Requirements

### Playback End Handling

- [x] **PLAY-01**: Single audio file playback stops correctly at track end — clock halts and app state transitions to Paused when repeat is Off
- [x] **PLAY-02**: Repeat One mode correctly reloads and restarts a single track without infinite reload loops
- [x] **PLAY-03**: Repeat All mode correctly wraps to first track after last track ends

### Seek Time Alignment

- [x] **SEEK-01**: Seek operation aligns GPU shader elapsed time with actual audio position (no visual discontinuity)

### Navigation

- [x] **NAV-01**: `previous_track()` single-tap returns current track; double-tap goes to previous track
- [x] **NAV-02**: When at index 0, double-tap stays at index 0 (no wrap-around to last track)

## Out of Scope

| Feature | Reason |
|---------|--------|
| Visual feedback when track ends | Low priority, cosmetic |
| Resume playback from seek position in shader | Out of scope for bug fix milestone |
| Previous track single-tap behavior change | Current double-tap UX is intentional design |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| PLAY-01 | Phase 7 | Complete |
| PLAY-02 | Phase 7 | Complete |
| PLAY-03 | Phase 7 | Complete |
| SEEK-01 | Phase 8 | Complete |
| NAV-01 | Phase 9 | Complete |
| NAV-02 | Phase 9 | Complete |

**Coverage:**
- v0.81 requirements: 6 total
- Mapped to phases: 6
- Unmapped: 0 ✅

---
*Requirements defined: 2026-05-31*
*Last updated: 2026-05-31 after initial definition*
