# Directive tracker

Compliance matrix for the product owner's directive of 2026-11-26 ("stabilization round, then rule fixes") and the answers that followed. Both are recorded in [decisions.md](decisions.md). Dates are in America/Sao_Paulo.

Rules of this tracker (user, 2026-11-26):
- **DONE** requires all three: a commit pushed to origin, at least one test that encodes the rule, and a green CI run. Otherwise the item is **IN PROGRESS**. Other states: **NOT STARTED**, **BLOCKED**.
- **DONE-DOC** (documentation-only items: 0.1, 0.3, 0.4 and the decision records; user decision on DEV-5) requires all of: the commit pushed to origin (SHA here), a short summary of what changed (files + what) in the phase report, and the user's explicit "aprovado" recorded in board.md with the date (Brasília time). 0.1 also needs the user's answer on each conflicting entry; 0.4 needs a yes/no on every row, and rejected rows become new tracker items. Until the approval is recorded, the item stays IN PROGRESS.
- Every Phase 3 user rule needs a test whose name states the rule in plain English.
- Any deviation from the directive gets a **DEVIATION** row and goes on the "Open with the user" list in [board.md](board.md).
- The tracker is updated in the same commit as the work and attached in full to every phase report.

No CI exists yet (Phase 1 is in progress), so no item is DONE.

## Ground rules

| Item | Exact requirement (copied from the directive) | Status | Branch | Commit SHA on origin | Test(s) that prove it | CI run URL (green) | Waiting for "pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| GR-1 Freeze | "FREEZE new features. No new slices of #80, #81, #85, #87 or any other feature until Phases 0–2 are done. Finishing and merging work that is already approved is allowed (Phase 0)." | IN PROGRESS | — | — | — | — | No | No new slice started since the directive. See DEV-1 (#89). | 2026-11-27 |
| GR-2 Push everything | "Every piece of work must be pushed to origin as soon as it is committed. No local-only work." | IN PROGRESS | all | this commit | — | — | No | Full scan done ([worktree-scan.md](worktree-scan.md)): 292 paths, 0 timeouts, 0 worktrees with unique unpushed commits. `agent/w81` pushed earlier as `archive/agent-w81`. Two never-committed subagent worktrees hold #27 slice A1/A2, already on origin/archive/main-2026-11-20 (not on production: a porting question). Only local-only content: the user's `inbox/specs/ficha-aplicacao/` (request.md, logo, 2 PDFs) in the main checkout: commit it to the repo? (open list). | 2026-11-27 |
| GR-3 Production data | "Production data changes (reposts, reversals, recalculations, backfills) only after my explicit "pode aplicar", with a dry-run preview first." | IN PROGRESS | — | — | — | — | Yes (standing) | No production data change made. | 2026-11-27 |
| GR-4 Normal flow | "Follow the normal flow (PO spec → Architect ADR/contract → DBA migration → backend tests first → frontend → QA). Do not decide domain questions yourself …" | IN PROGRESS | — | — | — | — | No | Open domain questions go to the board's "Open with the user". | 2026-11-27 |
| GR-5 No PROVISÓRIA | "Do not mark anything as PROVISÓRIA from now on. Either it is decided by me, or it is an open question." | IN PROGRESS | — | — | — | — | No | Nothing marked provisional since the directive. | 2026-11-27 |

## Phase 0 — Consolidate

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| 0.1 Canonical decisions.md | "Make ONE canonical docs/delivery/decisions.md on main, merging the versions on agent/w192, agent/po-rules, port/cameras-service-contracts and agent/fa-po. Report any conflicting entries to me instead of resolving them yourself." | IN PROGRESS | build/first-round = main | 03f94a69 (in d0c2d452) | n/a (docs) | — | No | No conflicts found: every version was a prefix of agent/w192, so the conflict list sent to the user is empty. DONE-DOC needs the user's review of that (empty) list and "aprovado" in board.md. | 2026-11-27 |
| 0.2 Merge approved branches | "Merge the branches already approved by QA + Code Review into build/first-round, one at a time, with the full test suite green after each merge: agent/whf1 (ADR 0028) first, then the #84 service-contract slices (s84f, c84a), then the rest. List every open branch with its state: merge / keep / drop." | IN PROGRESS | — | inventory in this commit | full suite per merge | — | No | Inventory: [branch-inventory.md](branch-inventory.md) (6 merge, 16 keep, 40 drop; drops need the user). whf1 merges ONLY together with the L-2 delta (A-5), built, reviewed and tested (user, U-1). Each merge records the full backend + frontend suite run in the Merge log below, or waits for CI (U-2). Incomplete parts of port/cameras-service-contracts must be inert in production before merging (U-3). c84a still in development. | 2026-11-27 |
| 0.3 Stale status headers | "Fix stale status headers in the ADRs, specs and backlog (dossier C2, C3, C5, C6, C12). Add a "lost, rebuilt on whf1" note to the 2026-11-19 withholding-competence log (C4)." | IN PROGRESS | build/first-round | C4: 3ec5b1a6 | n/a (docs) | — | No | C4 written (3ec5b1a6). C2/C3/C5/C6/C12 not started: see DEV-2. DONE-DOC after all five and "aprovado" in board.md. | 2026-11-27 |
| 0.4 PROVISÓRIA table | "List the 87 PROVISÓRIA entries as a table (id, module, decision, impact if wrong) and send it to me for a yes/no review. Until I answer, they stay as they are." | IN PROGRESS | build/first-round | d0c2d452 | n/a (docs) | — | No | [provisional-review.md](provisional-review.md): 121 rows (85 from PROVISÓRIA entries, 11 other agent-default markers, 25 from specs/ADRs). DONE-DOC needs a yes/no on every row and "aprovado" in board.md; rejected rows become new tracker items. | 2026-11-27 |

## Phase 1 — CI

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| 1.1 Backend CI | "backend: cargo fmt --check, cargo clippy -D warnings, cargo test (with Postgres), sqlx offline check, migration gate with a seed that matches the production schema." | IN PROGRESS | agent/ci | 6b6fba83 (agent/ci) | — | — | No | Code Reviewer and QA [Security] approved 6b6fba83 (M1/M2 closed: the migration gate fails on an empty seed, lost seed coverage, or a crate missing from the migrate() order; postgres pinned by digest; toolchain 1.99.1). Full backend + frontend suite running locally before merge (U-2). Needs the repository variable PRODUCTION_REF (user). The .github change is authorized by the directive's Phase 1 entry in decisions.md. | 2026-11-27 |
| 1.2 Frontend CI | "frontend: lint, typecheck, vitest. Playwright smoke subset on push; full Playwright nightly." | IN PROGRESS | agent/ci | 6b6fba83 (agent/ci) | — | — | No | Approved with 1.1. Smoke on push, full Playwright nightly (fires once on main). | 2026-11-27 |
| 1.3 No silent skips | "If the full suites are too slow for the host, fix that (split, parallelize, run nightly), but do not skip them silently." | IN PROGRESS | agent/ci | 6b6fba83 (agent/ci) | — | — | No | docs/deploy/ci.md "Not run in CI": e2e/real-backend*.spec.ts, the NFE_REAL_FIXTURES_DIR early-return test, 3 #[ignore] tests. | 2026-11-27 |

## Phase 2 — Integrity fixes (each needs tests reproducing dossier 07 §4 first)

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| 2.1 No double payment | "Settlements, manual transactions and transfers: `version` becomes mandatory for every caller (web, MCP, integration keys), OR add an Idempotency-Key. A retried POST must never pay twice." | NOT STARTED | — | — | — | — | No | Waits for Phase 1. | 2026-11-27 |
| 2.2 Dead-lettered events | "notify the company owner (in-app + WhatsApp/email where available) when an event fails for good. Add an owner-only screen listing failed events with "requeue" (preview first). No silent failures." | NOT STARTED | — | — | — | — | No | Waits for Phase 1. | 2026-11-27 |
| 2.3 Stock movement uniqueness | "partial unique indexes on the origin for ticket, field_application, harvest_closing and input_purchase. Move the find_by_origin checks inside the write transaction. Add a unique constraint on finance.purchases.stock_movement_id." | NOT STARTED | — | — | — | — | Possibly (existing duplicates) | A migration adding a unique index fails if production already has duplicates: a read-only check comes first. | 2026-11-27 |
| 2.4 installments.settled | "derive it from settlements (my rule is "derive, don't store"). If the Architect shows that is not viable, keep it but add a DB-level consistency check, and make unsettle FAIL with an error instead of clamping to 0." | NOT STARTED | — | — | — | — | Possibly | | 2026-11-27 |
| 2.5 Stock value reconciliation | "write the reconciliation (stock_balances.value vs Σ movement_lines.cost) as a read-only report first and send me the diffs on production data. Then propose a fix (ADR) for the value-drift cases in movement_repository (decrease/increase/add_value)." | NOT STARTED | — | — | — | — | Report: no (read-only). Fix: yes | Agents have no production access: the user runs the report (see DEV-4). | 2026-11-27 |
| 2.6 Fiscal numbering | "separate counters per (company, series, environment). Homologation must never consume production numbers. Block changing the series after notes have been issued unless a new counter starts. Build #94 (NF-e status query) so a lost cancellation answer is reconciled." | NOT STARTED | — | — | — | — | Possibly (counter split) | | 2026-11-27 |
| 2.7 Security | "#88 (a terminated employee loses access) goes into this phase. Remove the sócio's full name from the OpenAPI examples (dossier 01 H13)." | IN PROGRESS | agent/b89 (#89) | 3130f5c7 (#89, parked) | #89: auth register.rs tests (identical 422 body for unknown/capped/wrong code; each path waits ≥ 1 s on a paused clock) | — | Yes for #88's first run (decided 2026-11-26, Q-1 (c)) | #89 (constant-time login) implemented and pushed, parked until Phase 2 (auth suite 689 passed); then QA, Code Reviewer, QA [Security]. #88 and the OpenAPI example not started. | 2026-11-27 |

## Phase 3 — Business rules

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) (required name style) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| 3.1 R1+R2 Funrural and NF | "A grain purchase has a fiscal status with 3 states: WITH_NF_LINKED, WITH_NF_PENDING, WITHOUT_NF ("S/ Nota"). WITHOUT_NF → no Funrural, ever. WITH_NF_* → Funrural per the tax registry. Competence month = the linked NF issue date (ADR 0028 source order). WITH_NF_PENDING stays flagged (competence_pending) until the NF is linked, and shows on a "pendente de NF" list. Funrural only for GrainMerchant companies, enforced in the API (backlog #59 for this case). Migrating existing purchases: dry-run report first, apply only after "pode aplicar"." | NOT STARTED | — | — | e.g. `funrural_is_never_withheld_on_a_purchase_without_nf` | — | Yes (migration of existing purchases) | Built on ADR 0028 / whf1. Backlog #106, #59 (po-rules). | 2026-11-27 |
| 3.2 R5 FIFO by safra | "Outbound withdrawals consume the oldest safra with balance first. When one safra is not enough, split the exit into one movement line per safra. If every safra is used up, the negative balance goes to the CURRENT (most recent started) safra. Remove the manual safra choice on outbound tickets. Keep it only for corrections, with a permission and a reason. Reposting existing tickets: dry run + "pode aplicar"." | NOT STARTED | — | — | e.g. `withdrawal_takes_the_oldest_safra_first_and_splits_across_safras` | — | Yes (repost) | Spec #99 rewritten (po-rules cde2f7ba). | 2026-11-27 |
| 3.3 R6 fee table and drying module | "KEEP the drying module. … Build the B10 fee table: per company and safra, by moisture and impurity range, versioned, never retroactive, rate locked at receipt, charged at withdrawal. An override per ticket needs a permission + reason and is audited. Architect: define how the drying module (dryer log, drying cost) relates to the fee (cost vs revenue)…" | NOT STARTED | — | — | e.g. `the_drying_fee_uses_the_rate_locked_at_receipt_when_the_grain_is_withdrawn` | — | No | Spec #98 (po-rules); Q-F1..Q-F7 open. Drying-removal revocation recorded in decisions.md; ADR 0007 gap note pending (0.3). | 2026-11-27 |
| 3.4 Input conferência | "An input purchase is created as AWAITING_CONFERENCE. The payable is created as today. Conferência = comparing the delivered items against the NF (product, quantity, unit). On approval, stock entries are posted. Divergences … recorded with a note and can produce an adjustment request to the supplier. Conferência permission is separate from purchase permission … Seeds: allow buying in sacas/bags with a conversion to the stock unit, defined per product." | NOT STARTED | — | — | e.g. `an_input_purchase_enters_stock_only_after_conferencia_against_the_nf` | — | No | Backlog #107. | 2026-11-27 |
| 3.5 Retirada de sócio | "New concept: "Retirada de sócio", always linked to a sócio (from Settings.shareholder_ids), from a bank/caixa account. … report with totals by sócio. … NOT an operating expense … payments to a sócio first settle his open grain purchase titles, and the remainder is a retirada de sócio (preview showing the split before confirming)." | NOT STARTED | — | — | e.g. `a_payment_to_a_socio_settles_his_open_grain_titles_first_and_the_rest_is_a_retirada` | — | No | Backlog #108. | 2026-11-27 |
| 3.6 Lousa as suggested price | "Wherever a price is needed, prefill the lousa price in effect (for harvest closing: the lousa of the CLOSING DATE, not "now"). The user can type a higher or lower price freely. Store both the lousa price of the day and the price used. The difference must show in reports … No approval required for the override. It must stay auditable." | NOT STARTED | — | — | see A-1 | — | No | Refined by answer A-1 (permission "negotiate price"). Backlog #97. | 2026-11-27 |

## Phase 4 — Gaps (spec first, then build)

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| 4.1 Integrada venda futura | "on NF-e import, recognize CFOP 5922/6922 (venda futura) and 5116/5117 (remessa). Block "Criar conta a pagar a partir das duplicatas" on a venda-futura NF, with an explanation. Link each remessa to its venda futura. Warn on a possible double payable." | NOT STARTED | — | — | — | — | No | Backlog #109. | 2026-11-27 |
| 4.2 Soja 2026/27 manual exits | "Before any field application is launched for Soja 2026/27: produce the list of manual exits "Uso na Soja 2026/27" to reverse (dry run). Reverse only after "pode aplicar". Then add the setting "Defensivos só saem do estoque por aplicação"." | NOT STARTED | — | — | — | — | Yes | | 2026-11-27 |
| 4.3 Talhão cost | "include payroll allocated to field cost centers (decision U-9) and allow splitting one expense across several talhões (#51). Expose EmployerCostsUseCase over HTTP." | NOT STARTED | — | — | — | — | No | | 2026-11-27 |
| 4.4 Recurring bills | "Recurring bills (e.g. Procer Automação — monthly)." | NOT STARTED | — | — | — | — | No | | 2026-11-27 |
| 4.5 Card | "card registry (closing/due day), purchases with installments becoming the card bill, the bank as payee (#47)." | NOT STARTED | — | — | — | — | No | | 2026-11-27 |
| 4.6 Several CNPJs | "One partner entity with several CNPJs (#71 group)." | NOT STARTED | — | — | — | — | No | | 2026-11-27 |
| 4.7 Machines and tools | "Machines registry (cost per machine) and tools registry (ferramentas)." | NOT STARTED | — | — | — | — | No | | 2026-11-27 |
| 4.8 Employee transfer | "Employee transfer between companies (keeping history; CLT in both)." | NOT STARTED | — | — | — | — | No | | 2026-11-27 |

## Phase 5 — Commercial readiness (spec only)

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| 5.1 Commercial ADRs | "ADR for: real tenant isolation at the DB level, time zone per company, payroll rubrics offered as a template instead of seeded, brand from configuration, scale-app release channel off a personal GitHub account." | NOT STARTED | — | — | n/a (spec) | — | No | | 2026-11-27 |

## Reporting

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| R-1 Phase reports | "After each phase: a short report (what merged, tests green, what is waiting for "pode aplicar", open questions)." | IN PROGRESS | — | — | n/a | — | No | Phase 0 report pending. | 2026-11-27 |
| R-2 Single open list | "Keep a single "Open with the user" list in docs/delivery/board.md." | IN PROGRESS | build/first-round | this commit | n/a | — | No | | 2026-11-27 |

## User answers after the directive (2026-11-26)

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| A-1 Price permission | "a price above or below the lousa requires the permission "negotiate price" (seller role), but NO per-case approval. The reason is OPTIONAL (free note) … Always store the lousa price of the day, the price used and the difference, and keep it auditable. B14 (negative additional) follows the same rule." | IN PROGRESS (docs) | agent/po-rules | cde2f7ba | e.g. `a_price_off_the_lousa_needs_the_negotiate_price_permission_but_no_reason` | — | No | Recorded in finance docs (`price:negotiate`). Open: contract premium on a fixação; sale-contract fixações. Build is Phase 3 (3.6). | 2026-11-27 |
| A-2 R5 refinement | "FIFO by safra automatically; manual safra choice only for corrections, with a permission and a mandatory reason." | IN PROGRESS (docs) | agent/po-rules | cde2f7ba | e.g. `a_safra_is_chosen_by_hand_only_in_a_correction_with_a_reason` | — | No | Spec #99. Open: which permission (Q-H5). Build is Phase 3 (3.2). | 2026-11-27 |
| A-3 Directive precedence | "the directive is the most recent decision. Where it overlaps with the 27/11 (UTC) answers, the directive wins." | IN PROGRESS | build/first-round | 7545c68b | n/a | — | No | Record only; no test or CI applies, closes as DONE-DOC once the user's "aprovado" is recorded in board.md. | 2026-11-27 |
| A-4 L-1 production check | "Run the read-only production query before the Funrural release and send me the report. Write nothing." | IN PROGRESS | agent/whf1 | bfccfe82 (agent/whf1) | `the_l1_query_is_one_read_only_transaction_that_writes_nothing`, `the_l1_query_lists_only_the_months_whose_payable_differs_from_max_of_withheld_and_paid` | — | No (read-only) | SQL written; reviewed before it goes to the user (U-4). Not run on production. | 2026-11-27 |
| A-5 L-2 net withholding | "a month is judged by its NET withholding (reversals included). Refuse any competence move that would leave a paid month with a net of zero or below the amount already paid on its guide." | IN PROGRESS | agent/whf1 | c3a68408 (agent/whf1) | finance competence_plan.rs: `a_competence_move_never_leaves_a_paid_month_below_what_was_paid`, `a_forced_apply_holds_every_leaver_of_a_month_left_below_what_was_paid_and_applies_the_rest`, `a_paid_month_kept_above_what_was_paid_by_an_inflow_lets_the_move_through`; DB test `a_competence_move_never_leaves_a_paid_month_below_what_was_paid` (94 competence tests green locally) | — | No | Built. QA, Code Reviewer, QA [Security] next. AC-20 conflicts with L-2 (open list). ADR 0028 Delta 6 to record. | 2026-11-27 |

## User answers on the tracker (2026-11-27)

| Item | Exact requirement | Status | Branch | Commit SHA on origin | Test(s) | CI run URL | "Pode aplicar"? | Notes | Last updated |
|---|---|---|---|---|---|---|---|---|---|
| U-1 whf1 with L-2 | "whf1 merges ONLY together with the L-2 delta (A-5). Do not merge whf1 to build/first-round before the delta is built, reviewed and tested." | IN PROGRESS | agent/whf1 | — | see A-5 | — | No | Delta not yet built (QA re-check of 0e533193 still holds the worktree). | 2026-11-27 |
| U-2 Full suite per merge | "until Phase 1 CI is live, every merge must record in the tracker the full backend + frontend suite run (command, date, pass/fail counts, log path). If that is not feasible, merges wait for CI. No merge on targeted tests only." | IN PROGRESS | — | — | Merge log below | — | No | No code merge made yet. | 2026-11-27 |
| U-3 Port parts inert | "anything from port/cameras-service-contracts that is not complete (partial service-contract slices, the monitoring module) must be inert in production — behind a flag that is off, with no visible route/menu — until its feature is complete and I approve it." | IN PROGRESS | port/cameras-service-contracts | — | e.g. `the_monitoring_routes_are_not_served_while_the_cameras_flag_is_off` | — | No | #85: FEATURE_CAMERAS flag (off by default) being built on agent/c85a: no routes, no media listener, no jobs, no assistant operations, MEDIA_* not required while off. #85 S1-A QA re-check approved 180fedc7. #84 (c84a) flag follows when its development ends. Whether port/cameras-service-contracts alone (monitoring crate, S1-U) exposes anything is checked before its merge. | 2026-11-27 |
| U-4 Read-only SQL | "Hand me the SQL first for review; every query must run inside BEGIN READ ONLY … ROLLBACK and contain no INSERT/UPDATE/DELETE/DDL." | IN PROGRESS | — | — | n/a | — | No | Applies to A-4 (L-1) and 2.5. | 2026-11-27 |
| U-5 Archived worktree scan | "finish scanning the ~91 archived worktrees for local-only work and report the result." | IN PROGRESS | — | this commit | n/a | — | No | Scan complete, result in [worktree-scan.md](worktree-scan.md) and in the Phase 0 report. Docs item: DONE-DOC on approval. | 2026-11-27 |
| U-6 Last updated | "Add a "Last updated" date to each tracker row." | IN PROGRESS | build/first-round | this commit | n/a | — | No | Docs item: DONE-DOC on approval. | 2026-11-27 |

## Merge log (U-2: full suites per merge until CI is live)

| Merge | Date | Backend command | Backend pass/fail | Frontend command | Frontend pass/fail | Log path | Result |
|---|---|---|---|---|---|---|---|
| (none yet) | | | | | | | |

## Deviations

| Item | What | Why | On the open list? | Last updated |
|---|---|---|---|---|
| DEV-1 #89 under the freeze | #89 (constant-time login, a backlog item not in any phase) was already being implemented when the directive arrived; the agent is allowed to finish and push, then the work is parked (no review, no merge). | Stopping mid-edit would lose uncommitted work (GR-2). | RESOLVED: #89 joins Phase 2 (item 2.7) with #88. | 2026-11-27 |
| DEV-2 Phase 0.3 after the merges | Status-header fixes (C2, C3, C5, C6, C12) wait until the 0.2 merges land. | Most of those ADRs, specs and the backlog are edited on the branches being merged; fixing them first would create conflicts on every merge. | ACCEPTED by the user. | 2026-11-27 |
| DEV-3 Merge order | The inventory proposes whf1 → port/cameras-service-contracts → c84a (with s84f) → c85a → c85i, instead of whf1 → s84f/c84a → rest. | s84f only integrates together with c84a, and c84a is still in development; port is approved and does not depend on c84a. No deploy between steps (migration order). | ACCEPTED on condition U-3 (incomplete port parts inert behind an off flag, no visible route or menu). | 2026-11-27 |
| DEV-4 Production queries | L-1 (A-4) and the 2.5 reconciliation report are handed to the user as SQL to run, instead of being run by an agent. | The user stated on 2026-11-26 that agents have no production access. | ACCEPTED (U-4): SQL handed to the user for review first, inside BEGIN READ ONLY … ROLLBACK, no INSERT/UPDATE/DELETE/DDL. | 2026-11-27 |
| DEV-5 Docs items and DONE | Governance and record items (0.1, 0.3, 0.4, A-3) cannot have a test or a CI run. | RESOLVED by the user: they close as DONE-DOC (see the rules at the top). | No (answered) | 2026-11-27 |
| DEV-6 Phase 1 started in parallel with Phase 0 | CI work began while Phase 0 is still open. | The directive orders Phase 1 before Phases 2–5, not after Phase 0; CI also makes the 0.2 "full suite green" checks repeatable. | ACCEPTED by the user. | 2026-11-27 |
| DEV-7 Docs merged without a full test run | agent/gov (docs/delivery only) was fast-forwarded into build/first-round and main without running the full suite. | Docs-only change; no code, migration or config touched. | ACCEPTED on condition it touched docs/ only. Confirmed: `git diff --stat ed520ad6 origin/build/first-round` = 7 files, all under docs/delivery/ (board.md, branch-inventory.md, decisions.md, directive-tracker.md, log/2026-11-19-withholding-competence.md, log/2026-11-26-85-s1m-monitoring.md, provisional-review.md), 616 insertions, 979 deletions; 0 files outside docs/. | 2026-11-27 |
