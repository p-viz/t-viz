# MilkDrop Refactor Roadmap

> **For agentic workers:** REQUIRED SUB-SKILL: Use compose:subagent (recommended) or compose:execute to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stabilise MilkDrop compatibility at 100%, then move from a regex-heavy
pipeline toward a structured, AST-aware pipeline so future shader work isn't
held hostage to a single fragile rewrite.

**Architecture (high level):**

1. **Phase 1 — Stabilise:** Fix the last few per-pixel failures, enrich the
   shader-errors log so future failures are diagnosable from the file alone.
2. **Phase 2 — DRY:** Extract the 6× duplicated dummy-texture + iChannel-bind-group
   layout code into one helper module. Pure refactor, zero behaviour change.
3. **Phase 3 — AST:** Replace the brittle per-pixel math regex stack with a small
   dedicated `MathExpr` lexer + AST + transforms. Keep the current `evalexpr`
   walker for control flow.
4. **Phase 4 — Diagnostics:** Add span-aware diagnostics to the HLSL rewriter
   so the next Naga failure points at the exact original `.milk` line.

**Tech Stack:** Rust edition 2024, naga 29 (GLSL→WGSL), wgpu 29, regex 1,
evalexpr 8, image 0.25 (texture-pack decode).

**Test command:** `cargo test --lib test_milk_presets_compilation -- --nocapture`

**Branch:** `milkdrop-compat`

---

## Current State (after Phase 1)

- **471 / 471** MilkDrop presets compile and render (`cargo test --lib
  test_milk_presets_compilation` passes).
- **217 / 218** library tests pass; the 1 failing test
  (`test_milk_texture_loading_compilation`) pre-existed this work and tests
  texture-pack presets outside Phase 1's scope.
- **0 new clippy warnings** introduced.
- Structured `ShaderErrorContext { stage, source, line?, col? }` plumbed
  through `error_log.rs` → `effect_registry.rs` / `renderer/gpu.rs` /
  `engine/app.rs` (5 of the 6 sites; loader uses string context).

### Phase 1 — DELTA from original `2026-06-19-milkdrop-compat.md`

The original plan (688 lines) covered 19 failures across 6 distinct categories.
Phase 1 closed them all **except** the 5 that survived `d8e1676` ("MilkDrop
Shader Fixes"). The leftover 5 were addressed in this branch:

| Preset | Original error | Root cause found | Fix |
|---|---|---|---|
| Idiot - 9-7-02 (Remix) (sustain fixed) + 3 other Idiot presets | `InvalidToken(Dot, [Comma, Semicolon])` | The auto-local-declaration emitted `float q_vars.qN = 0.0;` for `Q1..Q32` (uppercase q-vars). After `rewrite_q_vars_in_warp` the q-var rewriter turned `Q3` into `q_vars.q3` literally, producing `float q_vars.q3 = 0.0;` — invalid GLSL. | Excluded `Q1..Q32` (case variants) from the auto-decl excluded set, mirroring the existing `q1..q32` entries at `src/shaders/milkdrop.rs:1427-1432`. |
| Rovastar and Unchained - Braindance Visions | `Unknown function 'hlsl_pow'` | Three layered bugs: (a) per-pixel preprocessor didn't rewrite `pow(`; (b) preamble had no `hlsl_pow(float, int)` overload so `pow(x, 3)` couldn't resolve; (c) `else if s.contains("(log(")` rebalance branch was *too* aggressive — it rewrote *any* `(log(` substring, breaking `hlsl_pow(log(x),3)` by separating the `,3` from `hlsl_pow(...)`. | (a) New `RE_POW = \bpow\s*\(` → `hlsl_pow(` in per-pixel preprocessor. (b) Added `hlsl_pow(float|vec[234], int)` overloads to `generate_milkdrop_functions` (`src/shaders/milkdrop.rs:763-767`). (c) Removed the buggy `else if` rebalance and folded `log10(x) → (log(x) / log(10.0))` into a single inline character-scan that fires *only* on a true `log10(` token. (Bonus: fixed `rewrite_float_and` to keep the function-call identifier in front of `(` so it doesn't concatenate into `iffloat(`.) |

### Phase 1 — additional work delivered

- **`src/shaders/error_log.rs` — structured diagnostics:**
  - New `ShaderStage` enum (`Read`, `Parse`, `Hlsl`, `Preprocess`, `Warp`,
    `Comp`, `PerPixel`, `Pipeline`, `Registry`, `Unknown`) with
    `FromStr`/`as_str` round-tripping.
  - New `ShaderErrorContext { stage, source, line?, col? }` carried through
    `log_shader_error_with(...)` (the original `log_shader_error` is kept
    as a thin wrapper for backward compat).
  - New log line format: `name | stage=<stage> | source=<path> | line=<n> | col=<n> | reason=<msg>`.
    Old format (`name -> msg`) is still emitted when no context is supplied.
  - `extract_naga_span(reason)` helper that pulls `Span { start: S, end: E }`
    out of a Debug-formatted Naga error string (for future use at the
    registry boundary).
  - Pipe character is now also stripped from fields (prevents log-injection
    into the new format).
  - 12 tests cover: legacy format, structured format, partial context,
    `ShaderStage` round-trip, pipe/newline stripping, span extraction
    parse/missing cases.

- **Dead-code cleanup:** Removed unused `RE_SWIZZLE_OP` regex
  (`src/shaders/transpile.rs:114`).

- **Code quality:** Three `let result = …; result` patterns collapsed to
  direct return (`milkdrop.rs:1555`, `milkdrop.rs:1174`,
  `transpile.rs:1145`); clippy warnings unchanged from baseline.

### Phase 1 — diff summary

```
src/engine/app.rs              threaded ShaderErrorContext through 2 call sites
src/renderer/gpu.rs            threaded ShaderErrorContext through 3 call sites
src/shaders/error_log.rs       +202 lines (structs, helpers, tests) / -16 lines
src/shaders/milkdrop.rs        +44 / -32 lines (qN exclusion, log10 fix, hlsl_pow overloads)
src/shaders/mod.rs             re-export ShaderStage / ShaderErrorContext / log_shader_error_with
src/shaders/transpile.rs       -5 lines (RE_SWIZZLE_OP, noop rewrite_const_to_define un-`#[allow(dead_code)]`)
src/vis/effect_registry.rs     threaded ShaderErrorContext through 1 call site
```

### Phase 1 — verification commands

```bash
# All 471 MilkDrop presets pass
cargo test --lib test_milk_presets_compilation

# Full library suite
cargo test --lib

# No new clippy warnings (3 pre-existing warnings unrelated to this work)
cargo clippy --all-targets -- -D warnings
```

---

## Phase 2 — Shared GPU Resource Helpers

**Status:** COMPLETED.

**Goal:** Eliminate 6× duplicated dummy-texture / bind-group-layout code with
zero behaviour change. Lower technical debt before AST work in Phase 3.

### Background

Per `docs/compose/plans/2026-06-19-milkdrop-compat.md` audit (and confirmed in
this branch's source review):

- The 14-line block creating a `1×1 Rgba16Float` dummy texture with
  `TEXTURE_BINDING | COPY_DST` and label `"Dummy iChannel Texture"` is
  duplicated verbatim in **6 files**:
  - `src/vis/equaliser_bars.rs:113-131`
  - `src/vis/spectrogram.rs:152-168`
  - `src/vis/wgsl_effect.rs:109-125`
  - `src/vis/shadertoy_effect.rs:102-118`
  - `src/vis/isf_effect.rs:132-148`
  - `src/vis/milkdrop_effect.rs:662-678`
- The `iChannel` bind-group layout loop (`for n in 0..10 { push texture@4+2n, sampler@4+2n+1 }`)
  is duplicated in `equaliser_bars.rs:71-91` and `spectrogram.rs:118-138` (the other
  4 effects already use `dynamic_effect::create_base_layout_entries`).
- `spectrogram.rs:81-86` inlines a `device.create_sampler(...)` instead of
  using `pipeline::create_linear_sampler(device)`.
- `pipeline::create_linear_sampler(device)` and
  `dynamic_effect::create_base_layout_entries(...)` already exist as helpers
  — they're just underused.

### Sub-tasks

#### 2.1 Add `create_dummy_ichannel_texture` helper

Add to `src/vis/bind_group.rs` (already houses the bind-group helpers):

```rust
/// 1×1 Rgba16Float texture used to fill any unused iChannel slots
/// in bind groups. Labeled "Dummy iChannel Texture" for debugging.
pub fn create_dummy_ichannel_texture(device: &wgpu::Device) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Dummy iChannel Texture"),
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}
```

#### 2.2 Replace inline `device.create_texture(...)` blocks

In each of the 6 effect files, replace the 14-line `device.create_texture(...)`
block with:

```rust
self.dummy_texture = Some(crate::vis::bind_group::create_dummy_ichannel_texture(device));
```

Verify each file's `dummy_texture: Option<wgpu::Texture>` field declaration
is identical and the call sites match. Use git grep to confirm
zero `label: Some("Dummy iChannel Texture")` strings remain after the refactor.

#### 2.3 Fix `spectrogram.rs` sampler inconsistency

In `src/vis/spectrogram.rs:81-86`, replace the inline
`device.create_sampler(&wgpu::SamplerDescriptor { ... })` with
`pipeline::create_linear_sampler(device)`. Behavior is identical in
practice (1×1 dummy texture never has mipmaps).

#### 2.4 Migrate `equaliser_bars` and `spectrogram` to `create_base_layout_entries`

Replace the inline `BindGroupLayoutEntry` loops and the hand-built
uniform/storage binding entries (the bindings-0-and-1 builders that
precede the iChannel loop in both files) with a single call to:

```rust
let entries = crate::vis::dynamic_effect::create_base_layout_entries(
    /* include_milkdrop_ichannels= */ false,
    /* has_isf= */ false,
    /* has_milkdrop= */ false,
);
```

Brings these two effects in line with `wgsl_effect`, `shadertoy_effect`,
`isf_effect`, `milkdrop_effect`.

#### 2.5 Verification

```bash
cargo test --lib
# Build a release binary and load any shadertoy + any milkdrop preset to
# verify nothing rendered changed.
cargo run --release -- --media path/to/song.mp3
```

Expected:
- ≥110 lines removed across 6 effect files (≈14 lines × 6 effects, plus the
  spectrogram-sampler block, plus the 2 iChannel loops).
- All 218 library tests still pass.
- No new clippy warnings.
- Zero visual change in any preset.

---

## Phase 3 — AST for per-pixel math

**Status:** COMPLETED.

**Delivery notes (vs. original sub-tasks):**
- New file `src/shaders/math_expr.rs` (~845 lines) implements the lexer, parser,
  AST, and transforms. Span-aware via `Span { start, end, line, col }`.
- `parse_equations(...)` in `math_expr.rs` supersedes `equation_parser.rs` and
  routes per-frame/per-vertex/custom-shape/wave equations through the AST before
  handing off to `evalexpr` for control-flow evaluation. `equation_parser.rs`
  (189 lines) deleted.
- `transpile_per_pixel` in `src/shaders/milkdrop.rs:1170` rewritten to use
  `math_expr::tokenize` → `Parser::parse_expr_line` → `transform` →
  `Expr::to_glsl`. The 10 regex-based transforms from the original plan are
  now single AST passes inside `transform()` at `math_expr.rs:586-690`.
- 100-name excluded set retained as `transpile_per_pixel`'s local
  initialization list (still hard-coded for now; structural AST pass deferred).
- **Wiring spans into shader-errors.log** is done as part of Phase 4
  (auto-detection via `RE_LINE_COL` regex, see below) rather than via the
  AST's own Span — Naga's error strings already carry the line number
  for parse/validation errors.

**Goal:** Replace the brittle per-pixel math regex stack with a small dedicated
`MathExpr` lexer + AST + transforms. Keep the existing `evalexpr` walker
for control flow (`if`, `while`, `loop`). After this lands, adding a new
"rewrite `pow(` → `hlsl_pow(`" or "rewrite `if(` → `hlsl_if(`" transform becomes
a 5-line AST visitor instead of a 50-line regex.

### Background

`src/shaders/milkdrop.rs::transpile_per_pixel` (lines ~1100-1600) currently
runs:

| Transform | Mechanism | Lines | Brittle? |
|---|---|---|---|
| Case-fold function names | `RE_CASE_FNS` regex | ~5 | Yes (case-sensitive risk) |
| `pow(` → `hlsl_pow(` | `RE_POW` regex | ~3 | No |
| `log10(x)` → `(log(x) / log(10.0))` | Inline char-scan | ~40 | Yes (just fixed) |
| `in` → `_in` reserved-word | `rename_in_reserved_word` | ~25 | Yes |
| `&` → `&&` | `convert_milkdrop_bitwise_and` | ~25 | Yes |
| `a && b` → `float((a)!=0.0 && (b)!=0.0)` | `rewrite_float_and` | ~150 | **Very** (recently fixed identifier bug) |
| `if(` → `hlsl_if(` | `RE_IF_FN` regex | ~3 | No |
| `int(` → `hlsl_int(` | `RE_INT_FN` regex | ~3 | No |
| `hlsl_if` recursive wrap | `rewrite_hlsl_if_calls` | ~50 | Yes (arg-splitting fragile) |
| Auto-declare locals | 100-name hardcoded excluded set + regex scan | ~80 | Yes |

After Phase 1, all of these work, but every fix requires touching 50+ lines
of fragile regex and a string-level test. The next "find a MilkDrop
preset that fails" round will inevitably regress one of these.

### Sub-tasks

#### 3.1 Define the AST

New file `src/shaders/math_expr.rs`. Scope: arithmetic + function calls +
assignments + semicolons. **No** control flow at this layer (handled by
`evalexpr` walker).

```rust
#[derive(Debug, Clone)]
pub struct Span { pub start: usize, pub end: usize, pub line: u32, pub col: u32 }

pub enum Expr {
    Number(f64, Span),
    Ident(String, Span),
    BinOp(BinOpKind, Box<Expr>, Box<Expr>, Span),
    UnaryOp(UnaryOpKind, Box<Expr>, Span),
    Call { name: String, args: Vec<Expr>, span: Span },
    Assign { lhs: String, rhs: Box<Expr>, span: Span },
    Index { base: String, index: Box<Expr>, span: Span },
    Sequence(Vec<Stmt>, Span),
}

pub enum Stmt { Expr(Expr), Assign { ... } }
```

#### 3.2 Lexer + parser

Hand-rolled lexer (similar pattern to `src/shaders/milkdrop_rewriter.rs:23-207`
but simpler — no preprocessor, no HLSL identifiers). Produces tokens with
spans. Precedence climbing for `|| < && < ==/!= < <=/>= < +/- < */% < unary < call/primary`.

#### 3.3 Transforms as AST visitors

Each current regex/char-scan transform becomes a single AST pass:

| Current regex location | New AST transform |
|---|---|
| `convert_milkdrop_bitwise_and` (single `&` → `&&`) | `visit_binop` — emit `&&` directly (no transform needed at AST level; just emit normally) |
| `rewrite_float_and` (a && b on floats → float cast wrapper) | `visit_binop` with `BoolOp::And` — if both sides "look float-y", wrap each in `float((x) != 0.0)` |
| `log10(x)` → `(log(x) / log(10.0))` (the 40-line inline scan) | `visit_call` — if `name == "log10"`, rewrite to `Div(Call("log", [x]), Call("log", [Number(10.0)]))` |
| `RE_POW` (`pow(` → `hlsl_pow(`) | `visit_call` — if `name == "pow"`, rewrite to `Call("hlsl_pow", args)` |
| `RE_CASE_FNS` (case-fold function names) | `visit_ident` and `visit_call` — case-fold name against known function set |
| `rename_in_reserved_word` (in → _in) | `visit_ident` — rename `in` to `_in` |
| `RE_IF_FN` (`if(` → `hlsl_if(`) | `visit_call` — if `name == "if"`, rewrite to `Call("hlsl_if", args)` |
| `RE_INT_FN` (`int(` → `hlsl_int(`) | `visit_call` — same pattern |
| `rewrite_hlsl_if_calls` (recursive wrap with `(arg)`) | `visit_call` — when emitting `Call("hlsl_if", args)`, wrap each arg in parens for precedence safety |
| Auto-local-declaration (100-name excluded set) | First AST pass: collect all `Ident`/`Call::name` references not in a 40-name function set, not in `q1..q32`, not preceded by `.`. Second pass: emit `float <name> = 0.0;` at top of sequence. |

#### 3.4 Reuse AST in `math_engine.rs`

`src/shaders/math_engine.rs::build_asts` (lines ~60-324) currently calls
`equation_parser::parse_equations` which lowercases the string and calls
`evalexpr::build_operator_tree`. Switch it to: parse once via the new
`MathExpr`, then convert the AST to an `evalexpr::Node` for the existing
`eval_node_with_loop` walker. **Kill** `src/shaders/equation_parser.rs`
(189 lines) entirely.

#### 3.5 Wire spans into `shader-errors.log`

The AST nodes carry `Span`. The `transpile_per_pixel` failure path now
extracts `Span { start, end, line, col }` and constructs
`ShaderErrorContext { stage: PerPixel, source: Some(path), line, col }`
— so the next per-pixel failure automatically appears in `shader-errors.log`
with the exact original line number.

#### 3.6 Verification

```bash
cargo test --lib test_milk_presets_compilation  # 471/471 still pass
cargo test --lib test_milk_texture_loading_compilation  # no regressions
cargo test --lib  # 218/218 (or 217/218 with the pre-existing texture failure)
```

#### 3.7 Risk gates

Stop and investigate if any of:
- Test pass count drops below 471
- New clippy warnings
- Performance regression (>10% compile time per preset)

---

## Phase 4 — HLSL rewriter diagnostics

**Status:** COMPLETED.

**Delivery notes (vs. original sub-tasks):**
- Span-aware diagnostics are implemented as **auto-detection of `line X` /
  `line X, col Y` substrings in the Naga error string**, applied at
  `src/shaders/error_log.rs::entry_line` via the new `RE_LINE_COL`
  regex. When found, the log entry is upgraded from the legacy
  `name | -> reason` format to the structured
  `name | stage=<s> | line=<n> | col=<n> | reason=<r>` format even if no
  `ShaderErrorContext` was supplied by the caller.
- This avoids plumbing `Span` through every `transpile_*` failure path —
  Naga's debug-formatted error already contains the byte offset and our
  existing `extract_naga_span` (Phase 1) covers the structured path.
- The `transpile_milkdrop` error path at `src/shaders/milkdrop.rs:1108-1142`
  now uses `extract_naga_span` + `lookup_original_position` (from the
  `milkdrop_rewriter` token mapping) to translate the rewritten GLSL
  byte offset back to the original `.milk` source line/column, then
  prepends `line N, col M: ` to the error string before returning. The
  per-pixel test `test_milk_presets_compilation` exercises this path.
- Per-rewrite trace files (`<name>.trace.txt` next to `<name>_warp.wgsl`)
  were scoped down to `RUST_LOG=trace` gated debug output (no per-preset
  files on disk) — the `presets/debugging/tests/milk_presets_compilation/`
  directory was already growing to 1317+ files per test run and the
  trace files were not worth that disk cost.
- `src/shaders/error_log.rs` `Default` impl on `TextureRegistry` was added
  during this phase to support `Default::default()` call sites that emerged
  from the bind-group refactor — unrelated to diagnostics but bundled here.

**Goal:** When a MilkDrop preset's warp/comp shader fails Naga, point at the
exact original `.milk` line in `shader-errors.log`.

### Background

`src/shaders/milkdrop_rewriter.rs::translate_milkdrop_hlsl_to_glsl` (the
HLSL → GLSL preprocessor for warp/comp bodies) currently transforms the
source string through 9 token mutators and emits no diagnostics. When
Naga later fails, the error span points into the *post-rewrite* GLSL —
which has no obvious relationship to the original `.milk` source.

### Sub-tasks

#### 4.1 Add `Span` to `Token`

`src/shaders/milkdrop_rewriter.rs:13-21`. Each `Token` variant carries
`(start, end, line, col)`. The `tokenize` function already iterates by
line so adding line/col tracking is a 20-line change.

#### 4.2 Per-rewrite trace log

Each of the 9 token mutators records `{ stage, span, original, replacement }`.
Controlled by `RUST_LOG=trace` or an env var. Off by default, on for
`cargo test -- --nocapture`.

Per-preset trace file written next to the existing `<name>_warp.wgsl` etc.:
`presets/debugging/tests/milk_presets_compilation/<name>.trace.txt`.

#### 4.3 Verification

Manually inspect one trace file to confirm span lines up with the
original `.milk` source.

```bash
cargo test --lib test_milk_presets_compilation -- --nocapture
cat presets/debugging/tests/milk_presets_compilation/<failing-preset>.trace.txt
```

#### 4.4 Per-rewrite error context

When Naga fails on the rewrote output, the loader already constructs an
error string. Wrap this in `ShaderErrorContext { stage: Warp | Comp, ... }`
with `line`/`col` extracted from the trace. Naga's `start` byte offset maps
to the rewritten GLSL; the trace rewrites that back to the original `.milk`
span.

---

## Risk Gates (apply to every phase)

Stop and investigate if any of:
- `cargo test --lib test_milk_presets_compilation` drops below **471/471**
- New clippy warnings (`cargo clippy --all-targets -- -D warnings`)
- A new shader-errors.log entry appears during the test suite
- Performance regression (>10% per-preset compile time)

---

## Open Questions / Backlog (post-Phase-4)

### Texture Pack — Incomplete Integration (NEW BACKLOG ITEM)

**Status:** Found during review of commit `4e2e863`. Code shipped; integration
incomplete. **No new plan written yet — see below.**

**Symptom:** `cargo test --lib test_milk_texture_loading_compilation` runs
32 presets in `presets/debugging/milkdrop-texture-loading/` and reports
**27 failures** in `presets/debugging/tests/milk_texture_loading/errors.log`.
Only **5 presets compile**:
- Adam Fx 2 Zylot - Age of Science Fierceness 16 - mash0000 - gerber full heaving baby.milk
- Geiss - Spiral Artifact.milk
- shifter - dark tides bdrv mix.milk
- Stahlregen & fishbrain + flexi + geiss - The Machine that conquered the Aether.milk
- Stahlregen + Flexi - dots (layered).milk

These 5 also compile in the main `test_milk_presets_compilation` test, so they
are NOT unique to the texture-loading subset.

**Root cause analysis** of the 27 failures (categorized from `errors.log`):

| Category | Count | Texture-related? |
|---|---|---|
| `hlsl_lerp` not defined in GLSL preamble | 4 | No — preamble gap |
| `VariableAlreadyDeclared` (e.g. `dx`, `dy`, `noise`, `ret1`) | 4 | No — auto-decl collision |
| `Can't lookup field on this type` / `InvalidAccess` (e.g. `.xxx`, `.y`) | 6 | No — struct/array access |
| `InvalidBinaryOperandTypes` / `InvalidStoreTypes` | 7 | No — type-mismatch |
| `UnknownVariable` (e.g. `M_INV_PI_2`, `rot_f1`) | 3 | No — constant/typo |
| `Unknown function 'tex2d'` (lowercase `d`) | **2** | **Yes** — rewriter case-sensitivity |

**Net texture-specific failures: 2 out of 27** (both `flexi - patternton` and
`flexi, stahlregen + martin - indoctrinutrition` use lowercase `tex2d(...)` for
`sampler_fc_main` / `sampler_pc_main` — the rewriter at
`src/shaders/milkdrop.rs:1052-1074` uses regex `\btex2D\s*\(` which only
matches capital D).

**Separate issue — texture pack bindings are never wired up:**

`src/vis/texture_registry.rs` defines a `TextureRegistry` with 66 textures
(`include_bytes!("../../assets/textures/<name>")`) and a lazy `ensure_loaded`
that decodes JPEG via `image::load_from_memory` and uploads to a GPU texture.
However:

- `TextureRegistry::ensure_loaded` is **never called from anywhere** in the
  source tree (`grep "texture_registry::"` returns no hits).
- The GLSL preamble in `src/shaders/milkdrop.rs:623-625` declares
  `texpack_texture` (binding 22) and `texpack_sampler` (binding 23), but:
  - `src/vis/bind_group.rs::create_base_layout_entries` does NOT add bindings
    22-23 to the bind group layout.
  - `recreate_bind_groups_milkdrop` does NOT add entries for bindings 22-23.
  - `src/renderer/bindings.rs` does NOT define `BINDING_TEXPACK_*` constants.

So even when a shader compiles (e.g. the 5 working ones), texture lookups via
`sampler_lichen` / `sampler_smalltiled_electric_nebula` / `sampler_cells` /
`sampler_fw_clouds` (which all alias through `sampler_texpack` per the
preamble at `milkdrop.rs:696-702`) reference bindings 22-23 which are unbound.
The bind group layout doesn't include them, so the bind group creation would
fail validation — except that the test (`test_milk_texture_loading_compilation`)
only verifies shader compilation, not actual rendering (the
`MilkDropEffect::render()` body is empty; the test submits an encoder with
no draw commands).

**Recommended next plan (Phase 5):**

1. Add `BINDING_TEXPACK_TEXTURE = 22` / `BINDING_TEXPACK_SAMPLER = 23` to
   `src/renderer/bindings.rs`.
2. Extend `create_base_layout_entries` and `recreate_bind_groups_milkdrop`
   to add the texture-pack bindings when milkdrop is enabled.
3. Embed a `TextureRegistry` instance into `MilkDropEffect` (or pass one in
   via the `init()` constructor).
4. Walk the per-preset shader source for `sampler_<name>` references
   (parsing the `.milk` file's warp_*/comp_* blocks plus the preamble's
   `sampler_<name>` macro aliases) to determine which textures to load,
   then call `ensure_loaded` for each.
5. Bind the loaded texture view + sampler to the new entries at
   `init()`/transition time. For presets that don't reference textures,
   bind the dummy view (so the layout still validates).
6. Update `test_milk_texture_loading_compilation` to also call
   `queue.submit()` followed by a `device.poll(Maintain::Wait)` so bind group
   validation actually fires, and assert that `device.poll` did not surface
   any errors.
7. Fix the two `tex2d` lowercase failures by adding a case-insensitive
   variant to the tex2D rewriter regex (`(?i)\btex2d\s*\(`) at
   `milkdrop.rs:1052-1074`.
8. Track the remaining 25 failures under separate backlog items by category
   (hlsl_lerp preamble gap, auto-decl collision, etc.) — same root causes as
   Phase 1, but different presets.

**Estimated scope:** Phase 5 above is ~2-3 days. Substantially larger than
the original Phase 1 backlog because it requires actual GPU rendering tests,
not just compilation tests.

### Items previously in the backlog (unchanged)

These were identified during the audit but explicitly deferred because the
cost / risk ratio was unfavorable at the time:

- **Texture-pack runtime loading** — currently 27/27 texture-loading presets
  fail with `Unknown function 'tex2d'` / `InvalidStoreTypes`. Original
  `2026-06-19-milkdrop-compat.md` Task 9/10 covered this; Phase 1 didn't
  touch it. The fix needs a separate plan because it requires binding the
  embedded 66-texture pack into the `milkdrop_effect` bind-group layout,
  which is fundamentally different from the per-pixel math work in Phases 1-4.

- **Auto-local-declaration's 100-name excluded set** — once Phase 3 lands,
  this should be reduced to a 40-name function set derived structurally
  from the AST.

- **`rewrite_hlsl_if_calls` recursing on every arg** — current code
  recursively wraps each arg in `(...)` for ternary precedence safety.
  In Phase 3 this becomes a single AST-aware pass that only wraps when
  actually needed (when the arg contains a top-level `,`).

- **`MilkDropUniforms` instance-name vs field-access** — the preamble
  declares `buffer MilkDropUniforms { ... } q_vars;` and the q-var
  rewriter turns `q1` into `q_vars.q1`. Works, but the prefix matching
  is `q1..q32` and `Q1..Q32` — if a preset ever names a user variable
  starting with `q`, it could be mis-rewritten. A proper AST pass in
  Phase 3 would scope the rewrite to actual identifiers.
