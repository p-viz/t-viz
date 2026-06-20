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

**Status:** Originally logged as incomplete after commit `4e2e863`. Most of
the wiring was implemented in this branch (see commit `9354cfa`).

**What was delivered:**

1. **Texpack texture detection** — `src/shaders/milkdrop.rs` now exports
   `pub const TEXPACK_NAMES: &[&str]` and two helpers
   `detect_texpack_texture(preset)` / `detect_texpack_texture_in_sources(sources)`.
   These scan the preset's warp/comp source strings for
   `sampler_<name>` / `sampler_fw_<name>` / `sampler_bw_<name>` references
   (word-boundary anchored) and return the first match.
2. **Lazy GPU texture allocation** — `MilkDropEffect` allocates the GPU
   texture in `init()` (with `device` but no queue) using the new
   `TextureRegistry::create_empty_texpack_texture` helper, then uploads
   the JPEG data on the first `update()` call via
   `TextureRegistry::upload_pending_texpack_texture`. The texture view is
   bound at `iChannel9` (binding 22-23) — the texpack slot in original
   MilkDrop architecture.
3. **Bind group wiring** — `bind_group::recreate_bind_groups_milkdrop`
   and `dynamic_effect::recreate_milkdrop_bind_groups` both now route
   iChannel9 to the loaded texpack view (or the dummy view if the preset
   doesn't reference any texpack texture). The bind group layout was
   already covered by iChannel9 — no separate `BINDING_TEXPACK_*`
   constants were added (a first attempt at adding them conflicted with
   iChannel9; reverted).
4. **Texture registry refactor** — `TextureRegistry::ensure_loaded` still
   requires a queue (wgpu 29's `create_texture_with_data` uses
   `queue.write_texture`). Two new helpers were added:
   `create_empty_texpack_texture` (no queue) and
   `upload_pending_texpack_texture` (queue only, for the deferred upload
   path).
5. **Case-insensitive tex2d regex** — `RE_TEX2D_1/2/3` and `RE_LOOKUP`
   now use `(?i)` flag. This fixes `flexi - patternton` and
   `flexi, stahlregen + martin - indoctrinutrition` (which use lowercase
   `tex2d(...)`).
6. **Test upgrades** — `test_milk_texture_loading_compilation` now calls
   `device.poll(PollType::wait_indefinitely())` after `queue.submit()` to
   surface any bind group / pipeline validation errors that didn't fail
   at compile time. 6 new unit tests added in
   `shaders::milkdrop::tests::test_detect_texpack_*` and
   `test_transpile_tex2d_*` covering the new detection helpers and the
   case-insensitive regex.

**Test results after Phase 5:**

- `cargo test --lib test_milk_presets_compilation` — 471/471 pass (no
  regressions from Phase 1 work).
- `cargo test --lib test_milk_texture_loading_compilation` — went from
  5/32 to 6/32 compiling presets. The newly-compiling preset is
  `flexi - patternton, district of media, capitol of the united
  abstractions of fractopia` (lowercase `tex2d` was the blocker). The 26
  remaining failures are NOT texture-related (see below).
- `cargo clippy --all-targets -- -D warnings` — clean.

**Remaining texture-related work (deferred):**

The 26 remaining failures in `test_milk_texture_loading_compilation`
break down as follows (re-categorised after Phase 5 and the post-Phase-5
hlsl_lerp fix):

| Category | Count | Texture-related? |
|---|---|---|
| `hlsl_lerp` not defined in GLSL preamble | **0** | **Fixed post-Phase-5** |
| `VariableAlreadyDeclared` (e.g. `dx`, `dy`, `noise`, `ret1`) | 4 | No — auto-decl collision |
| `Can't lookup field on this type` / `InvalidAccess` (e.g. `.xxx`, `.y`) | 6 | No — struct/array access |
| `InvalidBinaryOperandTypes` / `InvalidStoreTypes` | 12 | No — type-mismatch |
| `UnknownVariable` (e.g. `M_INV_PI_2`, `rot_f1`) | 3 | No — constant/typo |
| `Unknown function 'tex2d'` (lowercase) | 0 | Fixed in Phase 5 |
| `Unknown function 'rsqrt'` | 1 | No — preamble gap |
| **Total** | **26** | **0 texture-related** |

**Net texture-related failures: 0 of 26.** All 26 remaining failures are
general shader compilation issues that also affect presets in the main
`test_milk_presets_compilation` suite — they just weren't in that suite.
They're queued as separate backlog items in the "Texture Pack" section
below.

### Texture Pack — Phase 5 follow-up backlog (post-Phase-5)

These items remain on the texture-pack backlog after Phase 5:

1. **Multi-texture-pack references per pass.** Phase 5 handles the common
   case (one texpack sampler per shader). Presets that reference more
   than one `sampler_<name>` (e.g. `sampler_lichen` AND `sampler_cells`
   in the same warp shader) won't work because there's only one iChannel
   slot. Need to either:
   - Promote to multi-binding texture pack (4-8 texpack slots), or
   - Bundle into a texture atlas and remap UVs per sampler.
   Neither is in scope for Phase 5.
2. **The 26 general shader compilation failures** in the texture-loading
   test (see table above) — same root causes as the original Phase 1
   failures but affecting different presets. Track as separate backlog
   items by category:
   - **hlsl_lerp preamble gap** *(COMPLETED)*: 4 presets needed
     `hlsl_lerp` added to the GLSL preamble. The actual root cause was
     twofold — missing `(float, vec3, vec3)` overload (for shifter -
     liquid circuitry), and `rand_preset` being defined as `vec4` but
     used in vec3 arithmetic contexts (for the forum presets and
     hexcollie collab). Fix: change `#define rand_preset vec4(0.0)` to
     `vec3(0.0)` in the preamble, and add the `(float, vec3, vec3)`
     overload. All 4 presets now pass the hlsl_lerp step (they fail
     later on different general shader issues, but those aren't
     texture-related).
   - **Auto-decl collision**: 4 presets shadow built-in variables
     (`dx`, `dy`, `noise`, `ret1`); the auto-local-declaration logic at
     `milkdrop.rs:1170-1240` needs to be made aware of these names.
   - **Field lookup errors**: 6 presets access fields on primitive
     types (e.g. `.xxx` on a float); usually indicates an upstream
     transpilation issue.
   - **Type-mismatch errors**: 12 presets have Naga validation errors
     around `vec3 vs float` comparisons or invalid store types. Same
     root cause as Phase 1's `GreaterEqual` issues.
   - **UnknownVariable**: 3 presets reference `M_INV_PI_2` or have
     typos like `rot_f1` instead of `rot_f0`.
   - **rsqrt preamble gap**: 1 preset uses `rsqrt()` which isn't in the
     GLSL preamble; should be aliased like the other HLSL helpers
     (`#define rsqrt(x) inversesqrt(x)`).
3. **Texture pack atlas** — original MilkDrop uses a single texture
   atlas (typically ~1024×1024) with all 66 textures packed into it.
   Our `TextureRegistry` keeps each texture in its own GPU resource.
   This works for the single-texture-per-preset case but uses more VRAM
   and prevents cross-preset sharing. Future work could move to an
   atlas-based approach.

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
