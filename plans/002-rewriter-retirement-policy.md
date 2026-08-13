# Plan 002: Rewriter retirement policy (golden-diff exemption)

> Status: Draft — decision record for how webgpu-milk's contract emission
> replaces t-viz's HLSL→GLSL rewriter path without completing plan 001.

## Context

t-viz's MilkDrop path is the HLSL→GLSL rewriter (`milkdrop_rewriter.rs`) + GLSL
coercion passes (`milkdrop.rs`) → naga. It fails on ~101 warp/composite presets
("rewriter-exempt"), the set plan 001 is grinding through at 108/1516 overall.
webgpu-milk's contract emission now produces WGSL that is, wherever the
rewriter works, pixel-equivalent or visually near-identical to it (measured by
the golden-diff harness). The goal is to retire the rewriter once webgpu-milk
covers the corpus to an acceptable quality — **without** finishing plan 001.

## Policy

1. **Coverage split.**
   - **Contract-path presets** = the golden-diff-promoted allow-list
     (`WGPU_MILK_SLICE_PRESETS` in `src/shaders/loader.rs`, currently 130):
     presets whose contract emission is byte-perfect or visually near-identical
     to the rewriter (gate: `mae <= 5 && diff_fraction <= 0.05` on a
     deterministic, texpack-fair render of both paths).
   - **Rewriter-exempt presets** = presets the rewriter path itself fails to
     transpile (~101). These are *exempt from golden-diff*: there is no
     rewriter ground truth to compare against. Their acceptance is governed
     instead by webgpu-milk's own end-to-end corpus gate (parse → transpile →
     naga-validate → e2e == 90.9% today, and rising as the 9802-corpus gaps
     close). They are the reason plan 001 can be *skipped*, not *finished*.
   - **Remaining diverging presets** = presets both paths render but the
     contract still diverges beyond the gate (~tens). These keep the rewriter
     path until their divergence is resolved or they are accepted via
     user A/B testing.

2. **Threshold rationale.** t-viz itself is an approximation of projectM, so
   byte-exactness over-selects. The promotion bar is "visually near-identical"
   (≤ ~2% mean-abs error, ≤ 5% of pixels differing). Final visual correctness
   is validated by **user A/B testing against projectM** once t-viz runs
   wgsl-in end-to-end.

3. **Runtime selection.** Retirement is now **defaulted on**: `Auto` uses the
   webgpu-milk contract path for *every* preset, falling back to the rewriter
   only when contract transpile fails. `--milkdrop-transpiler rewriter` forces
   the legacy path (and `contract` forces the contract path) for A/B testing.
   `EXCLUDED_MILKDROP_PRESETS` skips presets that hard-crash the renderer
   (Mandelbrot 9a4/9c2) until the wgpu readback-lifecycle bug is fixed.

## Deferred (not blockers)

- **Per-pixel equation presets (~7)** — `transpile_per_pixel` is t-viz-native
  and shared by both transpilers; independent of warp/comp choice. Separate
  workstream.
- **Framed Geometry** — indexmap out-of-bounds panic in the prefetch thread.
- **Mandelbrot 9a4/9c2** — renderer readback double-map crash; excluded.
- **mandelbox stepper** — fails on `static`/matrix in both paths.

## Current numbers (baseline)

| Bucket | Count | Notes |
|---|---|---|
| Contract-path (promoted) | 130 | byte-perfect + near-identical |
| Rewriter-exempt | ~101 | cannot golden-diff (plan-001 set) |
| Diverging (compared, non-promoted) | ~38 | 12 near; rest 5–100 MAE |
| Contract build/init failures | ~2 | matrix decls (mandelbox), unknown-fn |

webgpu-milk 9802-corpus e2e: **90.9%** (for-decl parser fix landed this plan).

## Open questions

- Should rewriter-exempt presets additionally require webgpu-milk e2e-OK (a
  contract-only compile gate) before being considered "covered by contract"?
  (Recommend yes — it defines the retirement bar precisely.)

## Done criteria

- [ ] Selection policy implemented (loader contract-path for allow-list, fallback
      otherwise, with a dev/triage mode listing un-listed presets).
- [ ] Rewriter-exempt set enumerated and pinned (CI tracks it doesn't shrink
      the golden-diff population unreasonably).
- [ ] A/B test harness or checklist for final visual acceptance vs projectM.