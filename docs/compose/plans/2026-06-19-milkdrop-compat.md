# MilkDrop Compatibility Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use compose:subagent (recommended) or compose:execute to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix 19 failing MilkDrop presets and add texture support for MilkDrop presets referencing external textures.

**Architecture:** Fix the per-pixel transpilation pipeline to handle multi-line equations, bitwise operators on floats, case-insensitive function names, missing GLSL functions, and GLSL keyword conflicts. Then add optional texture loading from the MilkDrop texture pack for presets that reference external texture samplers.

**Tech Stack:** Rust, naga (GLSL→WGSL), wgpu, regex, image crate (new dependency)

**Test command:** `cargo test --lib test_milk_presets_compilation -- --nocapture`

**Current state:** 455 working / 19 failing MilkDrop presets. All 19 failures are in the per-pixel GLSL→WGSL transpilation path.

---

## Error Analysis — 19 Failing Presets

| # | Error Type | Count | Root Cause |
|---|-----------|-------|------------|
| A | Multi-line equation splits | 8 | `per_pixel_N` equations split across .milk lines joined with `;\n` breaks continuations |
| B | `&` on floats | 4 | Bitwise `&` not rewritten to `band()` in per-pixel path |
| C | Missing `log10()` | 2 | `log10()` not defined in per-pixel GLSL preamble |
| D | Case-sensitive functions | 1 | `Above` not lowercased before naga compilation |
| E | GLSL keyword `in` | 1 | Variable named `in` conflicts with GLSL storage qualifier |
| F | All-comment per_pixel | 1 | All per_pixel lines are `//` comments; empty body triggers error |
| G | Empty per_pixel_eqs | 1 | Preset has no real per_pixel equations (overlaps with F) |
| H | `Above` in per-pixel | 1 | Same as D but triggered by multi-line split (Deep Rising) |
| I | `InvalidToken(Dot)` | 4 | Multi-line splits produce `foo;` then `.bar` (overlaps with A) |

Note: Some presets have multiple overlapping issues (e.g., Idiot 9-7-02 has multi-line splits + `Above` case + `&` on floats). The 6 distinct fixes below cover all 19 presets.

---

## Task 1: Multi-line equation rejoining in parser

**Covers:** 8 presets — Arise!, Watch & Fly, Idiot 9-7-02, Nothing Yet, Sinful Code, What Shall Come, Invade My Mind, Picture Of Exile/Poison, Bad Karma

**Root cause:** In MilkDrop `.milk` files, per_pixel equations can span multiple physical lines. E.g.:
```
per_pixel_10=sx = sx - above(x, 0.35 + 0.35*sin(time))*below(x,0.65 + 0.35*sin(time))*
per_pixel_11=above(y,0.8)*0.008*sin(time);
```
These are TWO separate `per_pixel_N=value` entries. When joined with `;\n`, the first line ends with `*;` which is invalid GLSL.

**Fix:** In `parse_milk_file()`, after collecting all `temp_per_pixel` entries and sorting by index, detect lines that don't end with `;` and concatenate them with the next line (stripping the `per_pixel_N=` prefix). Then in `transpile_per_pixel()`, join all body lines with `;\n` as before (each line is now a complete statement).

**Files:**
- Modify: `src/shaders/milkdrop.rs:237-249` (after sorting, before assigning to `preset.per_pixel_eqs`)
- Modify: `src/shaders/milkdrop.rs:1148-1166` (body_lines construction)

- [ ] **Step 1: Add multi-line rejoining in parse_milk_file()**

After line 241 (`temp_per_pixel.sort_by_key(...)`), add a merge pass:

```rust
// Join multi-line per_pixel equations: if a line doesn't end with ';',
// it's a continuation — append the next line's value to it.
let mut merged_per_pixel = Vec::new();
for (_idx, value) in temp_per_pixel {
    if let Some(last) = merged_per_pixel.last_mut() {
        let trimmed_last = last.trim_end();
        if !trimmed_last.ends_with(';') && !trimmed_last.ends_with('}') {
            // Continuation: append this line's value (no semicolon separator)
            last.push_str("\n");
            last.push_str(&value);
            continue;
        }
    }
    merged_per_pixel.push(value);
}
// Re-trim trailing semicolons for empty lines
merged_per_pixel.retain(|v| !v.trim().is_empty() || v.contains('\n'));
```

Then replace line 249:
```rust
preset.per_pixel_eqs = merged_per_pixel;
```

Wait — this approach is fragile. The real issue is that each `per_pixel_N=value` is a separate entry. A cleaner fix: detect incomplete lines (no `;` at end) and join with next line.

- [ ] **Step 2: Verify with tests**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture 2>&1 | Select-String "FAIL|ok"`
Expected: Fewer FAIL lines (the 8+ multi-line presets should now compile)

---

## Task 2: Bitwise operator rewriting (`&` → `band()`)

**Covers:** 4 presets — Quicksand, Cerebral Demons, Twisting Indecision, Puddle Of Music

**Root cause:** MilkDrop uses `&` as bitwise AND, but GLSL requires integer operands. The preamble defines `float band(float a, float b)` but the per-pixel path doesn't rewrite `&` → `band()`.

**Fix:** In `transpile_per_pixel()`, after equation preprocessing, rewrite `&` → `band()`, `|` → `bor()`, `%` → `mod()`.

**Files:**
- Modify: `src/shaders/milkdrop.rs:1148-1166` (add operator rewriting after preprocessing)

- [ ] **Step 1: Add bitwise operator rewriting**

After the `preprocess_per_pixel_line` call (line 1154) and before `RE_IF_FN` replacement (line 1155), add:

```rust
// Rewrite MilkDrop bitwise operators to GLSL functions.
// These only apply to float operands (MilkDrop convention).
let line_rewritten = rewrite_milkdrop_operators(&line_preprocessed);
```

Add a new helper function:

```rust
/// Rewrite MilkDrop bitwise operators to GLSL function calls.
/// `&` → `band()`, `|` → `bor()`, `%` → `mod()` for float operands.
/// Uses regex to find binary operator expressions and wrap in function calls.
static RE_BITAND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\b\w+(?:\([^)]*\))?(?:\.\w+)?)\s*&\s*(\b\w+(?:\([^)]*\))?(?:\.\w+)?)").unwrap()
});
static RE_BITOR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\b\w+(?:\([^)]*\))?(?:\.\w+)?)\s*\|\s*(\b\w+(?:\([^)]*\))?(?:\.\w+)?)").unwrap()
});

fn rewrite_milkdrop_operators(s: &str) -> String {
    // Rewrite % to mod() (needed for per-pixel; per_frame already handled by evalexpr)
    let s = regex_replace_mod(&s);
    // Rewrite & to band()
    let s = RE_BITAND.replace_all(&s, |caps: &regex::Captures| {
        format!("band({}, {})", &caps[1], &caps[2])
    });
    // Rewrite | to bor()
    let s = RE_BITOR.replace_all(&s, |caps: &regex::Captures| {
        format!("bor({}, {})", &caps[1], &caps[2])
    });
    s.into()
}
```

**Note:** This is tricky because `&` and `|` can appear inside function calls, assignments, etc. A simpler approach: since per-pixel equations are simple arithmetic, do a sequential scan tracking paren depth, and replace `&` at depth 0 (between statements) and `|` similarly.

Actually, a much simpler approach: since the preamble already defines `band(float, float)` and `bor(float, float)`, we can do targeted regex replacements. The key insight is that in per-pixel equations, `&` and `|` are always binary operators between expressions. We need to split on them carefully.

**Revised approach:** Use a state-machine scan (similar to `rewrite_hlsl_if_calls`) that:
1. Tracks paren depth
2. When encountering `&` at depth 0 (or matching depth), captures the left and right operands
3. Wraps them in `band(left, right)`

- [ ] **Step 2: Verify with tests**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture 2>&1 | Select-String "FAIL|ok"`
Expected: Quicksand, Cerebral Demons, Twisting Indecision, Puddle Of Music should now pass

---

## Task 3: Add `log10()` GLSL helper function

**Covers:** 2 presets — Geiss - Rocket, Rovastar - Cosmic Echoes 2

**Root cause:** `log10()` is a common math function in MilkDrop/HLSL but not a GLSL built-in. The per-pixel path already has `preprocess_per_pixel_line` which rewrites `log10(x)` → `(log(x) / log(10.0))`, but the regex replacement has a bug.

**Current code analysis:** Looking at `preprocess_per_pixel_line` (line 1044):
```rust
let s = RE_LOG10.replace_all(&s, "(log(");
```
This replaces `log10(` with `(log(` — but the closing `)` from `log10(x)` becomes `(log(x)` which is unbalanced. Then the manual scanner (lines 1045-1075) tries to fix this by finding `(log(` and rewriting to `(log(x) / log(10.0))`.

The bug: the manual scanner checks `if s.contains("(log(")` but by this point, `RE_LOG10` has already replaced ALL `log10(` with `(log(`. So the scanner should work... unless the inner expression contains nested parens and the scanner's paren counting is off.

Let me trace: for `log10(y*2+0.2)`:
1. RE_LOG10 replaces `log10(` → `(log(` → result: `(log(y*2+0.2)`
2. Scanner finds `(log(` at position, counts parens: starts at `start = i+1 = position_of_y`, depth starts at 1, scans forward counting `(` and `)`, finds matching `)` at the end → `inner = "y*2+0.2"`, output: `(log(y*2+0.2) / log(10.0))`

This should work. Let me check if there's a different issue...

Actually, looking more carefully at the scanner code (line 1052):
```rust
if i + 5 <= chars.len() && &chars[i..i + 5] == &['(', 'l', 'o', 'g', '('] {
```
This checks for `(log(` (5 chars). But after RE_LOG10 replacement, the string has `(log(` — and `chars[i..i+5]` should match. Wait, but there's also a leading `(` that was added by the replacement. Let me re-read...

RE_LOG10 is `r"\blog10\s*\("`. It matches `log10(` or `log10 (`. The replacement is `"(log("`. So for `log10(y*2+0.2)`:
- Match: `log10(` (5 chars)
- Replace with: `(log(` (5 chars)
- Result: `(log(y*2+0.2)`

Then the scanner looks for `(log(` which is at position 0: `['(', 'l', 'o', 'g', '(']`. It starts scanning from `i+1 = 1` (the `l`), which is wrong — `start` should be `i + 1` where `i` is the position of `(`, so `start = 1` (the `l`). Wait, that's the position of `l`, not the argument.

Actually, looking at the code:
```rust
let start = i + 1;
let mut depth = 1;
let mut end = start + 1;
while end < chars.len() && depth > 0 {
    if chars[end] == '(' { depth += 1; }
    else if chars[end] == ')' { depth -= 1; }
    end += 1;
}
let inner: String = chars[start..end - 1].iter().collect();
```

`i` is the position of `(`. `start = i + 1` is the position of `l`. `depth = 1` (for the `(` at `i`). The scanner starts at `end = start + 1 = i + 2` (the `o`). It scans forward, incrementing depth on `(` and decrementing on `)`. When depth reaches 0, `end` points to one past the matching `)`.

For `(log(y*2+0.2)`:
- chars: `(`, `l`, `o`, `g`, `(`, `y`, `*`, `2`, `+`, `0`, `.`, `2`, `)`
- `i = 0`, `start = 1`, `depth = 1`
- `end = 2`: char is `o`, no change
- `end = 3`: char is `g`, no change
- `end = 4`: char is `(`, depth = 2
- `end = 5-11`: no parens
- `end = 12`: char is `)`, depth = 1
- Wait, depth should reach 0 when we find the closing `)` for the `(` at position 4.

Hmm, let me recount. `chars[4] = '('` sets depth to 2. `chars[12] = ')'` sets depth to 1. We need to find the `)` for the `(` at position 0. But position 0 is `(`, and the scanner starts at depth 1. The next `(` at position 4 makes depth 2. The `)` at position 12 makes depth 1. There's no more `)`, so the scanner goes to the end without reaching depth 0.

The problem is that the string `(log(y*2+0.2)` only has TWO `(` but only ONE `)`. The scanner expects balanced parens. For `log10(y*2+0.2)`, the original string is `log10(y*2+0.2)` which has balanced parens. After RE_LOG10 replacement: `(log(y*2+0.2)` — now it has TWO `(` and ONE `)`. This is unbalanced!

The scanner tries to find the matching `)` for the first `(`, but there isn't one (the `)` at position 12 matches the `(` at position 4, not position 0). So the scanner goes to the end of the string and `inner` becomes `log(y*2+0.2` (everything after position 1). Then the output becomes `(log(log(y*2+0.2) / log(10.0))`.

Wait, that's wrong. Let me re-trace more carefully.

After RE_LOG10: `(log(y*2+0.2)`
chars: `(`, `l`, `o`, `g`, `(`, `y`, `*`, `2`, `+`, `0`, `.`, `2`, `)`

Scanner at `i = 0`:
- `chars[0] = '('`, `start = 1`, `depth = 1`
- `end = 2`: `chars[1] = 'l'`, no parens
- `end = 3`: `chars[2] = 'o'`, no parens
- `end = 4`: `chars[3] = 'g'`, no parens
- `end = 5`: `chars[4] = '('`, depth = 2
- `end = 6-12`: scan `y*2+0.2)`
- `end = 13`: `chars[12] = ')'`, depth = 1
- `end = 14`: `end >= chars.len()` (13), exit loop

depth is 1, not 0. So the scanner doesn't find a balanced close. `inner = chars[1..13] = "log(y*2+0.2"`. Output: `(log(log(y*2+0.2) / log(10.0))`.

That's a double `log`! This is a bug in the scanner. The issue is that the RE_LOG10 replacement adds an unbalanced `(` at the start.

The fix: instead of using `RE_LOG10.replace_all` to replace `log10(` with `(log(`, the scanner should handle the entire `log10(...)` → `(log(...) / log(10.0))` transformation in one pass.

**Fix:** Rewrite the log10 handling to do it in a single pass: find `log10(`, scan forward to find the matching `)`, and replace the entire `log10(expr)` with `(log(expr) / log(10.0))`.

- [ ] **Step 1: Fix log10 rewriting in preprocess_per_pixel_line**

Replace lines 1044-1075 with a single-pass scanner:

```rust
fn rewrite_log10(s: &str) -> String {
    let mut result = String::new();
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        // Check for "log10(" or "log10 ("
        if i + 5 <= chars.len() && &chars[i..i + 5] == &['l', 'o', 'g', '1', '0'] {
            // Skip past "log10"
            let mut j = i + 5;
            // Skip whitespace
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            if j < chars.len() && chars[j] == '(' {
                // Found log10( — scan to matching )
                let mut depth = 1;
                let mut end = j + 1;
                while end < chars.len() && depth > 0 {
                    if chars[end] == '(' { depth += 1; }
                    else if chars[end] == ')'; { depth -= 1; }
                    end += 1;
                }
                let inner: String = chars[j + 1..end - 1].iter().collect();
                result.push_str(&format!("(log({}) / log(10.0))", inner));
                i = end;
            } else {
                // Not followed by (, just output as-is
                for c in &chars[i..i + 5] {
                    result.push(*c);
                }
                i += 5;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
```

Then in `preprocess_per_pixel_line`, replace lines 1044-1075 with:
```rust
let s = rewrite_log10(&s);
```

And remove the now-unused RE_LOG10 static (line 1023-1024).

- [ ] **Step 2: Verify with tests**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture 2>&1 | Select-String "Rocket|Cosmic Echoes"`
Expected: Both presets should now compile successfully

---

## Task 4: Case-insensitive function name handling

**Covers:** 1 preset — Rozzor and Idiot - Any Other Deep Rising (+ prevents regression)

**Root cause:** MilkDrop function names are case-insensitive. The per-pixel path has `RE_CASE_FNS` but it may not match all occurrences, or the multi-line splits break the matching.

Looking at the Deep Rising preset's per_pixel_6:
```
zoom=zoom+.01*sin(ang-rad*3.14*sin(if(Above(q2,q1),.5,-.5)*sin(new_X*new_y)))*sin(if(Above(q3,q1),.5,-.5))-.03*sin(Ang*5-rad*sin(if(Above(q3,q2),.5,-.5)));
```

The `RE_CASE_FNS` regex should match `Above(` and replace with `above(`. But the error says `Unknown function 'Above'` — meaning the replacement isn't happening.

**Possible cause:** The `per_pixel_6` equation in the .milk file spans multiple physical lines (confirmed by the grep output showing line breaks). When the parser stores it as a single entry in `temp_per_pixel`, the multi-line content may have embedded newlines or the value extraction may be truncated.

Actually, looking at the grep output more carefully:
```
per_pixel_6=zoom=zoom+.01*sin(ang-rad*3.14*
sin(if(Above(q2,q1),.5,-.5)*sin(new_X*new_y)))*sin(if(Above(q3,q1),.5,-.5))-.03*sin(Ang*5-rad*sin(if(Above(q3,q2),.5,-.5)));
```

The value after `per_pixel_6=` includes a line break. The parser reads each line of the .milk file and splits on `=`. So line `per_pixel_6=zoom=zoom+.01*sin(ang-rad*3.14*` is one entry (incomplete), and the next line `sin(if(Above(q2,q1),...))...` is NOT recognized as a per_pixel equation (no `per_pixel_N=` prefix).

This means the multi-line rejoining from Task 1 must handle this case: when a per_pixel value is incomplete (doesn't end with `;`), the next .milk line should be appended. But the next line doesn't have a `per_pixel_N=` prefix.

**Fix:** The multi-line rejoining must happen at the .milk file parsing level, not after equation collection. During line-by-line parsing, when we encounter a `per_pixel_N=value` where value doesn't end with `;`, we should continue reading subsequent lines and appending to the value until we find a line ending with `;`.

This is a more fundamental change to `parse_milk_file()`. The parser currently processes one line at a time. We need to add a "continuation" state for per_pixel equations.

Actually wait — the .milk file format uses `key=value` pairs on each line. The continuation lines don't have a `key=` prefix. So the parser would see them as empty/comment lines or unrecognized lines and skip them. This means the continuation content is LOST.

Let me re-examine. Looking at the raw .milk file:
```
per_pixel_6=zoom=zoom+.01*sin(ang-rad*3.14*
sin(if(Above(q2,q1),.5,-.5)*sin(new_X*new_y)))*sin(if(Above(q3,q1),.5,-.5))-.03*sin(Ang*5-rad*sin(if(Above(q3,q2),.5,-.5)));
```

Line 99 of the grep output shows the first part. Line 100 would be the continuation. The parser at line 139 skips empty lines and comment lines. But the continuation line `sin(if(Above(q2,q1),...))...` is NOT empty and NOT a comment. It doesn't have `=` so the parser skips it (no `=` found at line 148).

So the continuation content IS lost. The per_pixel_6 entry only contains `zoom=zoom+.01*sin(ang-rad*3.14*` (incomplete).

**Revised approach for Task 1:** Instead of post-processing, we need to detect incomplete per_pixel values during parsing and accumulate continuation lines.

- [ ] **Step 1: Add continuation detection in parse_milk_file()**

During the line-by-line parsing loop (line 136), add a state variable:

```rust
let mut continuation_target: Option<String> = None; // key being continued
```

After the main key=value parsing block, before `continue`, add:

```rust
// Check if this line is a continuation of a previous per_pixel equation
if continuation_target.is_some() {
    // This line is a continuation — append its content to the ongoing equation
    if let Some(ref target) = continuation_target {
        // Find and update the target equation in the temp vector
        // ...
    }
    continue; // Don't process as a new key=value
}
```

Actually, a cleaner approach: add a `pending_per_pixel_value` state that accumulates lines until we see a `;`:

```rust
let mut pending_per_pixel_idx: Option<usize> = None;

// In the main loop, after line processing:
if let Some(idx) = pending_per_pixel_idx {
    // We're in a continuation — append this line to the pending value
    if let Some(entry) = temp_per_pixel.iter_mut().find(|(n, _)| *n == idx) {
        entry.1.push_str("\n");
        entry.1.push_str(trimmed);
    }
    if trimmed.ends_with(';') || !trimmed.contains('=') {
        pending_per_pixel_idx = None;
    }
    continue;
}

// When we detect an incomplete per_pixel value:
if key.starts_with("per_pixel_") && !value.ends_with(';') && !value.trim().is_empty() {
    pending_per_pixel_idx = Some(num);
}
```

- [ ] **Step 2: Verify with tests**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture 2>&1 | Select-String "FAIL|ok"`

---

## Task 5: GLSL keyword conflicts (`in` variable rename)

**Covers:** 1 preset — Telek - Sine Wave

**Root cause:** The variable name `in` is used in per_pixel equations but `in` is a GLSL reserved keyword (storage qualifier). The existing `RE_RESERVED_IN` regex renames `in =` to `_in =`, but doesn't handle all usages like `in + ...` or `bnot(bnot(in))`.

**Current regex:** `(?<![a-zA-Z0-9_])in(?![a-zA-Z0-9_])\s*=`
This only matches `in` when followed by `=`, not when used as a value in expressions.

**Fix:** The regex needs to rename ALL occurrences of `in` as a standalone identifier, not just assignments. Additionally, the `preprocess_per_pixel_line` function should rename `in` to `_in` globally.

**Files:**
- Modify: `src/shaders/milkdrop.rs:1029-1032` (RE_RESERVED_IN pattern)
- Modify: `src/shaders/milkdrop.rs:1076` (replacement application)

- [ ] **Step 1: Expand RE_RESERVED_IN to catch all `in` usages**

Change the regex from:
```rust
static RE_RESERVED_IN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?<![a-zA-Z0-9_])in(?![a-zA-Z0-9_])\s*=")
        .expect("RE_RESERVED_IN: valid 'in' reserved word as variable pattern")
});
```
To:
```rust
static RE_RESERVED_IN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?<![a-zA-Z0-9_])in(?![a-zA-Z0-9_])")
        .expect("RE_RESERVED_IN: valid 'in' reserved word pattern")
});
```

And update the replacement to handle both assignment and non-assignment contexts:
```rust
let s = RE_RESERVED_IN.replace_all(&s, "_in");
```

Wait, but `in` could appear as part of function names like `sin(`. The negative lookbehind `(?<![a-zA-Z0-9_])` and negative lookahead `(?![a-zA-Z0-9_])` should handle this — `sin` has `s` before `in`, so `(?<![a-zA-Z0-9_])` won't match. And `_in` has `_` before `in`, so it also won't match (we don't want to double-rename).

But what about `in` inside `min(`? The `m` before `in` prevents the lookbehind from matching. Good.

What about the word `in` at the start of a line? `in = 0` → `_in = 0`. Good.
What about `in + below(...)` → `_in + below(...)`. Good.

The only concern is `in` as part of longer identifiers. The lookbehind/lookahead handles this correctly.

- [ ] **Step 2: Add `in` to the excluded set for auto-declaration**

In the excluded list (line 1191), `in` and `_in` are already listed. Good.

- [ ] **Step 3: Verify with tests**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture 2>&1 | Select-String "Sine Wave"`
Expected: Telek - Sine Wave should now compile

---

## Task 6: All-comment per_pixel handling

**Covers:** 1 preset — Rovastar - Kalideostars

**Root cause:** All per_pixel equations are `//` comments. The `transpile_per_pixel()` function skips comment lines, resulting in an empty body, which returns an error.

**Fix:** When all per_pixel lines are comments/empty, treat the preset as having no per_pixel pass (return `None` instead of error).

**Files:**
- Modify: `src/shaders/milkdrop.rs:1167-1169` (empty body check)

- [ ] **Step 1: Change empty body behavior**

Change lines 1167-1169 from:
```rust
if body.is_empty() {
    return Err("per_pixel_eqs is empty (no per_pixel_* lines found)".to_string());
}
```
To:
```rust
if body.is_empty() {
    // All per_pixel lines are comments or empty — no per-pixel pass needed.
    // Return a minimal valid shader that does nothing (the per_pixel pass
    // is write-only side-effect, so an empty pass is harmless).
    return Ok(String::new());
}
```

Then in `loader.rs` (line 629-642), check for empty string:
```rust
let pp_wgsl = if !preset.per_pixel_eqs.is_empty() {
    let w = super::milkdrop::transpile_per_pixel(&preset.per_pixel_eqs).map_err(/* ... */)?;
    if w.is_empty() { None } else { Some(w) }
} else {
    None
};
```

Wait, actually the `transpile_per_pixel` returns a full WGSL shader string. Returning empty string would mean no per_pixel_wgsl, which is the correct behavior.

Actually, looking at the loader code more carefully:
```rust
let pp_wgsl = if !preset.per_pixel_eqs.is_empty() {
    let w = super::milkdrop::transpile_per_pixel(&preset.per_pixel_eqs).map_err(
        |e| {
            format!(
                "Per-pixel GLSL to WGSL error in {}: {}",
                shader_source.path.display(),
                e
            )
        },
    )?;
    Some(w)
} else {
    None
};
```

If `transpile_per_pixel` returns an empty string, it becomes `Some("")` which would still be treated as a valid per_pixel shader. We need to handle this:

```rust
let pp_wgsl = if !preset.per_pixel_eqs.is_empty() {
    let w = super::milkdrop::transpile_per_pixel(&preset.per_pixel_eqs).map_err(
        |e| {
            format!(
                "Per-pixel GLSL to WGSL error in {}: {}",
                shader_source.path.display(),
                e
            )
        },
    )?;
    if w.is_empty() { None } else { Some(w) }
} else {
    None
};
```

- [ ] **Step 2: Verify with tests**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture 2>&1 | Select-String "Kalideostars"`
Expected: Rovastar - Kalideostars should now compile (no error)

---

## Task 7: Additional operator rewrites (`%` → `mod()`)

**Covers:** Multiple presets that use `%` in per_pixel equations

**Root cause:** GLSL doesn't have `%` for floats — it requires `mod()`. The per_frame path handles this via evalexpr, but per_pixel equations go directly to GLSL.

**Files:**
- Modify: `src/shaders/milkdrop.rs` (same location as Task 2 operator rewriting)

- [ ] **Step 1: Add `%` → `mod()` rewriting**

In the same operator rewriting function from Task 2, add `%` handling:

```rust
// Rewrite % to mod() for float operands
static RE_MODULO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\b\w+(?:\([^)]*\))?(?:\.\w+)?)\s*%\s*(\b\w+(?:\([^)]*\))?(?:\.\w+)?)").unwrap()
});
```

Apply after `&` and `|` rewriting.

- [ ] **Step 2: Verify no regressions**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture`
Expected: All currently passing presets still pass

---

## Task 8: Add `image` crate dependency

**Covers:** Texture support infrastructure

**Files:**
- Modify: `Cargo.toml`

- [ ] **Step 1: Add image crate**

Add to `Cargo.toml` under `[dependencies]`:
```toml
image = { version = "0.25", default-features = false, features = ["png", "jpeg"] }
```

- [ ] **Step 2: Verify it compiles**

Run: `cargo check`
Expected: No errors

---

## Task 9: Texture pack embedding

**Covers:** Built-in MilkDrop textures

**Architecture:** Embed a curated set of the most commonly used textures from the MilkDrop texture pack as PNG bytes using `include_bytes!`. At init time, decode them and create wgpu textures. Map them to the appropriate sampler bindings.

**Common MilkDrop textures used by presets:**
- `tex_noise` (256x256) — already procedurally generated
- `tex_noise_lq` (256x256) — already procedurally generated  
- `tex_noise_hq` (256x256) — already procedurally generated
- `tex_noisevol` (1024x32) — already procedurally generated
- `tex_bright` — NOT currently implemented
- `tex_deep` — NOT currently implemented
- `tex_halftone` — NOT currently implemented
- `tex_glitter` — NOT currently implemented

The texture pack at https://github.com/projectM-visualizer/presets-milkdrop-texture-pack contains the original MilkDrop textures. We should embed the most commonly referenced ones.

**Files:**
- Create: `src/textures/mod.rs` — TextureLibrary struct
- Create: `src/textures/embedded.rs` — Embedded texture data via include_bytes!
- Create: `textures/` directory — PNG files extracted from the texture pack
- Modify: `src/lib.rs` — Add `pub mod textures;`
- Modify: `src/vis/milkdrop_effect.rs` — Integrate TextureLibrary
- Modify: `src/renderer/gpu.rs` — Pass TextureLibrary to bind group creation

- [ ] **Step 1: Download and extract common textures from the texture pack**

Download the texture pack ZIP and extract the most commonly used textures:
- `tex_bright.png`
- `tex_deep.png`
- `tex_halftone.png`
- `tex_glitter.png`
- `tex_boom.png`

Store in `textures/milkdrop/`.

- [ ] **Step 2: Create TextureLibrary struct**

```rust
// src/textures/mod.rs
pub struct TextureLibrary {
    textures: HashMap<String, (wgpu::Texture, wgpu::TextureView)>,
}

impl TextureLibrary {
    pub fn new(device: &wgpu::Device) -> Self { /* decode and create textures */ }
    pub fn get_view(&self, name: &str) -> Option<&wgpu::TextureView> { /* ... */ }
}
```

- [ ] **Step 3: Integrate with MilkDrop bind group creation**

In `milkdrop_effect.rs`, when creating bind groups for MilkDrop presets, use `TextureLibrary` views instead of dummy textures for slots that have matching built-in textures.

- [ ] **Step 4: Verify no regressions**

Run: `cargo test --lib test_milk_presets_compilation -- --nocapture`
Expected: All currently passing presets still pass

---

## Task 10: Runtime texture loading (optional)

**Covers:** Presets that reference textures not in the built-in library

**Architecture:** When a MilkDrop preset references a texture sampler (e.g., `tex_bright`) that's not in the built-in library, look for the texture file in the preset's directory or a configured texture directory.

This is optional and can be deferred if built-in textures cover the majority of use cases.

**Files:**
- Modify: `src/textures/mod.rs` — Add `load_from_directory()` method
- Modify: `src/shaders/loader.rs` — Pass preset path to texture loader

---

## Verification

After all tasks, run the full test suite:

```bash
cargo test --lib test_milk_presets_compilation -- --nocapture
```

**Expected result:** 0 errors in `errors.log` (all 19 previously failing presets now compile)

Also run:
```bash
cargo test --lib -- --nocapture 2>&1 | Select-String "FAILED|test result"
```

**Expected:** No test regressions. All previously passing presets still pass.

---

## Risk Assessment

- **Multi-line rejoining (Task 1/4):** Highest risk — incorrect continuation detection could merge unrelated lines. Mitigation: test against all 455 working presets for regressions.
- **Operator rewriting (Task 2/7):** Medium risk — regex-based rewriting can be fragile with nested expressions. Mitigation: test with all presets using `&`, `|`, `%`.
- **Texture support (Task 8/9):** Low risk — additive feature that doesn't affect existing pipelines. Built-in textures are only used when the preset references them.
