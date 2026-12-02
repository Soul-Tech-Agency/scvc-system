# 2026-12-02 — #121 B1: sale allocations, shared allocation code and migration R1

- **Scope:** ADR 0037 slice B1 (D0 shared code: `allocation.rs`, `infra/database/allocations.rs`, `finance.check_allocations_within_source()`; contracts locked in id order, 40001/40P01 → 409; migration `20261201100000_add_sale_allocations`: `sale_allocations`, `allocation_id` on sale items and offsets, composite company FKs, backfill with `DO` checks, working down). No API or behaviour change. Spec `docs/product/features/sale-allocations.md`.
- **Revision:** agent/b1 89aae76a (QA tests 8316a024), merged on main 0ed01a59. Integrated, not deployed.
- **Gates:** backend QA APPROVED 9e683664 (304 affected finance tests pass, 1 ignored); Code Reviewer APPROVED 9e683664 and 89aae76a; QA [Security] APPROVED 9e683664 (0 high, 0 medium, 1 low, 2 info; all open as follow-ups below); Database Architect APPROVED 9e683664 and 89aae76a. The delta 89aae76a fixed DBA L1 (lock order), L2 (indexes), the version-aware lock dedup and CR M2 (renumber only on change).
- **Not run:** full suites (run once before the GO of the release that carries R1). `sqlx migrate run/revert` CLI not available on the server; the migration tests do up, down, up.
- **Release:** R1 ships alone (ADR 0037 §3), so the backfill is proven in production before B2's read switch.
- **Follow-ups:**
  - ADR 0037 D3: R2 step 1 must relink NULL offsets filtering by contract and company, as B1's backfill does (CR M1 = DBA L3); R1 step 3 text and the B4 row (trigger now in B1). Fix before B2.
  - Offsets: FK `(sale_id, company_id)` preceded by a `DO` check (B2/B3); clearer "empresa divergente" message in the offsets `DO`.
  - Before deploying R1: run the migration's check queries read-only against production or a recent dump (DBA L4, Security I1).
  - B2: purge counts and export include `sale_allocations`; module doc Tables section lists the new table and columns.
  - B4: sum-per-contract query; concurrent test sale update × fixation on one contract; drop `AllocationDiff` if unused; `price_at_board` `by`; fake UoW bumps version twice on equal duplicates.
