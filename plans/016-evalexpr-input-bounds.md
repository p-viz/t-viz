# Plan 016: Add expression depth/nesting limits to evalexpr calls

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat cbbbf10..HEAD -- src/shaders/equation_parser.rs src/shaders/math_engine.rs`
> If either file changed, verify the `build_operator_tree` call at
> `equation_parser.rs:141` matches the excerpt; on a mismatch, treat it as
> a STOP condition.

## Status

- **Priority**: P2
- **Effort**: M
- **Risk**: LOW
- **Depends on**: none
- **Category**: security
- **Planned at**: commit `cbbbf10`, 2026-06-17

## Why this matters

`evalexpr`'s `build_operator_tree()` is called on untrusted MilkDrop equation strings at `src/shaders/equation_parser.rs:141` with no input validation. Pathologically nested expressions (e.g., `((((...))))` thousands of levels deep) can cause:
- Stack overflow from deep recursive parsing (the 4MB thread stack may save us, but only for the first few thousand levels)
- CPU exhaustion on the main thread from parsing deeply nested ASTs in exponential time relative to depth
- evalexpr version 8.0 has no built-in recursion limit

## Current state

`src/shaders/equation_parser.rs`, lines 123–150:
```rust
pub fn parse_equations(eqs: &[String]) -> Vec<Node> {
    let mut nodes = Vec::new();
    for eq in eqs {
        let clean_eq = if let Some(comment_pos) = eq.find("//") {
            &eq[..comment_pos]
        } else {
            eq
        };
        let eq_rewritten = rewrite_buffer_expressions(clean_eq);
        let elements = parse_to_elements(&eq_rewritten);
        let statements = split_by_char(&elements, ';');
        for stmt in statements {
            let prep = preprocess_elements_raw(&stmt);
            let trimmed = prep.trim();
            if trimmed.is_empty() {
                continue;
            }
            let trimmed_lower = trimmed.to_lowercase();
            match build_operator_tree(&trimmed_lower) {
                Ok(node) => nodes.push(node),
                Err(e) => {
                    tracing::warn!("Failed to parse equation '{}': {}", trimmed_lower, e);
                }
            }
        }
    }
    nodes
}
```

There is no check on:
- Maximum expression string length
- Maximum nesting depth (parentheses count)
- Maximum token count

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Check     | `cargo check`            | exit 0              |
| Tests     | `cargo test -- shaders`  | all pass            |

## Scope

**In scope**:
- `src/shaders/equation_parser.rs` — add limits on nesting depth and expression length before calling `build_operator_tree()`
- `src/shaders/math_engine.rs` — add limits on context variable count / register use if unchecked

**Out of scope**:
- Changing evalexpr version
- Adding a timeout to expression evaluation (evalexpr doesn't support it)
- Changing the milkdrop equation format

## Git workflow

- Branch: `advisor/016-evalexpr-input-bounds`
- Commit message style: `security: add expression depth/length limits to evalexpr calls`
- Do NOT push or open a PR unless instructed.

## Steps

### Step 1: Add constants and a validation function

In `src/shaders/equation_parser.rs`, add at the top of the file:

```rust
/// Maximum nesting depth for MilkDrop equations. Prevents CPU exhaustion
/// from pathologically nested expressions in evalexpr's parser.
const MAX_EXPR_DEPTH: usize = 64;

/// Maximum length of a single equation statement in characters.
const MAX_EXPR_LENGTH: usize = 4096;
```

Add a validation function:
```rust
fn validate_equation(expr: &str) -> Result<(), &'static str> {
    if expr.len() > MAX_EXPR_LENGTH {
        return Err("Equation exceeds maximum length");
    }
    // Check nesting depth by counting unbalanced opening parens
    let mut depth = 0usize;
    for ch in expr.chars() {
        match ch {
            '(' | '[' => {
                depth += 1;
                if depth > MAX_EXPR_DEPTH {
                    return Err("Equation exceeds maximum nesting depth");
                }
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
            }
            _ => {}  // skip other chars
        }
    }
    Ok(())
}
```

**Verify**: `grep "MAX_EXPR_DEPTH\|MAX_EXPR_LENGTH\|fn validate_equation" src/shaders/equation_parser.rs` shows the new code.

### Step 2: Insert the check before `build_operator_tree`

In the `for stmt in statements` loop, after `let trimmed_lower = trimmed.to_lowercase();`, add:

```rust
if let Err(e) = validate_equation(&trimmed_lower) {
    tracing::warn!("Skipping invalid equation '{}': {}", trimmed_lower, e);
    continue;
}
```

**Verify**: `grep -A2 "validate_equation" src/shaders/equation_parser.rs` shows the validation call.

### Step 3: Add a check in math_engine.rs for per-frame context variables

In `src/shaders/math_engine.rs`, around the variable registration/counting, add a limit on the number of unique variables or registers that a single preset can define. This prevents a preset from exhausting memory by defining thousands of variables.

Add at the top of the relevant function:
```rust
const MAX_VARIABLES: usize = 1024;
```

And check before each new variable:
```rust
if variable_count >= MAX_VARIABLES {
    tracing::warn!("Preset defines too many variables (max {})", MAX_VARIABLES);
    break;
}
```

**Verify**: `grep "MAX_VARIABLES" src/shaders/math_engine.rs` shows the limit.

### Step 4: Build and test

```
cargo check
cargo test -- shaders
```
→ Both exit 0, all tests pass.

## Test plan

Run the shader tests which include equation parsing tests:
```
cargo test -- shaders
```
→ All pass. The 14 tests in `math_engine.rs` and tests in `equation_parser.rs` should continue passing (none use deeply nested expressions).

## Done criteria

- [ ] `equation_parser.rs` has `validate_equation()` with nesting depth ≤64 and max length 4096
- [ ] `build_operator_tree` is only called after `validate_equation` passes
- [ ] `math_engine.rs` has a variable count limit (≤1024)
- [ ] `cargo test -- shaders` exits 0
- [ ] No files outside `src/shaders/equation_parser.rs` and `src/shaders/math_engine.rs` are modified (`git status`)
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back if:
- The `parse_equations` function signature or structure has changed
- Any existing test uses expressions with >64 levels of nesting (>64 means something pathological)
- `cargo test -- shaders` fails

## Maintenance notes

The depth limit of 64 is generous — most MilkDrop equations use 2-5 levels. The length limit of 4096 characters covers all known MilkDrop presets. These are defense-in-depth measures; if evalexpr ever adds built-in recursion limits, these can be relaxed. The variable count limit of 1024 covers the MilkDrop spec (q1-q32 = 32, plus per-frame/per-vertex vars — 1024 is very generous).