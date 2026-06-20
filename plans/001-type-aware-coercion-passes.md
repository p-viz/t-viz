# Plan 001: Add type-aware coercion passes to fix remaining shader compilation failures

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

## Status

- **Priority**: P1
- **Effort**: L
- **Risk**: MED
- **Depends on**: none
- **Category**: bug
- **Planned at**: commit `f976a0d`, 2026-06-20

## Why this matters

The single MilkDrop compilation test (`test_milk_presets_compilation`) runs
against all 1516 presets in `presets/debugging/milkdrop/` and currently
fails on 121 of them. The failures share root causes — MilkDrop's HLSL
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

The `transpile_milkdrop()` function at line 1313 runs these passes on the
user GLSL code (before preamble injection):

1. `tex2D` regex replacement (line 1330–1352)
2. `preprocess_for_naga()` — in `src/shaders/transpile.rs:771` (line 1355)
3. `rewrite_reducible_overloads()` — rewrites mixed-type `max/min` (line 1359)
4. `rewrite_q_vars_in_warp()` — q-var prefix rewrite (line 1367)
5. `fix_variable_shadowing()` — strips conflicting names, fixes int literals (line 1372)
6. Preamble injection (line 1374)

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

Missing:
- Does not wrap scalar RHS in `vecN(...)` for vec assignments
- Does not handle `vec3 var = scalar_expr;` (only literals)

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
| Main test | `cargo test --lib test_milk_presets_compilation`  | 1516/1516 pass (0 failures)                |
| Clippy    | `cargo clippy --all-targets -- -D warnings`       | 0 new warnings                             |
| Full test | `cargo test --lib`                                | 218+ pass, ≤1 fail (main milk test only)   |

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

## Current failure analysis (121 of 1516 presets)

Captured from `presets/debugging/tests/milk_presets_compilation/errors.log`
after a full test run. Categories ordered by volume (most common first).

| # | Count | Naga error                                                     | Pass stage | Coercion family        |
|---|------:|----------------------------------------------------------------|------------|------------------------|
| 1 |   55  | `InvalidStoreTypes { pointer, value }`                          | Validation | Vec↔vec pointer/store |
| 2 |   24  | `Can't lookup field on this type "x"` (and `xxx`, `y`, `w`, `wzy`) | Parse   | Swizzle on scalar      |
| 3 |   14  | `LocalVariable { source: InitializerType }` (vec = scalar expr)  | Validation | Scalar→vec assignment  |
| 4 |    8  | `Unknown function 'X'` (`texture` ×3, `GetPixel` ×2, `GetBlur1`, `hlsl_lerp`, `hlsl_pow`) | Parse | Helper function gap |
| 5 |    4  | `Can't resolve type: InvalidAccess` (multi-component swizzle write) | Parse  | Multi-component write  |
| 6 |    3  | `InvalidStorePointer` (per_pixel storage access)                | Validation | Per-pixel storage      |
| 7 |    2  | `InvalidIndexType` (vec used as index)                          | Validation | Index type             |
| 8 |    2  | `InvalidBinaryOperandTypes` (Bi + Tri vectors)                 | Validation | Mixed vector arithmetic |
| 9 |    2  | `UnknownVariable("X")` (`static`, `uv2`)                        | Parse      | Undeclared identifier  |
| 10|    2  | `Tokenization error: Unexpected character '.'`                 | Tokenize   | Stray dot in expression |
| 11|    2  | `InvalidToken(TypeName(Vector{…}))`                            | Parse      | Bare `vec4` in expression |
| 12|    1  | `InvalidToken(Assign, [...])`                                   | Parse      | Lone `=` in expression  |
| 13|    1  | `InvalidToken(FloatConstant(0.0))`                             | Parse      | Bare float literal      |
| 14|    1  | `Parse error: Expected token RParen, found Some(Semicolon)`    | Parse      | Mismatched delimiters   |
|    | **121** | **Total** |     |                       |

### Field-lookup breakdown (category #2, 24 failures)

| Swizzle field | Count | Typical cause                                     |
|---------------|------:|---------------------------------------------------|
| `x`           |  11   | Scalar `.x` read (should be `vec2(scalar).x`)     |
| `xxx`         |   5   | Scalar broadcast to vec3 (`f.xxx` → `vec3(f)`)    |
| `w`           |   3   | Scalar `.w` read                                  |
| `y`           |   3   | Scalar `.y` read                                  |
| `wzy`         |   2   | Scalar multi-component swizzle (no vec4 fallback) |

### Unknown function breakdown (category #4, 8 failures)

| Function    | Count | Resolution                                          |
|-------------|------:|-----------------------------------------------------|
| `texture`   |   3   | TexturePack reference not being routed through `tex2D` rewriter |
| `GetPixel`  |   2   | Composite pass not picking up `GetPixel` preamble   |
| `GetBlur1`  |   1   | Inline call not detected by preamble inject         |
| `hlsl_lerp` |   1   | Non-standard arity / arg count                      |
| `hlsl_pow`  |   1   | Non-standard arity / arg count                      |

### Coercion family summary

The **plan steps below target the top 3 categories** (83 of 121 = 69% of
failures). Each step corresponds to one coercion family:

- **Step 1 — `fix_scalar_swizzle_broadcast`** (24 failures): write
  `vecN(scalar)` for swizzle reads on declared scalars
- **Step 2 — `fix_scalar_assignment_broadcast`** (14 failures): wrap
  scalar RHS in `vecN(...)` for `vec var = scalar_expr;` initialisations
  and compound assignments
- **Steps 3 & 4 — `fix_mixed_type_comparisons` and `fix_multicomponent_swizzle_write`** (4 failures): handle the last two
  coercion-family edge cases
- **Step 5** is a pass-over the remaining 38 failures (categories 4–14)
  to confirm categories 1–3 have been fully closed out and identify any
  residual patterns

The other 38 failures (categories 4–14) are tracked separately and
addressed in follow-up plans (preamble gap fixes, per-pixel storage
access, undeclared identifier handling, parse-error recovery).

---

## Steps

### Step 1: Add `fix_scalar_swizzle_broadcast()` pass

MilkDrop HLSL allows `scalar.xxx` as a broadcast mechanism (e.g. `f.xxx`
→ `(f,f,f)`). GLSL has no field lookup on scalars. This causes the 24
FieldLookup failures.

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

Wire it into `transpile_milkdrop()` at step 4d (after `fix_variable_shadowing`):

```rust
// 4d. Rewrite scalar swizzle broadcasts (e.g. `float_var.xxx` → `vec3(float_var)`)
let preprocessed = fix_scalar_swizzle_broadcast(&preprocessed);
```

**Add unit tests** in the test module:

```rust
#[test]
fn test_fix_scalar_swizzle_broadcast() {
    // float xxx → vec3(xxx)
    assert_eq!(
        fix_scalar_swizzle_broadcast("float x = saturate(1.0 - v*3.0);\nret = lerp(ret, pic, x.xxx);"),
        "float x = saturate(1.0 - v*3.0);\nret = lerp(ret, pic, vec3(x));"
    );
    // .yy → vec2
    assert_eq!(
        fix_scalar_swizzle_broadcast("float a = dot(n, n);\nvec2 b = a.yy;"),
        "float a = dot(n, n);\nvec2 b = vec2(a);"
    );
    // .rbg → vec3
    assert_eq!(
        fix_scalar_swizzle_broadcast("float s = sin(t);\nvec3 c = s.rbg;"),
        "float s = sin(t);\nvec3 c = vec3(s);"
    );
    // Should NOT touch vec3 variables
    assert_eq!(
        fix_scalar_swizzle_broadcast("vec3 v = tex2D(s, uv);\nret = v.xxx;"),
        "vec3 v = tex2D(s, uv);\nret = v.xxx;"
    );
}
```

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

### Step 2: Add `fix_scalar_assignment_broadcast()` pass

MilkDrop HLSL allows `vec3 var = scalar_expr;` (broadcasts scalar to
vec3). GLSL requires `vec3(scalar_expr)`. This causes the 14
InitializerType failures (plus a portion of category #1 InvalidStoreTypes
failures from compound `vec3 *= scalar`).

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

Wire it into `transpile_milkdrop()` at step 4e:

```rust
// 4e. Broadcast scalar RHS in vec assignments
let preprocessed = fix_scalar_assignment_broadcast(&preprocessed);
```

**Add unit tests:**

```rust
#[test]
fn test_fix_scalar_assignment_broadcast() {
    // vec3 = float literal
    assert_eq!(
        fix_scalar_assignment_broadcast("vec3 noise = 0.0;\n"),
        "vec3 noise = vec3(0.0);\n"
    );
    // vec3 = scalar variable
    assert_eq!(
        fix_scalar_assignment_broadcast("float l = lum(c);\nvec3 noise = l;\n"),
        "float l = lum(c);\nvec3 noise = vec3(l);\n"
    );
    // vec3 *= scalar (compound)
    assert_eq!(
        fix_scalar_assignment_broadcast("vec3 n = vec3(0.0);\nn *= 0.5;\n"),
        "vec3 n = vec3(0.0);\nn *= vec3(0.5);\n"
    );
    // Should NOT touch vec3 = vec3 expr
    assert_eq!(
        fix_scalar_assignment_broadcast("vec3 a = tex2D(s, uv).xyz;\n"),
        "vec3 a = tex2D(s, uv).xyz;\n"
    );
}
```

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_fix_scalar_assignment_broadcast -- --nocapture
```

Expected: 14 InitializerType failures disappear.

---

### Step 3: Add `fix_mixed_type_comparisons()` pass

MilkDrop HLSL allows `vec3 >= float` (broadcasts scalar, returns bool3
then auto-casts to float3). GLSL requires matching types in comparisons.
This causes 2 of the InvalidBinaryOperandTypes failures
(`Bi + Tri` arithmetic is closely related and should be addressed by
the same pass).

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

Wire it into `transpile_milkdrop()` at step 4f:

```rust
// 4f. Fix mixed-type comparisons (vec3 >= float → vec3 >= vec3(float))
let preprocessed = fix_mixed_type_comparisons(&preprocessed);
```

**Add unit tests:**

```rust
#[test]
fn test_fix_mixed_type_comparisons() {
    // vec3 noise *= (noise >= 0.4)
    assert_eq!(
        fix_mixed_type_comparisons("vec3 noise = tex2D(s,uv).xyz;\nnoise *= (noise >= 0.4);\n"),
        "vec3 noise = tex2D(s,uv).xyz;\nnoise *= (noise >= vec3(0.4));\n"
    );
    // vec3 * float
    assert_eq!(
        fix_mixed_type_comparisons("vec3 c = tex2D(s,uv).xyz;\nc *= 2.0;\n"),
        "vec3 c = tex2D(s,uv).xyz;\nc *= vec3(2.0);\n"
    );
    // Should NOT touch vec3 * vec3
    assert_eq!(
        fix_mixed_type_comparisons("vec3 a = tex2D(s,uv).xyz;\na *= b;\n"),
        "vec3 a = tex2D(s,uv).xyz;\na *= b;\n"
    );
}
```

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_fix_mixed_type_comparisons -- --nocapture
```

Expected: 2 InvalidBinaryOperandTypes failures disappear.

---

### Step 4: Add `fix_multicomponent_swizzle_write()` pass

MilkDrop HLSL allows `ret.yz = expr;` (writes to multiple components at
once). Naga's GLSL frontend rejects this with `InvalidAccess`. This
causes the 4 InvalidAccess failures (Geiss - Artifact 6 / 6b / 6d and
Geiss - Mandelbrot 9a4).

**What to do:**

Add a new function `fix_multicomponent_swizzle_write(glsl: &str) -> String`.

The function should:
1. Find patterns like `<ident>.<swizzle> = <expr>;` where swizzle has 2–4
   characters
2. Expand into individual component writes:
   - `ret.yz = expr;` → `ret.y = expr;\nret.z = expr;`
   - `ret.xy = expr;` → `ret.x = expr;\nret.y = expr;`
   - `ret.xyz = expr;` → `ret.x = expr;\nret.y = expr;\nret.z = expr;`
3. Only apply when the swizzle is a multi-component write (left-hand side
   of `=`), NOT a read (right-hand side)
4. The swizzle characters must be from `{x,y,z,w,r,g,b,a}` and not
   repeated (e.g. `.xx` is a valid 2-component write but `.xy` is too)

Wire it into `transpile_milkdrop()` at step 4g:

```rust
// 4g. Expand multi-component swizzle writes to individual assignments
let preprocessed = fix_multicomponent_swizzle_write(&preprocessed);
```

**Add unit tests:**

```rust
#[test]
fn test_fix_multicomponent_swizzle_write() {
    assert_eq!(
        fix_multicomponent_swizzle_write("ret.yz = ret.x;\n"),
        "ret.y = ret.x;\nret.z = ret.x;\n"
    );
    assert_eq!(
        fix_multicomponent_swizzle_write("ret.xy = vec2(0.0);\n"),
        "ret.x = vec2(0.0);\nret.y = vec2(0.0);\n"
    );
    // Should NOT touch reads (right-hand side)
    assert_eq!(
        fix_multicomponent_swizzle_write("vec3 a = ret.xyz;\n"),
        "vec3 a = ret.xyz;\n"
    );
}
```

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_fix_multicomponent_swizzle_write -- --nocapture
```

Expected: 4 InvalidAccess failures disappear.

---

### Step 5: Final verification and count

Run the full verification suite:

```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

Record the main preset failure count. Expected: at most
**38 failures remaining** (categories 4–14 — preamble gaps, per-pixel
storage, undeclared identifier, parse-error recovery). These are tracked
in follow-up plans.

**Done criteria** (all must hold):
- [ ] `cargo test --lib test_milk_presets_compilation` → 1516/1516 pass
- [ ] `cargo clippy --all-targets -- -D warnings` → 0 warnings
- [ ] No files outside `src/shaders/milkdrop.rs` modified
- [ ] `plans/README.md` updated

---

## Test plan

- New unit tests per pass: `test_fix_scalar_swizzle_broadcast`,
  `test_fix_scalar_assignment_broadcast`, `test_fix_mixed_type_comparisons`,
  `test_fix_multicomponent_swizzle_write`
- Pattern: follow existing `test_rewrite_reducible_overloads` at
  `milkdrop.rs:2219` — assert input → expected output
- Integration: `test_milk_presets_compilation` (1516 presets) is the
  regression gate

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo test --lib test_milk_presets_compilation` → 1516/1516 pass
- [ ] `cargo clippy --all-targets -- -D warnings` → 0 warnings
- [ ] New unit tests exist and pass for each new pass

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
