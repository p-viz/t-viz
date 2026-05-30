# Plan 05-04: ISF Multi-Pass & Screen Blit Summary

**Implemented ISF multi-pass metadata parsing, pass transpilation, target routing, and dual-metadata conflict resolution — all tests pass.**

## Performance

- **Duration:** 15 min
- **Started:** 2026-05-30T19:05:00Z
- **Completed:** 2026-05-30T19:20:00Z
- **Tasks:** 2
- **Files modified:** 3

## Accomplishments

- **ISF Multi-Pass Parser:** Updated `src/shaders/isf.rs` to parse the `PASSES` list and named targets from the JSON metadata section.
- **Transpiler Enhancements:** Implemented individual pass transpilation to WGSL with support for the `PASSINDEX` uniform injection.
- **RenderGraph Targets & Blit:** Handled target routing between ISF passes via `RenderGraph` inputs. Added an automatic screen blit pass (`__screen_blit`) if the final pass outputs to a named target texture, enabling the visualization to display intermediate target outputs in the terminal raw mode.
- **Dual Metadata Resolution:** Addressed a critical bug where ISF shaders with `mainImage` were misidentified as ShaderToy, clearing the ShaderToy metadata fields when ISF metadata is present in `loader.rs`.

## Files Created/Modified

- `src/shaders/isf.rs`
- `src/shaders/loader.rs`
- `src/vis/dynamic_effect.rs`

## Decisions Made

- An extra screen blit pass is automatically appended to the graph if the final shader pass of the preset does not output directly to the backbuffer, ensuring intermediate target outputs are visible on screen.
