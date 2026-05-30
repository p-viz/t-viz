# Phase 5: Multi-Pass Features - Context

**Gathered:** 2026-05-30
**Status:** Ready for planning

<domain>
## Phase Boundary

Unified RenderGraph rendering framework that replaces both the current single-pass and MilkDrop multi-pass paths, with ShaderToy JSON Buffers A-D and ISF multi-pass support implemented on top of the shared framework. Built-in effects (Equaliser Bars, Spectrogram, Glitch) become single-node RenderGraph passes for a unified code path.

Requirements: FEAT-01 (ShaderToy Buffers A-D via MilkDrop pipeline), FEAT-02 (ISF multi-pass via MilkDrop pipeline) — both now served by the new RenderGraph rather than adapting MilkDrop's pipeline directly.

</domain>

<decisions>
## Implementation Decisions

### Architecture: RenderGraph Framework
- **D-01:** Build a general-purpose RenderGraph (pass DAG) abstraction that replaces both the existing single-pass path (fullscreen quad → target_view ping-pong) and the MilkDrop multi-pass path (Decay → Geometry → Warp → Composite). Each shader type declares its passes as nodes in a directed acyclic graph; the framework handles resource management (texture allocation, transitions, scheduling) and pass execution order.
- **D-02:** Each shader type implements its own pass-traversal logic on top of shared RenderGraph resources (texture pool, bind group cache, pipeline layout registry). Type-specific CPU work (e.g., MilkDrop MathEngine warp mesh generation) stays in type-specific traversal code — NOT as general RenderGraph node hooks.
- **D-03:** RenderGraph fully replaces GpuRenderer's internal rendering dispatch. The GpuRenderer still owns device/queue/config and effect registry, but delegates per-frame pass execution to the RenderGraph.

### Buffer Resolution
- **D-04:** All render passes use the main render resolution (from config, default 320x240). No per-buffer custom resolutions. The resolution source will later be switched to the terminal grid size (out of scope for this phase) — the RenderGraph should pull resolution from config to make this transition seamless.

### Per-Shader-Type Pass Semantics
- **D-05 (ShaderToy Buffers A-D):** Each ShaderToy buffer is a RenderGraph pass node. Channel bindings (`inputs` in JSON) define edges between buffer nodes and the final image pass. Buffer-to-buffer communication uses shared textures.
- **D-06 (ISF Multi-Pass):** ISF passes are ShaderToy-like independent pass nodes connected via named texture targets (the `TARGET` field). Same RenderGraph pattern as ShaderToy buffers, with ISF-specific metadata parsing.
- **D-07 (MilkDrop):** MilkDrop's existing 4-pass pipeline (Decay → Geometry → Warp → Composite) becomes a RenderGraph DAG with 4 nodes. MathEngine CPU work (warp mesh gen, geometry evaluation, equation evaluation) runs in MilkDrop's type-specific traversal between node submissions.
- **D-08 (Built-in effects):** Equaliser Bars, Spectrogram, and Glitch become single-node RenderGraph passes. Unified code path — no separate fast path.

### ShaderToy Buffer Feedback
- **D-09:** Dedicated feedback textures for ShaderToy buffers that self-reference via iChannel. When a pass reads its own previous frame output, the RenderGraph allocates a second texture for that pass and ping-pongs between them. This extends to support multiple feedback-capable passes simultaneously.

### Crossfade Integration
- **D-10:** Crossfade becomes a RenderGraph pass node appended to every effect's DAG (a blend pass between the old and new effect outputs). When crossfade is inactive, it's a no-op pass. Everything runs through the same scheduler — no separate crossfade code outside the RenderGraph.

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Requirements & Project Context
- `.planning/REQUIREMENTS.md` — FEAT-01 (ShaderToy Buffers A-D), FEAT-02 (ISF multi-pass)
- `.planning/PROJECT.md` — Project constraints, key decisions, validated/active requirements
- `.planning/ROADMAP.md` § Phase 5 — Success criteria, risks

### Existing Code (MUST-READ for understanding current architecture)
- `src/renderer/gpu.rs` — GpuRenderer: current render target management, crossfade, per-frame dispatch (will be replaced by RenderGraph)
- `src/vis/dynamic_effect.rs` — DynamicEffect: current multi-pass (MilkDrop) and single-pass rendering, `is_multi_pass()` dispatch
- `src/vis/effect_trait.rs` — VisualEffect trait: methods that will be refactored for RenderGraph integration
- `src/renderer/bind_group.rs` — Current bind group creation patterns (shared across pass types)
- `src/vis/milkdrop_pipelines.rs` — MilkDrop multi-pass pipeline definitions (Decay, Warp, Composite)
- `src/vis/geom_pipelines.rs` — Geometry pipeline definitions (custom shapes/waves)
- `src/shaders/shadertoy.rs` — ShaderToy JSON parsing, compatibility checking, current metadata extraction
- `src/shaders/isf.rs` — ISF metadata parsing, existing transpilation (currently single-pass only)
- `src/shaders/loader.rs` — ShaderToy JSON struct definitions (already parses `renderpass[]` and `inputs`)

### State & Accumulated Context
- `.planning/STATE.md` — Prior phase decisions, established patterns (poison recovery, expect conventions, LazyLock regex)
- `.planning/codebase/ARCHITECTURE.md` — System architecture, data flow, component responsibilities
- `.planning/codebase/STACK.md` — Technology stack and dependencies
- `.planning/codebase/INTEGRATIONS.md` — External integration points (none - fully offline)

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- **MilkDrop multi-pass pipeline** (`src/vis/milkdrop_pipelines.rs`): Existing 3-pipeline infrastructure (Decay, Warp, Composite) + geometry pipelines — the pipeline construction patterns and bind group layouts inform the RenderGraph design
- **DynamicEffect** (`src/vis/dynamic_effect.rs`): Existing multi-pass (math_engine.is_some()) and single-pass activation — the type-specific traversal pattern
- **GpuRenderer** (`src/renderer/gpu.rs`): 3 texture pool (render + feedback + intermediate), crossfade state, readback — most of this moves into RenderGraph
- **ShaderToy JSON parser** (`src/shaders/loader.rs`): Already parses `renderpass[]` as Vec, `inputs` with channel/type — extends to parse `outputs` for buffer definitions
- **ISF metadata parser** (`src/shaders/isf.rs`): Already parses `passes[]` with `target` field — currently unused for multi-pass
- **Build group patterns** (`src/renderer/bind_group.rs`): 10 iChannel bindings (0=audio, 1-9=textures), feedback binding, uniform/storage buffer patterns

### Established Patterns
- **On-demand compilation + MRU cache (max 10)** in `EffectRegistry` — RenderGraph integration needs to compile per-type pass DAGs at effect init time
- **Background prefetch** via `std::thread::spawn` for adjacent presets — RenderGraph compilation should happen in prefetch thread
- **Crossfade via old/new effect textures** — becomes a RenderGraph pass node
- **Per-frame uniform updates** via `VisualEffect::update()` — RenderGraph nodes receive per-frame data at traversal time

### Integration Points
- **EffectRegistry** (`src/vis/effect_registry.rs`): Where new effect types get registered; RenderGraph-aware effects need to expose their pass DAG
- **GpuRenderer::render_frame()**: Current entry point for per-frame rendering — RenderGraph replaces the inner dispatch while preserving the outer frame lifecycle
- **Main loop** (`src/main.rs` or orchestrator): Calls `render_frame()` — minimal changes needed if RenderGraph is internal to GpuRenderer
- **HotReloadHandler** (`src/shaders/hot_reload.rs`): Recompilation triggers re-creation of the effect's pass DAG

</code_context>

<specifics>
## Specific Ideas

- **High wave count** to keep each wave manageable — this phase involves significant refactoring across GpuRenderer, DynamicEffect, VisualEffect trait, and all effect types
- **Resolution flexibility**: RenderGraph should pull resolution from config (not hardcode) to ease the future transition to grid-size-based resolution
- **Frequency analysis**: The user mentioned being curious about what works better — a frequency analyzer approach may be explored as a future built-in effect (deferred)

</specifics>

<deferred>
## Deferred Ideas

- **Auto-resolution from TUI grid size**: Future phase to remove 320x240 default and set resolution from terminal grid size. RenderGraph should pull from config to make this transition seamless.
- **Frequency analyzer built-in effect**: User is curious about what works better — could be a future built-in effect. Not in scope for this phase.

</deferred>

---

*Phase: 5-Multi-Pass Features*
*Context gathered: 2026-05-30*
