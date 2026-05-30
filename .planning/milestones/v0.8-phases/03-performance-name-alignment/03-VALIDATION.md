---
phase: 3
slug: performance-name-alignment
status: planned
nyquist_compliant: false
wave_0_complete: false
created: 2026-05-30
---

# Phase 3 — Validation Strategy

> Per-phase validation contract for feedback sampling during execution.

---

## Test Infrastructure

| Property | Value |
|----------|-------|
| **Framework** | cargo test (Rust built-in) |
| **Config file** | none — Rust project conventions |
| **Quick run command** | `cargo test` |
| **Full suite command** | `cargo test --all` |
| **Estimated runtime** | ~30 seconds |

---

## Sampling Rate

- **After every task commit:** Run `cargo test`
- **After every plan wave:** Run `cargo test --all` + `cargo build`
- **Before `/gsd-verify-work`:** Full suite must be green, `cargo build` must be warning-free
- **Max feedback latency:** 30 seconds

---

## Per-Task Verification Map

| Task ID | Plan | Wave | Requirement | Threat Ref | Secure Behavior | Test Type | Automated Command | File Exists | Status |
|---------|------|------|-------------|------------|-----------------|-----------|-------------------|-------------|--------|
| 03-01 | 1 | 1 | PERF-01 | T-03-01 / N/A | N/A — regex caching | build | `cargo build` | ✅ | ⬜ pending |
| 03-02 | 2 | 1 | PERF-02 | T-03-02 / N/A | N/A — lock reduction | build | `cargo build` | ✅ | ⬜ pending |
| 03-03 | 2 | 1 | CFG-02 | T-03-03 / N/A | N/A — frame limiter | behavioral | `cargo test` | ✅ | ⬜ pending |
| 03-04 | 3 | 1 | CFG-03 | T-03-04 / N/A | N/A — name alignment | build | `cargo build` | ✅ | ⬜ pending |
| 03-05 | 4 | 1 | SAFE-06 | T-03-05 / N/A | N/A — unwrap audit | build | `cargo build` | ✅ | ⬜ pending |

*Status: ⬜ pending · ✅ green · ❌ red · ⚠️ flaky*

---

## Wave 0 Requirements

- [ ] No new test stubs needed — existing `cargo test` infrastructure covers all phase requirements

---

## Manual-Only Verifications

| Behavior | Requirement | Why Manual | Test Instructions |
|----------|-------------|------------|-------------------|
| Frame limiter respects --refresh-rate | CFG-02 | Requires timing observation | Run `t-viz --refresh-rate 10 filename.mp3` and verify visual updates slow down noticeably vs `--refresh-rate 60` |
| Name alignment across CLI help | CFG-03 | Visual grep | Run `t-viz --help` and verify usage line says "t-viz" not "tviz" or other variants. Check error messages. |

---

## Validation Sign-Off

- [ ] All tasks have build-based verify (cargo build / cargo test)
- [ ] Sampling continuity: no 3 consecutive tasks without automated verify
- [ ] Wave 0 covers all MISSING references
- [ ] No watch-mode flags
- [ ] Feedback latency < 30s
- [ ] `nyquist_compliant: true` set in frontmatter

**Approval:** pending
