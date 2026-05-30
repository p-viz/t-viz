---
phase: 06
plan: 01
type: execute
wave: 1
depends_on: []
files_modified:
  - README.md
requirements:
  - DOCS-01
autonomous: true
---

<objective>

Update README.md to accurately describe the current feature set, fixing all identified issues (typos, missing features, outdated descriptions).

</objective>

<read_first>

- `README.md` — Current state with known issues
- `AGENTS.md` — Stack section for complete CLI flag reference
- `.planning/phases/06-documentation/06-RESEARCH.md` — Full audit findings

</read_first>

<tasks>

## Task 1: Fix title and spelling errors

<action>

Fix two blocking errors in README.md:
1. Line 1: Change `t-vis` to `t-viz`
2. Line 9: Change `Spectrgram` to `Spectrogram`

</action>

<acceptance_criteria>

- `grep -n "^# t-vi" README.md` returns `1: # t-viz: Terminal Audio Visualizer`
- `grep -n "Spectrgram" README.md` returns no matches (0 lines)

</acceptance_criteria>

## Task 2: Update built-in effects description

<action>

Line 9 currently says: `**GPU Effects** — 2 WGSL shader effects (Equaliser Bars and Spectrgram) via wgpu 22`

Replace with accurate description listing all 3 built-in effects:
`**GPU Effects** — 3 built-in WGSL shader effects via wgpu 22: Equaliser Bars, Spectrogram, Glitch`

Also ensure the Features section mentions multi-pass rendering support added in Phase 5. Add to the feature list after the Shader Ecosystem line:
`- **Multi-Pass Rendering** — ShaderToy Buffers A-D and ISF multi-pass via RenderGraph pipeline`

</action>

<acceptance_criteria>

- `grep -E "Equaliser Bars.*Spectrogram.*Glitch" README.md` returns 1 match
- `grep -i "multi-pass\|RenderGraph" README.md` returns at least 1 match
- `grep -c "2 WGSL shader effects" README.md` returns 0

</acceptance_criteria>

## Task 3: Add complete CLI reference table

<action>

After the Usage section, add a complete CLI reference table. Based on AGENTS.md stack section:

```markdown
## CLI Reference

| Arg | Type | Default | Description |
|-----|------|---------|-------------|
| `PATH` | Positional | optional | Audio file, folder, or `.m3u` playlist |
| `--gain` | f32 | 1.0 | FFT bin gain multiplier |
| `--resolution` | string | 320x240 | Render resolution |
| `--grid` | string | auto-detect | Character grid size |
| `--transition-speed` | string | standard | slow/standard/fast crossfade |
| `--refresh-rate` | u32 | 60 | Terminal output FPS (10-60) |
| `--preset` | string | presets/ | Preset directory or file |
| `--no-builtins` | bool | false | Skip built-in presets |
| `--preset-interval` | u64 | 60 | Preset auto-advance seconds |
| `--dev-mode` | bool | false | Hot-reload + error shaders |
```

</action>

<acceptance_criteria>

- `grep -A20 "CLI Reference" README.md | grep -c "^|"` returns 11 (table with header + 10 rows)
- `grep -E "\-\-gain|\-\-resolution|\-\-grid|\-\-refresh-rate|\-\-dev-mode" README.md` returns matches for all flags

</acceptance_criteria>

## Task 4: Update Shader Ecosystem mention

<action>

Line 11 currently says: `**Shader Ecosystem** — Load Shadertoy and ISF GLSL shaders and MilkDrop .milk presets.`

Update to accurately reflect all supported formats including native WGSL and JSON:
`**Shader Ecosystem** — Load native WGSL (.wgsl), ShaderToy GLSL (.glsl), ISF (.fs/.vs), MilkDrop (.milk), and ShaderToy JSON (.json) presets`

</action>

<acceptance_criteria>

- `grep -E "\.wgsl.*\.json|ShaderToy JSON" README.md` returns at least 1 match
- `grep "MilkDrop.*presets" README.md` returns 1 match

</acceptance_criteria>

</tasks>

<verification>

1. Read README.md and verify no blocking typos remain
2. Run `cargo run -- --help 2>&1 | head -30` and compare output against documented CLI flags
3. Verify all 3 built-in effect names appear: Equaliser Bars, Spectrogram, Glitch

</verification>

<success_criteria>

- [ ] Title is "t-viz" not "t-vis"
- [ ] "Spectrogram" spelled correctly throughout
- [ ] All 3 built-in effects listed
- [ ] CLI reference table with all 9+ flags present
- [ ] ShaderToy JSON format mentioned
- [ ] Multi-pass rendering documented

</success_criteria>

---
phase: 06
plan: 02
type: execute
wave: 1
depends_on: []
files_modified:
  - docs/DEVELOPMENT.md
requirements:
  - DOCS-02
autonomous: true
---

<objective>

Update DEVELOPMENT.md to reflect the current project structure and all supported preset formats, ensuring preset authors have accurate guidance.

</objective>

<read_first>

- `docs/DEVELOPMENT.md` — Current state with known issues
- `AGENTS.md` § architecture — Current module breakdown from Phase 2 splitting
- `src/` directory listing — Verified source tree structure

</read_first>

<tasks>

## Task 1: Update project structure

<action>

Replace the outdated project structure in DEVELOPMENT.md (lines 13-22) with the current structure reflecting Phase 2 splitting:

```markdown
### Project Structure

```
t-viz/
├── Cargo.toml              # Rust project manifest
├── build.rs                # Preset directory copy during build
├── src/
│   ├── main.rs             # Binary entry point, main loop
│   ├── lib.rs              # Library exports for testing
│   ├── audio/              # Audio engine: loader, player, scan, seek
│   ├── config/             # CLI parsing, settings
│   ├── controls/           # Keyboard input, terminal
│   ├── engine/             # Engine orchestration, state machine
│   ├── fft/                # FFT analysis: processor, bands, features
│   ├── renderer/           # GPU rendering: GpuRenderer, RenderGraph, pipelines
│   ├── shaders/            # Transpilation: GLSL→WGSL, ISF, MilkDrop, MathEngine
│   ├── transport/          # Terminal output: CharGrid, glyphs, capabilities
│   └── vis/                # Visual effects: built-ins, DynamicEffect, registry
├── docs/
│   ├── DEVELOPMENT.md      # This file
│   └── COMPATIBILITY.md    # Preset compatibility guide
├── presets/                # Built-in and user shaders
│   ├── *.wgsl             # Native WGSL presets
│   ├── *.glsl             # ShaderToy GLSL presets
│   ├── *.json             # ShaderToy JSON (multi-pass)
│   ├── *.fs / *.vs         # ISF presets
│   └── *.milk             # MilkDrop presets
└── shader-errors.log       # Generated: shader incompatibility errors
```

</action>
```

</action>

<acceptance_criteria>

- `grep -A30 "Project Structure" docs/DEVELOPMENT.md | grep -c "^│"` returns 15+ lines showing tree structure
- `grep "src/renderer/render_graph.rs" docs/DEVELOPMENT.md` returns 1 match (shows RenderGraph exists)

</acceptance_criteria>

## Task 2: Update preset format list

<action>

Update the "Format Requirements" section (line 131-143) to include all supported formats:

Current text mentions only `.glsl`. Add all formats:

```markdown
## Supported Preset Formats

t-viz supports multiple preset formats:

| Format | Extension | Description |
|--------|-----------|-------------|
| Native WGSL | `.wgsl` | Direct WGSL shader (no transpilation) |
| ShaderToy GLSL | `.glsl`, `.frag` | ShaderToy-style GLSL transpiled to WGSL |
| ShaderToy JSON | `.json` | Multi-pass ShaderToy export with Buffers A-D |
| ISF | `.fs`, `.vs` | Interactive Shader Format with metadata |
| MilkDrop | `.milk` | Legacy MilkDrop preset (HLSL→GLSL→WGSL) |

Each format has specific requirements documented in [COMPATIBILITY.md](COMPATIBILITY.md).
```

</action>

<acceptance_criteria>

- `grep -E "\.wgsl|JSON|ISF|\.milk" docs/DEVELOPMENT.md` returns at least 4 format mentions
- `grep "Format Requirements" docs/DEVELOPMENT.md` returns 1 match

</acceptance_criteria>

## Task 3: Document --dev-mode for shader debugging

<action>

In the "Shader Development Workflow" section, add information about --dev-mode:

After line 30 (hot-reload description), add:

> **Using --dev-mode:** Run `cargo run --release -- <audio> --dev-mode` to enable shader hot-reload debugging. In dev mode, failed shader compilations show detailed error information in the info bar and shader-errors.log is updated more frequently.

Also update the debug tip about error log to mention --dev-mode:
`RUST_LOG=debug cargo run --release -- <audio> --dev-mode` for verbose shader loading output.

</action>

<acceptance_criteria>

- `grep -i "dev-mode" docs/DEVELOPMENT.md` returns at least 2 mentions
- `grep "hot-reload" docs/DEVELOPMENT.md` returns 2+ mentions

</acceptance_criteria>

</tasks>

<verification>

1. Compare project structure tree in docs/DEVELOPMENT.md against `ls -la src/`
2. Verify all preset format extensions appear in the docs
3. Run `cargo run --release -- --help` and confirm --dev-mode appears

</verification>

<success_criteria>

- [ ] Project structure matches current src/ layout
- [ ] All 5 preset formats documented (.wgsl, .glsl, .json, .fs/.vs, .milk)
- [ ] --dev-mode documented
- [ ] Hot-reload workflow described accurately

</success_criteria>

---
phase: 06
plan: 03
type: execute
wave: 1
depends_on: []
files_modified:
  - docs/COMPATIBILITY.md
requirements:
  - DOCS-03
autonomous: true
---

<objective>

Update COMPATIBILITY.md to accurately document ShaderToy multi-pass and ISF multi-pass support, removing obsolete "fallback" language from Phase 5's RenderGraph implementation.

</objective>

<read_first>

- `docs/COMPATIBILITY.md` — Current state with obsolete "Multipass Fallback" section
- `.planning/phases/05-multi-pass-features/05-*-SUMMARY.md` — Phase 5 implementation details
- `src/renderer/render_graph.rs` — RenderGraph implementation (for accuracy verification)

</read_first>

<tasks>

## Task 1: Rewrite ShaderToy JSON multi-pass section

<action>

Replace the obsolete "ShaderToy JSON Format Support" section (lines 183-190) which describes the fallback workaround. The current text says:

> "Multipass Fallback (Robust Visuals): Since the terminal visualizer engine executes a single-pass rendering of the 'image' pass (ignoring 'Buffer A-D' passes)... the active audio texture view is bound to all 10 iChannel slots..."

Replace with accurate Phase 5 multi-pass documentation:

```markdown
## ShaderToy JSON Format Support

The visualizer supports ShaderToy's native JSON format exported from the ShaderToy API. This format encapsulates multiple render passes (e.g., `Image`, `Buffer A`, `Buffer B`, `Buffer C`, `Buffer D`, `Common`) and input texture/audio channel bindings.

**Multi-Pass Rendering (Phase 5):** Unlike earlier versions, the RenderGraph pipeline fully supports ShaderToy multi-pass presets:

1. **Buffer Passes A-D:** Each buffer is executed as a separate render pass in the correct dependency order. Feedback textures are allocated for buffers that sample their own output.
2. **Common Pass:** Helper code from the "common" pass is automatically prepended to each pass that uses it.
3. **Pass Ordering:** The renderer automatically determines correct execution order from input/output dependencies in the JSON.
4. **Audio Binding:** Inputs of type `music`, `musicstream`, or `mic` are dynamically detected and mapped to the audio texture channel.

**Preset Name Tagging:** To prevent cache collisions, loaded `.json` presets have `(JSON)` appended to their display name (e.g., `boringuna (JSON)`).
```

</action>

<acceptance_criteria>

- `grep -A5 "Multi-Pass Rendering" docs/COMPATIBILITY.md | grep "Phase 5"` returns 1 match
- `grep -i "fallback\|ignoring.*Buffer" docs/COMPATIBILITY.md` returns 0 matches (old workaround language removed)
- `grep "Buffer A.*Buffer B" docs/COMPATIBILITY.md` returns 1 match

</acceptance_criteria>

## Task 2: Verify ISF multi-pass documentation is accurate

<action>

Review lines 71-83 describing ISF multi-pass support. Verify these claims are accurate after Phase 5:

- "Supports multi-pass shaders with dynamic PASSINDEX evaluation" — verify this works
- "Global Initializer Relocation" — verify this still works as described

If accurate, add a note indicating this is fully implemented:

After line 82, add:
> **Implementation Note:** ISF multi-pass support was fully implemented in Phase 5 via the RenderGraph pipeline. All PASSINDEX routing and target texture handling works correctly.

If any claims are inaccurate, fix them to match the implementation.

</action>

<acceptance_criteria>

- `grep "PASSINDEX" docs/COMPATIBILITY.md` returns 2+ mentions
- `grep "Phase 5" docs/COMPATIBILITY.md` returns at least 1 mention of RenderGraph/ISF

</acceptance_criteria>

## Task 3: Add note about MilkDrop 4-pass pipeline

<action>

In the MilkDrop section (lines 86-104), the description of the 4-pass pipeline (Warp → Composite) is accurate. However, add a note that Phase 5 ported this to the RenderGraph:

After line 103, add:
> **RenderGraph Integration (Phase 5):** The MilkDrop multi-pass pipeline was ported to the unified RenderGraph framework in Phase 5, ensuring consistent scheduling and resource management across all shader types.

</action>

<acceptance_criteria>

- `grep "RenderGraph" docs/COMPATIBILITY.md | grep -i "milkdrop\|phase 5"` returns 1 match
- MilkDrop section still describes Decay→Warp→Composite pipeline correctly

</acceptance_criteria>

</tasks>

<verification>

1. Read the rewritten ShaderToy JSON section and verify it accurately describes multi-pass behavior
2. Run a ShaderToy JSON preset (if available in presets/) and verify it renders with buffer passes
3. Run an ISF multi-pass preset and verify PASSINDEX works correctly

</verification>

<success_criteria>

- [ ] "Multipass Fallback" language removed from ShaderToy JSON section
- [ ] Phase 5 RenderGraph implementation documented
- [ ] Buffer A-D support explicitly documented
- [ ] ISF multi-pass documented as fully implemented
- [ ] No obsolete claims about single-pass rendering

</success_criteria>