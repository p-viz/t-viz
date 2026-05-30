# Phase 5: Multi-Pass Features - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-05-30
**Phase:** 5-Multi-Pass Features
**Areas discussed:** Architecture approach, Buffer resolution, ISF semantics, Feedback handling, Built-in integration, Crossfade, CPU callbacks, Phase scope

---

## Architecture: RenderGraph vs Adapt MilkDrop Pipeline

| Option | Description | Selected |
|--------|-------------|----------|
| Full RenderGraph abstraction | New unified framework replacing both single-pass and MilkDrop multi-pass. Each shader type declares its pass graph. | ✓ |
| Shared plumbing extraction | Extract common texture/rendertarget management into shared helpers. Keep per-type pipeline code separate. | |
| Adapt MilkDrop pipeline directly | Original plan — map ShaderToy buffers onto existing Decay→Geometry→Warp→Composite pipeline. | |

**User's choice:** Full RenderGraph abstraction
**Notes:** The user independently arrived at a RenderGraph-like concept before options were presented. Strong preference for a unified framework that adapts per shader type rather than forcing everything through MilkDrop's fixed pipeline.

## Per-Type Hooks: General vs Type-Specific

| Option | Description | Selected |
|--------|-------------|----------|
| Per-node plugin hooks | RenderGraph nodes support optional callbacks for CPU work like MathEngine. | |
| Type-specific traversal | Each shader type implements own pass-traversal logic on shared RenderGraph resources. | ✓ |

**User's choice:** Type-specific traversal
**Notes:** User noted that since only MilkDrop uses MathEngine, keeping it type-specific avoids unnecessary complexity in the RenderGraph core.

## Buffer Resolution

| Option | Description | Selected |
|--------|-------------|----------|
| Per-buffer resolution | Each pass node declares its own output size. Closer to ShaderToy behavior. | |
| Main resolution only | All buffers share the main render resolution. | ✓ |

**User's choice:** Main resolution only
**Notes:** User mentioned that resolution will eventually come from TUI grid size (future phase), so the RenderGraph should pull from config to make that transition seamless.

## ISF Multi-Pass Semantics

| Option | Description | Selected |
|--------|-------------|----------|
| ISF = ShaderToy-like | ISF passes are independent pass nodes connected via named textures. Same RenderGraph pattern as ShaderToy buffers. | ✓ |
| Research ISF spec | Check ISF spec to confirm pass semantics before deciding. | |

**User's choice:** ISF = ShaderToy-like
**Notes:** User agreed that ISF multi-pass is conceptually equivalent to ShaderToy buffers with named targets.

## ShaderToy Feedback Handling

| Option | Description | Selected |
|--------|-------------|----------|
| Dedicated feedback textures | When a pass self-references, allocate a second texture and ping-pong. | ✓ |
| Reuse existing feedback target | Single shared previous-frame texture (current MilkDrop pattern). | |

**User's choice:** Dedicated feedback textures
**Notes:** User opted for explicit per-pass feedback textures to match ShaderToy semantics and support multiple feedback-capable passes.

## Built-in Effects in RenderGraph

| Option | Description | Selected |
|--------|-------------|----------|
| Single-node RenderGraph passes | Built-ins use the same framework — unified code path. | ✓ |
| Keep separate fast path | Built-ins bypass RenderGraph with existing direct-render path. | |

**User's choice:** Single-node RenderGraph passes
**Notes:** Unified code path was preferred despite minor overhead.

## Crossfade Integration

| Option | Description | Selected |
|--------|-------------|----------|
| RenderGraph passthrough crossfade | Crossfade is a built-in pass node in every effect DAG. | ✓ |
| GpuRenderer-level crossfade | Crossfade runs outside the RenderGraph as it does today. | |

**User's choice:** RenderGraph passthrough crossfade

## MilkDrop CPU Callbacks

| Option | Description | Selected |
|--------|-------------|----------|
| General pre/post node hooks | Any RenderGraph node can register CPU callbacks. | |
| Type-specific traversal | MilkDrop's traversal handles CPU work between pass submissions directly. | ✓ |

**User's choice:** Type-specific traversal
**Notes:** User prefers combining where possible — MathEngine is MilkDrop-only, so no need for general hooks.

## Phase Scope

| Option | Description | Selected |
|--------|-------------|----------|
| Full RenderGraph + multi-pass this phase | Build the RenderGraph framework + implement ShaderToy/ISF multi-pass on top. | ✓ |
| Targeted multi-pass, RenderGraph later | Do ShaderToy/ISF with targeted approach, schedule RenderGraph as future refactor. | |

**User's choice:** Full RenderGraph + multi-pass this phase
**Notes:** User wants high wave count to keep each wave manageable given the scope.

---

## Deferred Ideas

- **Auto-resolution from TUI grid size**: Future phase to remove hardcoded 320x240 default
- **Frequency analyzer built-in effect**: User curious about what works better — potential future built-in
