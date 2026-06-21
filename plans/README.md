# Plans

Each plan in this directory has a status row. Update it when a plan moves
between states. The columns mirror the table format used in the AGENTS.md
roadmap summary (when present).

| ID  | Title                                            | Status      | Priority | Effort | Risk  | Category | Notes                                           |
|-----|--------------------------------------------------|-------------|----------|--------|-------|----------|-------------------------------------------------|
| 001 | Add type-aware coercion passes to fix shader failures | In progress | P1       | L      | MED   | bug      | 108/1516 presets fail; 7 passes landed (d99ba55, d9276fc); see failure table in plan |

## Status legend

- **Drafted** — plan exists, not yet started
- **In progress** — executor is working on it
- **Blocked** — waiting on an external dependency
- **Landed** — all done-criteria check off; merged
- **Cancelled** — no longer pursued
