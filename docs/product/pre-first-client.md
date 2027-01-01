# Pre-first-client priority order

What must be in place before the first real customer, in tiers, with the backlog numbers of [backlog.md](backlog.md). Proposed by the PO on 2026-11-27 (user request D, "rebuild the pre-first-client priority list with the current backlog") and **approved by the user on 2026-11-27 (Phase 0 review, PFC)**. Ported to main 2026-12-03 from `agent/po-rules`.

**Precedence (user, 2026-11-27):** the phases of the user directive of 2026-11-26 (Phase 0 consolidate, Phase 1 CI, Phase 2 integrity fixes, then Phases 3 to 5) come first and win over this order. #88 (a terminated employee loses access) and #89 (login in constant time) are in **Phase 2**, and so is #125 (the contact-change analysis, user 2026-12-03). The rest of this list follows, in this order, **after Phase 2**; the features frozen by the directive (Phase 3 and later) stay frozen until their phase.

**Later orderings decided by the user (they win over the tiers below):**

- 2026-12-03: the fix that runs the assistant's employee filter in every scope (#111, `mcp-assistant.md` AC-8c) goes ahead of #121 part 2 and the reclassification of the partner sales (ADR 0038).
- 2026-12-03: #99 (FIFO by safra) is on main before the fee table (#98) starts.

## Tier 1: must have

| Area | Items |
|---|---|
| Security and access | #89, #90, #88 (#88 and #89 in Phase 2), #111 (the employee filter in every assistant scope) |
| Platform admin | #23 slice 1, plus slice 3 (account recovery) |
| Money and stock correctness | #95, #97, #94, #99, #98 |
| Fiscal | the tax values for #11 and #12 from the accountant ([fiscal, Pending 1](../../backend/crates/fiscal/docs/pending.md)) |
| Service contracts | #84 S1 (Prado Cereais) |
| Scale | #62 scale app |

## Tier 2: before the first harvest closes

#15 (if the client sells a fixar; waits on the accountant), #86 NFS-e, #31, #21 slice 2, #32, #101, #104.

## Tier 3: soon after

#91, #92, #93, #96, #102, #69.

## Later

#103, #105, and the rest of the backlog. The items added on 2026-11-27 from the rows the user answered NO in the Phase 0 review (#110 to #120) are not in this order yet; each gets its place when its spec is written. Items decided after 2026-11-27 (#121, #122, #123, #124, #125) are placed by the user's own priorities in `docs/delivery/board.md`, not here.
