# Plan 006: Tighten `pixels_to_grid` inner loop and drop dead bounds check

> **Executor instructions**: Follow this plan step by step. Run every
> verification command and confirm the expected result before moving to the
> next step. If anything in the "STOP conditions" section occurs, stop and
> report — do not improvise. When done, update the status row for this plan
> in `plans/README.md`.
>
> **Drift check (run first)**: `git diff --stat 6ecb537..HEAD -- src/transport/convert.rs src/engine/app.rs`
> If either file changed since this plan was written, compare the "Current
> state" excerpts against the live code before proceeding; on a mismatch,
> treat it as a STOP condition.

## Status

- **Priority**: P1
- **Effort**: S
- **Risk**: LOW
- **Depends on**: none
- **Category**: perf
- **Planned at**: commit `6ecb537`, 2026-06-12

## Why this matters

`pixels_to_grid` at `src/transport/convert.rs:41-123` runs every frame,
iterating each render pixel inside each grid cell. The inner loop at
lines 70-86 contains a dead bounds check and an unnecessary `u64`
promotion. The caller at `src/engine/app.rs:219` preallocates
`pixel_buffer` to exactly `width * height * 4` bytes, so the
`if idx + 2 < pixels.len()` check on line 73 is always true after the
first frame. The `r/g/b` are widened to `u64` (lines 74-76) just to be
summed (max value 3×255 = 765) and divided back to `u8` (lines 89-91) —
`u32` is enough. With a typical 1280×960 grid at scale 4, the inner
loop runs ~19.7M times per frame; at 60 FPS that's ~1.18B iterations/s
of avoidable arithmetic and bounds checking.

## Current state

`src/transport/convert.rs:41-86` (the hot inner block):

```rust
41: pub fn pixels_to_grid(
42:     pixels: &[u8],
43:     render_width: u32,
44:     render_height: u32,
45:     grid: &mut CharGrid,
46:     caps: &Capabilities,
47:     glyph_renderer: &GlyphRenderer,
48: ) {
49:     if pixels.is_empty() || render_width == 0 || render_height == 0 {
50:         return;
51:     }
52:
53:     let gw = grid.width();
54:     let gh = grid.height();
55:     let reference_pixels = 2.0;
56:
57:     for gy in 0..gh {
58:         let py_start = (gy * render_height / gh) as usize;
59:         let py_end = ((gy + 1) * render_height / gh) as usize;
60:
61:         for gx in 0..gw {
62:             let px_start = (gx * render_width / gw) as usize;
63:             let px_end = ((gx + 1) * render_width / gw) as usize;
64:
65:             let mut r_active_sum: u64 = 0;
66:             let mut g_active_sum: u64 = 0;
67:             let mut b_active_sum: u64 = 0;
68:             let mut active_count: u64 = 0;
69:
70:             for py in py_start..py_end {
71:                 for px in px_start..px_end {
72:                     let idx = (py * render_width as usize + px) * 4;
73:                     if idx + 2 < pixels.len() {
74:                         let r = pixels[idx] as u64;
75:                         let g = pixels[idx + 1] as u64;
76:                         let b = pixels[idx + 2] as u64;
77:                         let max_val = r.max(g).max(b);
78:                         if max_val > 20 {
79:                             r_active_sum += r;
80:                             g_active_sum += g;
81:                             b_active_sum += b;
82:                             active_count += 1;
83:                         }
84:                     }
85:                 }
86:             }
```

`pixel_buffer` is allocated at `src/engine/app.rs:219`:
```rust
let pixel_buffer = vec![0u8; (gpu_renderer.config.width * gpu_renderer.config.height * 4) as usize];
```

This matches the size expected by the readback pipeline
(`src/renderer/gpu.rs:194-198`). The `if idx + 2 < pixels.len()`
check is therefore always true post-init.

## Commands you will need

| Purpose   | Command                  | Expected on success |
|-----------|--------------------------|---------------------|
| Build     | `cargo check`            | exit 0              |
| Tests     | `cargo test --lib transport` | all pass (incl. the existing pixels_to_grid test at convert.rs:130-175) |

## Scope

**In scope** (the only files you should modify):
- `src/transport/convert.rs` — drop the bounds check; switch
  accumulators from `u64` to `u32`; update the `as u8` casts at lines
  89-91 accordingly.

**Out of scope** (do NOT touch):
- `src/engine/app.rs:219` — the preallocation is correct; no change
  needed.
- `src/renderer/gpu.rs:194-198` — the readback buffer is correct.
- `src/transport/convert.rs::quantize_color` (lines 7-28) — different
  function; the u16 widening is fine because it doesn't dominate
  CPU time (called once per grid cell, not per pixel).

## Git workflow

- Branch: `advisor/006-pixels-to-grid-tighten`
- One commit: `perf(transport): drop dead bounds check and u64 promotion in pixels_to_grid`
- Do NOT push or open a PR unless the operator instructed it.

## Steps

### Step 1: Drop the bounds check and switch to u32 accumulators

Replace the inner block at `src/transport/convert.rs:65-86` with the
following:

```rust
            let mut r_active_sum: u32 = 0;
            let mut g_active_sum: u32 = 0;
            let mut b_active_sum: u32 = 0;
            let mut active_count: u32 = 0;

            for py in py_start..py_end {
                for px in px_start..px_end {
                    let idx = (py * render_width as usize + px) * 4;
                    // Safe: pixel_buffer is preallocated to
                    // width * height * 4 at app.rs:219 and is resized
                    // to match gpu_renderer.config on terminal resize
                    // (app.rs:430). If the preallocation contract ever
                    // changes, this should add an assert instead of
                    // a runtime branch.
                    let r = pixels[idx] as u32;
                    let g = pixels[idx + 1] as u32;
                    let b = pixels[idx + 2] as u32;
                    let max_val = r.max(g).max(b);
                    if max_val > 20 {
                        r_active_sum += r;
                        g_active_sum += g;
                        b_active_sum += b;
                        active_count += 1;
                    }
                }
            }
```

Notes on the changes:
- Drop the `if idx + 2 < pixels.len()` branch — the contract that
  the caller preallocates the buffer to the right size is preserved.
  Add a comment explaining that contract; the next maintainer who
  wonders why there's no bounds check should be able to find the
  answer without grepping.
- Switch `r/g/b as u64` → `r/g/b as u32`. The max per-channel
  sum is `(py_end - py_start) * (px_end - px_start) * 255`. For a
  1280×960 render mapped to a 320×60 grid, that's 4*16*255 = 16320,
  well within `u32::MAX`. (Worst case: 4*16*255 = 16 320 per cell, no
  overflow risk.)
- Update `active_count: u64` → `active_count: u32` to match. The
  `as f32` casts at lines 95, 97 (the existing `coverage` calc and
  the `(r_active_sum / active_count) as f32` at line 89-91) are
  unaffected by the type change.

Then update the post-loop block at `src/transport/convert.rs:88-108`
to drop the `as u64` divisor (since `active_count` is no longer
`u64`). The block becomes:

```rust
            let (r, g, b, intensity) = if active_count > 0 {
                let r_act = (r_active_sum / active_count) as f32;
                let g_act = (g_active_sum / active_count) as f32;
                let b_act = (b_active_sum / active_count) as f32;
                let act_intensity = r_act.max(g_act).max(b_act);
                let luminance = 0.299 * r_act + 0.587 * g_act + 0.114 * b_act;

                let coverage = (active_count as f32 / reference_pixels).min(1.0);
                // Use luminance for character density to restore perceptual gradation.
                // Apply a floor so dim-luminance colors (e.g. pure blue) remain visible.
                let effective = if act_intensity > 20.0 && luminance < 96.0_f32 {
                    96.0_f32
                } else {
                    luminance
                };
                let intensity = (effective * coverage) as u8;

                (r_act as u8, g_act as u8, b_act as u8, intensity)
            } else {
                (0, 0, 0, 0)
            };
```

(The `as f32` casts at lines 89-91 are unchanged. The block reads
identically to the current code — only the underlying type of the
divisor changes.)

**Verify**: `cargo check` → exit 0.

### Step 2: Run the existing test

The existing test at `src/transport/convert.rs:130-175`
(`test_pixels_to_grid_color_uniform_intensity`) exercises the path
with a 3×2 render into a 3×1 grid. The result assertion (lines
169-174) checks cell characters; the math is unchanged so the test
must still pass.

**Verify**: `cargo test --lib transport::convert` → all pass.

### Step 3: Full test run

**Verify**: `cargo test --lib` → all 136 tests pass.

## Test plan

No new tests required. The existing
`test_pixels_to_grid_color_uniform_intensity` covers the happy path
and the perceptual-floor branch. The change is byte-for-byte
equivalent output (u32 and u64 produce the same sum, divide, and
truncate-cast); the only removed operation is the dead bounds
check.

Optional follow-up (do not include in this plan): add a property
test that constructs a `Vec<u8>` of `width * height * 4` bytes and
verifies `pixels_to_grid` does not panic for various widths. The
existing test already covers the small case; this is nice-to-have.

## Done criteria

- [ ] `cargo check` exits 0
- [ ] `cargo test --lib` exits 0; all 136 tests pass
- [ ] `grep -n "idx + 2 < pixels.len" src/transport/convert.rs` returns no matches
- [ ] `grep -n "u64" src/transport/convert.rs` returns no matches in
  the `pixels_to_grid` function (the `quantize_color` function at
  lines 7-28 may still have `u16` widening, which is fine — `grep -n
  "u64" src/transport/convert.rs` should return no matches at all
  if you also removed the few `u64` usages in `quantize_color`,
  or only match lines 7-28 if you didn't)
- [ ] `git status` shows only `src/transport/convert.rs` modified
- [ ] `plans/README.md` status row updated

## STOP conditions

Stop and report back (do not improvise) if:

- The code at the locations in "Current state" doesn't match the excerpts.
- The existing test fails after the type change (the math should be
  bit-for-bit identical; if it isn't, something subtler is going on
  — STOP and report).
- A different caller passes a `&[u8]` to `pixels_to_grid` whose
  length is not `width * height * 4` (e.g. a manual test harness
  using a short slice). The fix relies on the contract; document
  any such caller.

## Maintenance notes

- The preallocation contract is now load-bearing. If a future
  refactor moves the readback buffer to a different size, this
  function will silently read OOB. Consider adding a debug-mode
  `assert_eq!(pixels.len(), (width * height * 4) as usize);` at
  the top of `pixels_to_grid` if you're concerned about future
  drift. Not required for this plan.
- The `0.299 / 0.587 / 0.114` luminance coefficients at line 93 are
  the standard BT.601 weights. They're constants; leave them.
- The `as u8` cast at line 103 truncates the float `effective *
  coverage` — that's intentional (we want a u8 for `CharCell::fg`).
  Don't switch to a saturating cast.
