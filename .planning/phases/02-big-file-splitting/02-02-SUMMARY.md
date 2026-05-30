---
phase: 02-big-file-splitting
plan: 02
subsystem: vis
tags: [refactor, extract, dynamic_effect, isf, bind_group, wgpu, milkdrop]
requires:
  - phase: 01-critical-safety-build-fix
    provides: stable error handling foundation for refactoring
provides:
  - ISF uniform serialization helpers extracted to dedicated module
  - Bind group creation (standard + MilkDrop) as free functions in standalone module
  - Geometry pipeline factory (6 pipelines) as GeometryPipelines struct
  - MilkDrop multi-pass pipelines (decay/warp/composite) as MilkDropPipelines struct
  - dynamic_effect.rs reduced from 1231 to ~660 lines
affects:
  - 02-03-PLAN.md (math_engine.rs splitting — will reference extraction pattern)
  - Phase 3 Performance (files are now smaller targets for regex/lock fixes)

tech-stack:
  added: [none — pure Rust code reorganisation]
  patterns:
    - "Standalone free-function modules for wgpu resource assembly (bind_group.rs)"
    - "Struct-encapsulated pipeline factory pattern (GeometryPipelines, MilkDropPipelines)"
    - "Module extraction with pub re-export through vis/mod.rs"

key-files:
  created:
    - src/vis/isf_uniform.rs
    - src/vis/bind_group.rs
    - src/vis/geom_pipelines.rs
    - src/vis/milkdrop_pipelines.rs
  modified:
    - src/vis/mod.rs
    - src/vis/dynamic_effect.rs

key-decisions:
  - "MilkDropPipelines struct holds only 3 pipelines (decay, warp, composite) — bind groups stay on DynamicEffect because they're recreated at runtime by bind_audio_texture/bind_textures"
  - "bind_group.rs functions are free functions taking explicit references instead of &mut self methods — returns bind group values (or tuples for milkdrop) instead of writing to self fields"
  - "ISF uniform helpers kept with original usize signatures (not u64 as plan interface stated) to preserve behavioral equivalence"
  - "dummy_view_helper kept as standalone fn (not moved to bind_group.rs to avoid texture creation dependency there)"

patterns-established:
  - "Standalone wgpu resource assembly modules as free functions returning values vs. writing to self"

requirements-completed: [SPLT-02]

duration: 22min
completed: 2026-05-30
---

# Phase 02 Plan 02: dynamic_effect.rs Extraction Summary

**Extracted ISF uniform helpers, bind group creation, geometry pipelines, and MilkDrop multi-pass pipelines from dynamic_effect.rs into 4 dedicated modules — no behavioral change, all 66 tests pass, cargo check clean**

## Performance

- **Duration:** 22 min
- **Started:** 2026-05-30T14:35:00Z (approx)
- **Completed:** 2026-05-30T14:57:00Z (approx)
- **Tasks:** 5
- **Files modified:** 6 (4 created, 2 modified)

## Accomplishments

- Extracted ISF uniform serialization helpers (align_to, calculate_isf_buffer_size, create_isf_uniform_data) to `src/vis/isf_uniform.rs`
- Extracted bind group creation (recreate_bind_group, recreate_bind_groups_milkdrop) as free functions to `src/vis/bind_group.rs`
- Extracted geometry pipeline factory (6 pipelines: shape_fill/line/point + additive variants) as `GeometryPipelines` struct to `src/vis/geom_pipelines.rs`
- Extracted MilkDrop multi-pass pipelines (decay/warp/composite) as `MilkDropPipelines` struct to `src/vis/milkdrop_pipelines.rs`
- Updated `dynamic_effect.rs` to delegate to extracted modules, removing 718 lines of dead code
- dynamic_effect.rs reduced from 1231 to ~660 lines
- All 66 tests pass, cargo check produces zero warnings

## Task Commits

Each task was committed atomically:

1. **Task 1: Extract ISF uniform helpers** - `26babbb` (chore)
2. **Task 2: Extract bind group creation** - `0580929` (chore)
3. **Task 3: Extract geometry pipeline factory** - `5936a26` (chore)
4. **Task 4: Extract MilkDrop multi-pass pipelines** - `d4ac5d2` (chore)
5. **Task 5: Update dynamic_effect.rs to delegate** - `506e509` (refactor)

## Files Created/Modified

- `src/vis/isf_uniform.rs` (NEW) - ISF uniform alignment/serialization helpers: align_to, calculate_isf_buffer_size, create_isf_uniform_data
- `src/vis/bind_group.rs` (NEW) - Bind group creation free functions: dummy_view_helper, recreate_bind_group, recreate_bind_groups_milkdrop
- `src/vis/geom_pipelines.rs` (NEW) - GeometryPipelines struct with 6 render pipeline fields (shape_fill/line/point + additive)
- `src/vis/milkdrop_pipelines.rs` (NEW) - MilkDropPipelines struct with 3 pipeline fields (decay/warp/composite)
- `src/vis/mod.rs` (UPDATED) - Added `pub mod` and `pub use` declarations for all 4 new modules
- `src/vis/dynamic_effect.rs` (UPDATED) - Reduced from 1231 to ~660 lines, delegates to extracted modules

## Decisions Made

- **Bind groups on DynamicEffect, not MilkDropPipelines:** Warp and composite bind groups stay on DynamicEffect because they are recreated at runtime by bind_audio_texture/bind_textures. The MilkDropPipelines struct holds only the 3 GPU pipelines.
- **Free functions vs &mut self methods:** bind_group.rs exports free functions taking explicit references (device, layout, buffers) and returning bind group values, rather than &mut self methods. This keeps the module decoupled from DynamicEffect.
- **Preserved original usize signatures:** ISF helpers kept usize signatures (not u64 as the plan interface incorrectly stated) to match the original code exactly — behavioral equivalence was the priority.
- **serialize_isf_data stays in DynamicEffect:** This method is called from the VisualEffect trait impl's update() method and accesses self.isf_metadata, so it remains a method on DynamicEffect.

## Deviations from Plan

None — plan executed exactly as written.

## Issues Encountered

- **Task 3 cargo check failed initially** due to mismatched field names in render() — GeometryPipelines struct uses `shape_fill_pipeline` but render() referenced old flat `shape_fill_pipeline` field. Fixed by updating render() to use `self.geom_pipelines.shape_fill_pipeline` etc.
- **Task 4 needed bind group fields on DynamicEffect** — MilkDropPipelines struct originally tried to include warp_bind_group and composite_bind_group, but these are recreated at runtime by bind_audio_texture/bind_textures. Moved them back to DynamicEffect.
- **Task 5 careful retain of serialize_isf_data** — this method was in the second impl DynamicEffect block alongside dead functions, had to keep it while removing recreate_bind_group/recreate_bind_groups_milkdrop, requiring a new impl DynamicEffect block.

## User Setup Required

None — no external service configuration required. Pure code reorganization.

## Next Phase Readiness

- dynamic_effect.rs is now ~660 lines and ready for further work
- The extraction pattern (standalone modules with pub re-exports through mod.rs) can be reused for 02-03 (math_engine.rs splitting)
- Plan 03 (02-03-PLAN.md) should proceed to split math_engine.rs

---
*Phase: 02-big-file-splitting*
*Completed: 2026-05-30*
