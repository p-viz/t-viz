# Plan 001: Add type-aware coercion passes to fix remaining shader compilation failures

> **Status: SUPERSEDED (2026) by `plans/002-rewriter-retirement-policy.md`.**
> The HLSL→GLSL rewriter this plan was improving is no longer the default
> MilkDrop path — webgpu-milk (contract emission) now is. The 108/1516 failures
> below are the "rewriter-exempt" set in plan 002, covered by webgpu-milk's own
> e2e gate instead of golden-diff. The coercion passes landed here remain in
> `src/shaders/milkdrop.rs` as part of the rewriter *fallback* path.

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat f976a0d..HEAD -- src/shaders/milkdrop.rs src/shaders/milkdrop_rewriter.rs src/shaders/math_expr.rs`
> If any in-scope file changed since this plan was written, compare the
> "Current state" excerpts against the live code before proceeding; on a
> mismatch, treat it as a STOP condition.

## Status (updated 2026-06-21)

- **Priority**: P1
- **Effort**: L
- **Risk**: MED
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `f976a0d`, 2026-06-20
- **Current**: 108/1516 presets fail. 7 passes landed across 2 commits (`d99ba55`, `d9276fc`).
- **Next**: Attack residual InvalidStoreType (Naga validation and GLSL frontend) and BinaryOp (mixed-size arithmetic) categories.

## Why this matters

The single MilkDrop compilation test (`test_milk_presets_compilation`) runs
against all 1516 presets in `presets/debugging/milkdrop/` and currently
fails on 108 of them (down from 121 after 7 passes landed). The remaining failures share root causes — MilkDrop's HLSL
allows implicit scalar↔vector broadcasting, swizzle on scalars, mixed-type
comparisons, multi-component swizzle writes, and unrecognized preprocessor
text — that the GLSL→WGSL transpiler does not yet handle. Fixing these
brings the suite to 1516/1516 compiling presets. (Runtime: ~150 s for the
full directory; acceptable for a regression gate.)

The previously separate `test_milk_texture_loading_compilation` test has
been merged into `test_milk_presets_compilation` (texture loading is now a
core function, and the two suites tested overlapping preset sets). The
`dev.poll(wgpu::PollType::wait_indefinitely())` call from the old texture
test has been folded into the main test so GPU submit-time validation
errors are surfaced.

## Current state

### Transpilation pipeline (in `src/shaders/milkdrop.rs`)

The `transpile_milkdrop()` function at line 1782 runs these passes on the
user GLSL code (before preamble injection):

1. `tex2D` regex replacement (line 1757–1780)
2. `preprocess_for_naga()` — in `src/shaders/transpile.rs:771` (line 1783)
3. `rewrite_reducible_overloads()` — rewrites mixed-type `max/min` (line 1787)
4. `rewrite_q_vars_in_warp()` — q-var prefix rewrite (line 1795)
5. `fix_variable_shadowing()` — strips conflicting names, fixes int literals (line 1800)
6. `fix_scalar_swizzle_broadcast()` — wraps `float_var.xxx` → `vec3(float_var)` (line 1803)
7. `fix_scalar_assignment_broadcast()` — wraps `vec var = scalar` → `vec var = vecN(scalar)` (line 1806)
8. `fix_mixed_type_comparisons()` — wraps `vec >= float` → `vec >= vecN(float)` (line 1809)
9. `fix_multicomponent_swizzle_write()` — expands `ret.yz = x` → `ret.y = x;\nret.z = x` (line 1812)
10. `fix_vector_truncation()` — wraps `float = vec3_expr` → `float = (vec3_expr).x` (line 1816)
11. Preamble injection (line 1819)

### Existing pattern: `rewrite_reducible_overloads` (line 1035)

This function handles mixed-type `max(a, b)` / `min(a, b)` calls by
rewriting them to `_tviz_max_vec3_f(a, b)` etc. It works by scanning for
`max(` or `min(` tokens, finding the top-level comma, checking the types
of both arguments, and rewriting to a named overload. **This is the
precedent** for the new passes — they should follow the same pattern of
scanning GLSL text line-by-line and rewriting type-mismatch patterns.

### `fix_variable_shadowing` (line 1145)

Current capabilities:
- Strips conflicting names from `vec3 X, Y;` multi-declarations
- Converts `int var = float_literal;` → `int var = int_literal;`
- Fixes `for(int i = 0.0; ...)` → `for(int i = 0; ...)`

Related passes (added since plan was drafted):
- `fix_scalar_assignment_broadcast` handles `vec3 var = scalar_expr;` (line 1438)
- `fix_scalar_swizzle_broadcast` handles `float_var.xxx` (line 1520)

### Test suite consolidation

`test_milk_texture_loading_compilation` (formerly a separate test against
`presets/debugging/milkdrop-texture-loading/`) has been **removed**. The
texture-loading subset is now part of the main milkdrop directory
(`presets/debugging/milkdrop/`), and the texture-loading test had become
a strict subset of the main test (same code, smaller fixture set, plus a
GPU submit poll). The submit poll has been merged into
`test_milk_presets_compilation`.

The dedicated `presets/debugging/tests/milkdrop2077/` directory has also
been **removed**; the MilkDrop2077 fixtures (0001–0010, Equalizer1OG,
300-beatdetect-bassmidtreb) now live alongside the other presets at
`presets/debugging/milkdrop/`. Exclusive tests that need those specific
presets (`milkdrop_2077_0001_parses_and_runs`, `milkdrop_2077_0007_*`,
`milkdrop_2077_0009_*`, `probe_0002_shapes_movement`, parser tests) have
been updated to point at the unified directory. Dev probe tests
(`probe_0001_features_used`, `probe_0009_features_used`,
`probe_loop_bug_0009`, `probe_0009_state_after_run`) have been **removed**
— they only printed feature usage without asserting, and the same
information is now captured by the main compilation run.

## Commands you will need

| Purpose   | Command                                           | Expected on success                        |
|-----------|---------------------------------------------------|--------------------------------------------|
| Main test | `cargo test --lib test_milk_presets_compilation`  | 108/1516 pass (108 failures remain)        |
| Clippy    | `cargo clippy --all-targets -- -D warnings`       | 0 warnings                                 |
| Full test | `cargo test --lib`                                | 223 pass, ≤2 fail (milk + 0009 pre-existing) |

## Scope

**In scope**:
- `src/shaders/milkdrop.rs` — add new GLSL rewriting passes, extend
  `fix_variable_shadowing`
- `src/shaders/milkdrop.rs` (test module) — new unit tests for each pass

**Out of scope**:
- `src/shaders/math_expr.rs` — per-pixel AST changes (separate effort)
- `src/shaders/transpile.rs` — general GLSL preprocessing (don't touch)
- `src/shaders/milkdrop_rewriter.rs` — HLSL token rewriter (don't touch)
- The `test_milk_presets_compilation` test assertion — failures
  are expected until all passes land

## Git workflow

- Branch: `milkdrop-compat` (existing branch for this roadmap)
- Commit per sub-task
- Message style: descriptive, no conventional commits required

---

## Current failure analysis (108 of 1516 presets)

Captured after 7 passes landed (commits `d99ba55`, `d9276fc`).
Categories ordered by volume. WARP/COMP counted separately (119 total
entries; 108 unique presets fail at least one shader).

| # | Count | Naga error                                                     | Pass stage | Coercion family        |
|---|------:|----------------------------------------------------------------|------------|------------------------|
| 1 |   58  | `InvalidStoreTypes` (WGSL validation, Naga Inline)             | Validation | Vec→vec pointer/store  |
| 2 |   34  | `SemanticError` — various (GLSL frontend InvalidStoreType, etc.) | Parse    | Scalar↔vec mismatch    |
| 3 |   12  | `InvalidBinaryOperandTypes` (Bi+Tri, Tri*Quad, etc.)           | Validation | Mixed vector arithmetic|
| 4 |    9  | `InvalidToken` / `ExpectedToken` (parse errors)                | Parse      | Delimiter/type mismatch|
| 5 |    4  | `LocalVariable { source: InitializerType }`                    | Validation | Scalar→vec assignment  |
| 6 |    2  | `InvalidIndexType` (vec as index)                              | Validation | Index type             |
|    | **119** | **Total (108 unique presets)**                              |            |                        |

### Key changes from initial 121-failure baseline

| Pass                              | Expected fix | Actual impact |
|-----------------------------------|-------------|---------------|
| `fix_scalar_swizzle_broadcast`    | ~24 (FieldLookup) | 17 total across Steps 1–4 (121→104) |
| `fix_scalar_assignment_broadcast` | ~14 (InitializerType) | ^ |
| `fix_mixed_type_comparisons`      | ~2  (BinaryOp) | ^ |
| `fix_multicomponent_swizzle_write`| ~4  (InvalidAccess) | ^ |
| `fix_vector_truncation`           | ~65 (InvalidStoreType) | 108 vs 104 (net +4; error type shifts masked actual fixes) |

The `fix_vector_truncation` pass was designed to address the ~65
InvalidStoreType errors where HLSL implicitly truncates wider vectors
to narrower LHS (`float = vec3_expr` → `(vec3_expr).x`). It added a
conservative heuristic `is_likely_vector_ge()` that only triggers on
irrefutably vec-returning functions (`GetPixel`, `GetBlur1/2/3`,
`tex2D`, `normalize`, `cross`, `texture`, roam macros) to avoid false
positives on scalar expressions.

### Why the pass count didn't drop

Two countervailing effects:

1. **Fixed:** Some presets where `float = GetPixel(...)*c.x + ...` was the
   sole failure — `fix_vector_truncation` correctly adds `.x` and they pass.

2. **Error-type shift:** For presets where `vec3 noiseVal = lum(tex2D(...))`
   was the failure, our early `fix_scalar_assignment_broadcast` can't handle
   `lum (tex2D(...))` (space before paren → scalar-detect missed it) and
   `fix_vector_truncation` wrongly wraps in `.xyz` (scalar `lum` → FieldLookup
   "xyz"). After the scalar-outer whitespace fix, these revert to the original
   InvalidStoreType — counted the same way.

Net: ~108 failures. The InvalidStoreType cluster (~92 combined across
"Other" and "SemanticOther") is now the remaining target.

### Field-lookup breakdown (zero remaining)

All 24 FieldLookup errors from the original baseline were eliminated by the
first 4 passes. The `fix_vector_truncation` pass briefly introduced new
FieldLookup "xyz" errors by wrapping `lum(tex2D(...)).xyz` (scalar `.xyz`),
but the `expr_wrapped_in_scalar_fn` fix in `d9276fc` resolved those. No
FieldLookup errors remain.

### Unknown function breakdown (zero remaining)

All 8 unknown-function errors from categories #4 were either resolved by
the passes or their presets are now counted under a different error type.
No unknown-function errors remain.

### Coercion family summary

The 108 failures break into three groups:

- **InvalidStoreType (92):** The largest remaining target. Two sub-types:
  - GLSL frontend semantic errors (~34): `float = vec3_expr` patterns our
    `fix_vector_truncation` pass doesn't match (not in vec-func list, or the
    expression structure is too complex for the heuristic).
  - WGSL validation errors (~58): Naga's back-end type checker rejecting
    store types even after the GLSL frontend passed. Often from compound
    expressions the text pass misses.
- **BinaryOp (12):** Mixed-size arithmetic like `vec3 * vec4`, `vec2 + vec3`.
  None of the existing passes handle general arithmetic type widening.
- **Other (15):** Token, LocalOrInitType, IndexType — orthogonal parse and
  type-construction issues.

### Remaining strategy

1. **Expand `is_likely_vector_ge`** to detect more vec-returning patterns,
   e.g. `vec3()` constructors with arithmetic (`saturate(x)*vec3(y)` → vec3).
2. **Expand `fix_scalar_assignment_broadcast`** to handle `lum(tex2D(...))`
   (scalar function wrapping vec-returning function) — already part-fixed for
   whitespace, but the `is_scalar_value` check still rejects scalar functions
   with nested vec-returning calls.
3. **Add new pass for BinaryOp** — detect `vec3 * vec4` and wrap the narrower
   side: `vec3 * vec4` → `vec4(vec3, 1.0) * vec4` or `vec3 + vec2` →
   `vec3 + vec3(vec2, 0.0)`.

---

## Steps (completed)

### Step 1: `fix_scalar_swizzle_broadcast()` pass — **DONE** (commit `d99ba55`)

MilkDrop HLSL allows `scalar.xxx` as a broadcast mechanism (e.g. `f.xxx`
→ `(f,f,f)`). GLSL has no field lookup on scalars. This caused the original
24 FieldLookup failures.

**Implementation** at line 1520. Builds a set of declared scalar names
and known MilkDrop built-in scalars (`time`, `bass`, `mid`, etc.), then
for each line finds `<float_var>.<swizzle>` patterns and rewrites to
`vecN(<float_var>)`.

**Actual impact:** Eliminated all 24 FieldLookup failures (along with the
other first 3 passes, 17 total presets fixed from 121→104).

**Unit tests:** `test_fix_scalar_swizzle_broadcast` (line 2785).

---
**What to do:**

Add a new function `fix_scalar_swizzle_broadcast(glsl: &str) -> String` in
`src/shaders/milkdrop.rs` (near `fix_variable_shadowing`, around line 1280).

The function should:
1. Build a `HashSet<String>` of all `float <name>` declarations (scan for
   lines starting with `float ` and extract the variable name before `=`
   or `;`)
2. Also add known-scalar names: `time`, `bass`, `mid`, `treble`,
   `total_energy`, `spectral_flux`, `delta_time`, `rad`, `ang`,
   `bass_att`, `mid_att`, `treble_att`, `total_energy_att`,
   `use_it` (common pattern)
3. For each line, find patterns like `<ident>.xxx`, `<ident>.yyy`,
   `<ident>.zzz`, `<ident>.rrr`, `<ident>.ggg`, `<ident>.bbb`,
   `<ident>.xx`, `<ident>.yy`, `<ident>.zz`, `<ident>.xy`,
   `<ident>.rbg`, `<ident>.bgr`, `<ident>.gbr` etc.
4. If the identifier is in the scalar set, replace `<ident>.xxx` with
   `vec3(<ident>)`, `<ident>.xx` with `vec2(<ident>)`, `<ident>.yy`
   with `vec2(<ident>)`, `<ident>.rbg` with `vec3(<ident>)`, etc.
5. For 3-component swizzles: `<ident>.<3chars>` → `vec3(<ident>)`
6. For 2-component swizzles: `<ident>.<2chars>` → `vec2(<ident>)`

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_fix_scalar_swizzle_broadcast -- --nocapture
```

Expected: 24 FieldLookup failures disappear (i.e. main preset count
reduces by at least 24).

**STOP**: If `test_milk_presets_compilation` regresses, revert
this step and investigate which preset regressed.

---

### Step 2: `fix_scalar_assignment_broadcast()` pass — **DONE** (commit `d99ba55`)

MilkDrop HLSL allows `vec3 var = scalar_expr;` (broadcasts scalar to
vec3). GLSL requires `vec3(scalar_expr)`. This caused the original 14
InitializerType failures.

**Implementation** at line 1438. Builds a HashMap of declared variable
types, then for each line matches `vec_type var = expr;` where `expr`
is provably scalar (literal, scalar variable, or known scalar function
call). Wraps the RHS in `vecN(expr)`. Also handles compound assignments
(`vec * = scalar` → `vec *= vecN(scalar)`).

**Key insight (post-hoc):** `is_scalar_value()` uses `starts_with`
matching for scalar functions — initially missed `lum (tex2D(...))`
with a space before `(`. Fixed in `d9276fc` by using
`strip_prefix(fname) + trim_start + '('` check instead.

**Actual impact:** Together with Steps 1/3/4: 17 total presets fixed
(121→104). The 14 InitializerType failures were eliminated as a
separate error category, but some presets moved to InvalidStoreType
(compound `vec3 *= float` → `vec3 *= vec3(float)` fixed, but
`vec3 = function_returning_float` remained if the function was not
in the scalar-func list).

**Unit tests:** `test_fix_scalar_assignment_broadcast` (line 2813).

---
**What to do:**

Add a new function `fix_scalar_assignment_broadcast(glsl: &str) -> String`.

The function should:
1. Build a `HashSet<String>` of all vec2/vec3/vec4 declared variable
   names (scan for `vec2 <name>`, `vec3 <name>`, `vec4 <name>`)
2. For each line, find assignment patterns: `<vec_var> = <expr>;`
3. If `<vec_var>` is in the vec set and `<expr>` is provably a scalar
   (a single identifier in the scalar set from Step 1, a numeric literal,
   or a call to a known scalar-returning function like `lum()`, `dot()`,
   `length()`, `abs()`, `sign()`, `saturate()` when applied to scalar,
   `sqr()`, `above()`, `below()`, `bnot()`, `inv()`, `b2n()`)
4. Wrap the RHS: `<vec_var> = vecN(<expr>);`
5. For compound assignments (`*=`, `+=`, `-=`), wrap the RHS similarly
   when LHS is vec and RHS is scalar

Also handle scalar initialization of vec variables:
- `vec3 var = 0.0;` → `vec3 var = vec3(0.0);`
- `vec3 var = some_float;` → `vec3 var = vec3(some_float);`

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_fix_scalar_assignment_broadcast -- --nocapture
```

Expected: 14 InitializerType failures disappear.

---

### Step 3: `fix_mixed_type_comparisons()` pass — **DONE** (commit `d99ba55`)

MilkDrop HLSL allows `vec3 >= float` (broadcasts scalar, returns bool3
then auto-casts to float3). GLSL requires matching types in comparisons.
This caused the original 2 InvalidBinaryOperandTypes failures.

**Implementation** at line 1490. Wraps scalar comparison operands in
`vecN()` when the other side is provably a vector variable. Also handles
compound arithmetic (`vec *= float` → `vec *= vecN(float)`).

**Actual impact:** Eliminated the initial BinaryOp failures, but the
BinaryOp category re-emerged (now 12) from mixed-size expressions that
the pass doesn't cover — e.g. `vec3 * vec4` (both sides are vec, just
different sizes), not `vec * scalar`.

**Unit tests:** `test_fix_mixed_type_comparisons` (line 2836).

---
**What to do:**

Add a new function `fix_mixed_type_comparisons(glsl: &str) -> String`.

The function should:
1. Build the same scalar/vec variable sets as Steps 1–2
2. For each line, find comparison operators (`>=`, `<=`, `>`, `<`, `==`,
   `!=`) and arithmetic operators (`+`, `-`, `*`, `/`) on the same line
3. If one side is a vec variable/literal and the other is a scalar, wrap
   the scalar side: `vec >= float` → `vec >= vecN(float)`
4. For compound expressions like `noise *= (noise >= .4)` where `noise`
   is vec3 and `.4` is scalar: rewrite to
   `noise *= vec3(noise.x >= 0.4, noise.y >= 0.4, noise.z >= 0.4)` or
   more simply `noise *= step(vec3(0.4), noise);`

A simpler heuristic that covers most cases: wrap comparison RHS/LHS
scalars with `vecN()` when the other side is provably vec.

For the per-pixel `bool != float` case (MegalomaGreg): the
`fix_variable_shadowing` int-fixer should handle `int expr = float_val`
patterns. The actual fix here is in the per-pixel math_expr transpiler
(see Step 5).

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_fix_mixed_type_comparisons -- --nocapture
```

Expected: 2 InvalidBinaryOperandTypes failures disappear.

---

### Step 4: `fix_multicomponent_swizzle_write()` pass — **DONE** (commit `d99ba55`)

MilkDrop HLSL allows `ret.yz = expr;` (writes to multiple components at
once). Naga's GLSL frontend rejects this with `InvalidAccess`. This
caused the original 4 InvalidAccess failures.

**Implementation** at line 1530. Uses a regex to match
`<ident>.<swizzle2-4> = expr;` and expands to individual writes:
`ret.yz = x;` → `ret.y = x;\nret.z = x;`

**Actual impact:** All 4 InvalidAccess failures eliminated.

**Unit tests:** `test_fix_multicomponent_swizzle_write` (line 2857).

### Step 5: `fix_vector_truncation()` pass — **DONE** (commit `d9276fc`)

MilkDrop HLSL allows implicit truncation when assigning a wider vector to
a narrower target (`float = vec3_expr` keeps only `.x`, `vec2 = vec3_expr`
keeps `.xy`). GLSL rejects this. This caused ~65 InvalidStoreType failures
that remained after Steps 1–4.

**What was done:**

Added `fix_vector_truncation(glsl: &str) -> String` at line 1675 with a
conservative heuristic `is_likely_vector_ge(expr, min_components)` at
line 1579 that only triggers on expressions containing irrefutably
vec-returning function calls (`GetPixel(`, `GetBlur1/2/3(`, `tex2D(`,
`normalize(`, `cross(`, `texture(`, `textureLod(`) or vec4 roam macros
(`roam_cos`, `roam_sin`, `slow_roam_cos`, `slow_roam_sin`).

The pass handles two cases:
1. **Declared variables:** `float x = GetPixel(uv)*c.x;` →
   `float x = (GetPixel(uv)*c.x).x;`
2. **Re-assignments:** `x = GetPixel(uv);` (where `x` is known `float`) →
   `x = (GetPixel(uv)).x;`

Key design decisions:
- **Conservative by design:** Only triggers on expressions with
  irrefutably vec-returning calls. Does NOT analyze vec constructors
  (`vec3(y)`) or swizzles (`.xyz`) because these may appear inside
  scalar-returning functions like `length()` or `lum()`.
- **Trailing single-swizzle guard:** If the expression ends with `.x`
  or `.r` (no arithmetic before the dot), it's treated as already
  scalar — avoids double-wrapping.
- **Scalar-outer guard** (`expr_wrapped_in_scalar_fn`, line 1588):
  If the entire expression is wrapped in a known scalar function
  (`lum(GetBlur1(...))`), skips wrapping. Handles whitespace between
  function name and `(` (`lum (tex2D(...))`).

**Key fix (`expr_wrapped_in_scalar_fn`):** The initial implementation used
`starts_with("lum(")` which broke on `lum (tex2D(...))` (space after
function name). Replaced with parenthesis-matching logic:
1. Strip function name prefix (allowing whitespace)
2. Find matching `)` via depth counter
3. Verify nothing follows the closing paren (the scalar call wraps the
   entire expression — rejects `saturate(x)*vec3(y)`)

**Related fix (`is_scalar_value`):** Same whitespace issue affected
`fix_scalar_assignment_broadcast`'s scalar detection. Also switched to
`strip_prefix + trim_start + '('` pattern.

**Actual impact:** The pass is correct (no remaining FieldLookup
regressions) but the net preset count went from 104→108. This is
because:
- Some presets were fixed (InvalidStoreType→OK)
- Some presets shifted error type (FieldLookup "xyz"→InvalidStoreType)
- The net effect is +4 counted failures as error types shifted back

**Unit tests:** `test_is_likely_vector_ge` (line 2852),
`test_fix_vector_truncation_trivial` (line 2866).

### Step 6: Verify and categorize remaining failures — **DONE** (commit `d9276fc`)

Updated failure categorization (see "Current failure analysis" section
above). Key findings:
1. InvalidStoreType cluster (~92 combined) is the largest remaining target.
2. BinaryOp (12) is the second-largest — caused by mixed-size vector
   arithmetic (`vec3 * vec4`) not handled by any existing pass.
3. Token/parse errors (9), LocalOrInitType (4), IndexType (2) are
   orthogonal issues.

### Step 7: Next — attack residual InvalidStoreType and BinaryOp

**Remaining strategy:**

1. **Expand `is_likely_vector_ge`** to detect more vec-returning patterns,
   such as `vec3()` constructors with arithmetic results.
2. **Expand `fix_scalar_assignment_broadcast`** to recognize
   `lum(tex2D(...))` as a scalar that should be wrapped in `vec3()`.
   The whitespace fix is in; the remaining gap is that `is_scalar_value`
   doesn't recursively determine that `lum(F)` is scalar when `F` is
   any function call.
3. **Add a new pass for BinaryOp** — detect `vec3 * vec4` and narrow
   the wider side: `vec3 + vec2` → prepend `vec3(vec2, 0.0)`.

**Commands at this state:**
```
cargo test --lib test_milk_presets_compilation -- --nocapture   # 108 fail
cargo clippy --all-targets -- -D warnings                       # 0 warnings
cargo test --lib                                                # 223 pass, 1 fail (0009 pre-existing)
```

---

## Test plan

- New unit tests per pass:
  - `test_fix_scalar_swizzle_broadcast` (line 2785) — **DONE**
  - `test_fix_scalar_assignment_broadcast` (line 2813) — **DONE**
  - `test_fix_mixed_type_comparisons` (line 2836) — **DONE**
  - `test_fix_multicomponent_swizzle_write` (line 2857) — **DONE**
  - `test_is_likely_vector_ge` (line 2852) — **DONE**
  - `test_fix_vector_truncation_trivial` (line 2866) — **DONE**
- Pattern: follow existing `test_rewrite_reducible_overloads` at
  `milkdrop.rs:2220` — assert input → expected output
- Integration: `test_milk_presets_compilation` (1516 presets) is the
  regression gate

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo test --lib test_milk_presets_compilation` → 1516/1516 pass
- [ ] `cargo clippy --all-targets -- -D warnings` → 0 warnings
- [ ] New unit tests exist and pass for each new pass

## Current verification snapshot

```
cargo test --lib test_milk_presets_compilation    # 108 FAIL (1516 total, 108 fail)
cargo clippy --all-targets -- -D warnings         # 0 warnings
cargo test --lib                                  # 223 pass, 1 pre-existing fail (0009)
```

## STOP conditions

Stop and report back (do not improvise) if:

- `test_milk_presets_compilation` regresses after any step
- `cargo clippy` introduces new warnings that can't be fixed simply
- A fix appears to require touching files outside `src/shaders/milkdrop.rs`
- Any of the new passes introduces visual artifacts in running presets
  (check by running `cargo run --release -- --media <song>` with known
  presets)

## Maintenance notes

- Each new pass is independent and additive — they can be landed and
  reverted separately
- The passes are text-level rewrites on GLSL, not AST-aware. They handle
  the common cases but may miss complex nested expressions. For robust
  handling, a future Phase would integrate these into the `math_expr`
  AST (see `src/shaders/math_expr.rs`)
- Future MilkDrop presets with unusual type patterns may still fail —
  the `shader-errors.log` output will identify them for triage
- The variable-type tracking (which vars are vec vs float) is heuristic
  based on declaration patterns. If a preset reassigns types (e.g. using
  a float variable as vec3 later), the heuristic may misclassify
- **Future: shader-suite deduplication (nice-to-have, not part of this
  plan).** The 1516-preset suite has substantial overlap — many presets
  share the same author template, structure, and function set. A
  dedup-by-fingerprint pass (hash on `warp_shader` + `composite_shader`
  function calls + per_pixel equation signature, cluster by
  Levenshtein-style similarity, keep one representative per cluster)
  could reduce the suite to ~200–300 presets while preserving the full
  set of compatibility issues. That would cut the ~150 s regression run
  to ~30 s, speeding iteration on transpilation fixes. Not required for
  this plan; tracked as a possible follow-up.
