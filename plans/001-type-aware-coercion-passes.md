# Plan 001: Add type-aware coercion passes to fix remaining 25 shader compilation failures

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

25 MilkDrop presets in `test_milk_texture_loading_compilation` fail
compilation because the HLSL→GLSL transpiler does not handle MilkDrop's
loose type system — implicit scalar↔vector broadcasting, swizzle on
scalars, mixed-type comparisons, and multi-component swizzle writes. These
are the same root causes as the original Phase 1 failures but manifest in
different presets. Fixing them brings the texture-loading suite from 6/32
to 31/32 compiling presets (the 26th remaining failure is the
`_Mig_014_version2` InvalidAccess which is a Naga-level limitation).

The main 471-preset suite must remain fully green throughout.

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

## Commands you will need

| Purpose   | Command                                           | Expected on success                        |
|-----------|---------------------------------------------------|--------------------------------------------|
| Main test | `cargo test --lib test_milk_presets_compilation`  | 471/471 pass (0 failures)                  |
| Texture   | `cargo test --lib test_milk_texture_loading_compilation` | Fewer failures than 25 (decreasing)  |
| Clippy    | `cargo clippy --all-targets -- -D warnings`       | 0 new warnings                             |
| Full test | `cargo test --lib`                                | 223+ pass, ≤1 fail (texture test only)     |

## Scope

**In scope**:
- `src/shaders/milkdrop.rs` — add new GLSL rewriting passes, extend
  `fix_variable_shadowing`
- `src/shaders/milkdrop.rs` (test module) — new unit tests for each pass

**Out of scope**:
- `src/shaders/math_expr.rs` — per-pixel AST changes (separate effort)
- `src/shaders/transpile.rs` — general GLSL preprocessing (don't touch)
- `src/shaders/milkdrop_rewriter.rs` — HLSL token rewriter (don't touch)
- The `test_milk_texture_loading_compilation` test assertion — failures
  are expected until all passes land

## Git workflow

- Branch: `milkdrop-compat` (existing branch for this roadmap)
- Commit per sub-task
- Message style: descriptive, no conventional commits required

---

## Steps

### Step 1: Add `fix_scalar_swizzle_broadcast()` pass

MilkDrop HLSL allows `scalar.xxx` as a broadcast mechanism (e.g. `f.xxx`
→ `(f,f,f)`). GLSL has no field lookup on scalars. This causes the 8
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

Expected: 471/471 main presets pass, scalar swizzle test passes.

**STOP**: If `test_milk_presets_compilation` drops below 471, revert
this step and investigate which preset regressed.

---

### Step 2: Add `fix_scalar_assignment_broadcast()` pass

MilkDrop HLSL allows `vec3 var = scalar_expr;` (broadcasts scalar to
vec3). GLSL requires `vec3(scalar_expr)`. This causes the 9
InvalidStoreTypes failures.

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

Expected: 471/471 main presets pass.

---

### Step 3: Add `fix_mixed_type_comparisons()` pass

MilkDrop HLSL allows `vec3 >= float` (broadcasts scalar, returns bool3
then auto-casts to float3). GLSL requires matching types in comparisons.
This causes the 4 InvalidBinaryOperand failures.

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

Expected: 471/471 main presets pass.

---

### Step 4: Add `fix_multicomponent_swizzle_write()` pass

MilkDrop HLSL allows `ret.yz = expr;` (writes to multiple components at
once). Naga's GLSL frontend rejects this with `InvalidAccess`. This
causes the 1 InvalidAccess failure (_Mig_014_version2).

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

Expected: 471/471 main presets pass.

---

### Step 5: Fix InitializerType failures

The remaining 3 InitializerType failures (cope, martin - sparky
caleidoscope, ORB - Nova Sunrise) need targeted fixes:

1. **`vec3 var = scalar_literal;`** — already partially handled by
   `fix_variable_shadowing` but misses edge cases. After Step 2's
   `fix_scalar_assignment_broadcast` lands, these should be caught.

2. **`vec3 var = scalar_expr;`** — also handled by Step 2.

3. **`int var = float_literal;` with comments or complex expressions** —
   the existing `fix_variable_shadowing` handles simple cases but may miss
   expressions like `int depth = float_var;`.

For this step:
1. Run `cargo test --lib test_milk_texture_loading_compilation` after
   Steps 1–4 land
2. Check which InitializerType failures remain
3. For any remaining, extend `fix_variable_shadowing` to handle the
   specific pattern

**Verify**:
```
cargo test --lib test_milk_presets_compilation -- --nocapture
```

Expected: 471/471 still pass.

---

### Step 6: Final verification and count

Run the full verification suite:

```
cargo test --lib test_milk_presets_compilation -- --nocapture
cargo test --lib test_milk_texture_loading_compilation -- --nocapture
cargo clippy --all-targets -- -D warnings
cargo test --lib
```

Record the texture-loading failure count. Expected: significantly fewer
than 25 (target: ≤10).

**Done criteria** (all must hold):
- [ ] `cargo test --lib test_milk_presets_compilation` → 471/471 pass
- [ ] `cargo clippy --all-targets -- -D warnings` → 0 warnings
- [ ] `cargo test --lib test_milk_texture_loading_compilation` → ≤10 failures
- [ ] No files outside `src/shaders/milkdrop.rs` modified
- [ ] `plans/README.md` updated

---

## Test plan

- New unit tests per pass: `test_fix_scalar_swizzle_broadcast`,
  `test_fix_scalar_assignment_broadcast`, `test_fix_mixed_type_comparisons`,
  `test_fix_multicomponent_swizzle_write`
- Pattern: follow existing `test_rewrite_reducible_overloads` at
  `milkdrop.rs:2219` — assert input → expected output
- Integration: `test_milk_presets_compilation` (471 presets) is the
  regression gate; `test_milk_texture_loading_compilation` tracks progress

## Done criteria

Machine-checkable. ALL must hold:

- [ ] `cargo test --lib test_milk_presets_compilation` → 471/471 pass
- [ ] `cargo clippy --all-targets -- -D warnings` → 0 warnings
- [ ] `cargo test --lib test_milk_texture_loading_compilation` → fewer failures than 25
- [ ] No files outside `src/shaders/milkdrop.rs` modified (`git status`)
- [ ] New unit tests exist and pass for each new pass

## STOP conditions

Stop and report back (do not improvise) if:

- `test_milk_presets_compilation` drops below 471 after any step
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
  handling, a future Phase 7 would integrate these into the `math_expr`
  AST (see `src/shaders/math_expr.rs`)
- Future MilkDrop presets with unusual type patterns may still fail —
  the `shader-errors.log` output will identify them for triage
- The variable-type tracking (which vars are vec vs float) is heuristic
  based on declaration patterns. If a preset reassigns types (e.g. using
  a float variable as vec3 later), the heuristic may misclassify
