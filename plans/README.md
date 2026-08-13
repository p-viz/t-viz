# Plans

Each plan in this directory has a status row. Update it when a plan moves
between states. The columns mirror the table format used in the AGENTS.md
roadmap summary (when present).

| ID  | Title                                            | Status      | Priority | Effort | Risk  | Category | Notes                                           |
|-----|--------------------------------------------------|-------------|----------|-------|-------|----------|-------------------------------------------------|
| 001 | Add type-aware coercion passes to fix shader failures | Superseded | P1       | L      | MED   | bug      | Rewriter-compat effort; retired in favour of 002 (webgpu-milk default) |
| 002 | Rewriter retirement policy (golden-diff exemption) | Landed    | P0       | M      | MED   | decision | webgpu-milk is default for all MilkDrop presets; rewriter kept as fallback + `--milkdrop-transpiler` override |

## Status legend

- **Drafted** — plan exists, not yet started
- **In progress** — executor is working on it
- **Blocked** — waiting on an external dependency
- **Landed** — all done-criteria check off; merged
- **Cancelled** — no longer pursued
