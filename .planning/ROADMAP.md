# Roadmap: t-viz

## Milestones

- ✅ **v0.8 Debt Cleanup & Multi-Pass** — Phases 1-6 (shipped 2026-05-30)
- 🚧 **v0.81 Bug Fixes** — Phases 7-9

## Phases

<details>
<summary>✅ v0.8 Debt Cleanup & Multi-Pass (Phases 1-6) — SHIPPED 2026-05-30</summary>

- [x] Phase 1: Critical Safety & Build Fix (2/2 plans) — completed 2026-05-30
- [x] Phase 2: Big File Splitting (3/3 plans) — completed 2026-05-30
- [x] Phase 3: Performance & Name Alignment (3/3 plans) — completed 2026-05-30
- [x] Phase 4: Audio Tests & Built-in Cleanup (3/3 plans) — completed 2026-05-30
- [x] Phase 5: Multi-Pass Features (5/5 plans) — completed 2026-05-30
- [x] Phase 6: Documentation (3/3 plans) — completed 2026-05-30

</details>

<details>
<summary>🚧 v0.81 Bug Fixes (Phases 7-9)</summary>

- [x] Phase 7: Playback End Handling — PLAY-01, PLAY-02, PLAY-03 — completed 2026-05-31
- [x] Phase 8: Seek Time Alignment — SEEK-01 — completed 2026-05-31
- [x] Phase 9: Navigation Fixes — NAV-01, NAV-02 — completed 2026-05-31

</details>

## Progress

| Phase | Milestone | Plans Complete | Status | Completed |
|-------|-----------|----------------|--------|-----------|
| 1. Critical Safety & Build Fix | v0.8 | 2/2 | Complete | 2026-05-30 |
| 2. Big File Splitting | v0.8 | 3/3 | Complete | 2026-05-30 |
| 3. Performance & Name Alignment | v0.8 | 3/3 | Complete | 2026-05-30 |
| 4. Audio Tests & Built-in Cleanup | v0.8 | 3/3 | Complete | 2026-05-30 |
| 5. Multi-Pass Features | v0.8 | 5/5 | Complete | 2026-05-30 |
| 6. Documentation | v0.8 | 3/3 | Complete | 2026-05-30 |
| 7. Playback End Handling | v0.81 | 1/1 | Complete | 2026-05-31 |
| 8. Seek Time Alignment | v0.81 | 1/1 | Complete | 2026-05-31 |
| 9. Navigation Fixes | v0.81 | 1/1 | Complete | 2026-05-31 |

## Success Criteria

### Phase 7 — Playback End Handling
1. Single file playback stops at track end; clock halts; app enters Paused/Demo Mode state when repeat is Off
2. Repeat One mode reloads and restarts the single track when track ends
3. Repeat All mode wraps to first track after last track ends

### Phase 8 — Seek Time Alignment
1. After seek, GPU shader elapsed time matches audio position (no visual discontinuity)

### Phase 9 — Navigation Fixes
1. `previous_track()` single-tap returns current track; double-tap goes to previous track
2. At index 0, double-tap stays at index 0 (no wrap-around to last track)
