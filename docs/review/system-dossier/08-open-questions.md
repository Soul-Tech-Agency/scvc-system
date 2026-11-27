# 08 — Open questions for the product owner

Questions the review could not answer from the repository and that a human must decide. They are collected from the "Open questions" part of sections 01–07 and grouped by module; the tag in brackets names the section that raised each one, where the evidence is. Questions raised by more than one section are kept as written in each, so some overlap.

Total: 170 questions.

## Platform and operations

1. [§01, Commercial / platform] Is selling the system (SaaS, many unrelated customers on one deployment) a confirmed goal with a date? Or is "may be sold" (decisions.md line 463) only a licensing precaution? Who is the "first client" in decision D of 2026-11-27?
2. [§01, Commercial / platform] Will customers share the one production stack (`deploy/docker-compose.yml`), or get one install each?
3. [§01, Commercial / platform] Should the brand stay "SCVC Sistemas" for other customers, or should `frontend/src/lib/brand.ts` and `backend/mcp/src/http.rs` read it from configuration?
4. [§01, Commercial / platform] Plans, billing and company suspension are "not planned unless the user asks" (platform-admin.md §4). Are they needed before the first external customer?
5. [§01, shared_kernel (time and units)] Must companies in UTC−4 states be supported (time zone per company)? Are state and municipal holidays needed in payment terms?
6. [§01, shared_kernel (time and units)] Are crops with sack weights other than 60 kg in scope?
7. [§02, Cross-cutting / platform] Is application-level isolation (no RLS, one DB role for every schema) an accepted risk, or should defence in depth (RLS on `company_id`, per-module roles) be planned?
8. [§02, Cross-cutting / platform] Production runs one API instance (rate limits in memory). Is horizontal scaling planned? If so, shared counters are needed first.
9. [§02, Cross-cutting / platform] No backend/frontend CI workflow exists on the production lineage. Is that intended until ADR 0033 D14 lands?
10. [§02, Cross-cutting / platform] Platform admin and TOTP (ADR 0014) are accepted but not built. Until then, who handles account recovery, document disputes and audit records that have no company (auth/party/audit Pending items)?
11. [§05, platform / operations] R13: Should the `salary_launch` startup run, and any future data migration that flags records for reprocessing (like `repost_due`), also need an explicit "pode aplicar"?
12. [§07, Platform / operations] Who watches dead-lettered events, how is that person alerted, and who may run `requeue-failed`?
13. [§07, Platform / operations] Accept or fix "no backend/frontend CI" before the next release, given that branch protection is unavailable?
14. [§07, Platform / operations] A production-schema seed for the migration gate (follow-up from 2026-11-16).

## Process and documentation

1. [§01, docs / privacy] May a sócio's full name stay in the public OpenAPI examples (H13), or should it be replaced?
2. [§06, process / documentation] Should ADR, spec and backlog status headers be corrected to match production (C2, C3), and the orphan delivery log `2026-11-19-withholding-competence.md` be annotated (C4)?
3. [§06, process / documentation] Which branch's `decisions.md` is canonical until the in-flight branches merge (C14)?
4. [§06, process / documentation] #84 S1-F caps the period preview at 5 000 unbilled links (A25). Is that limit acceptable to the business?

## AI assistant (mcp)

1. [§02, AI assistant (auth/app/mcp)] In a `full` connection the assistant reaches staff (5 reads, 9 writes), audit records, member lists and partner payment accounts (`full_read`). Is that the intended product scope? The MCP doc says these are `closed`.
2. [§02, AI assistant (auth/app/mcp)] The member sees non-NF-e previews only through the model's relay. Should more sensitive writes (settlements, member changes, deletions) need approval on the system's own screen, like production NF-e?
3. [§02, AI assistant (auth/app/mcp)] Should `ASSISTANT_MULTI_COMPANY` be turned on in production? (Default `false` in compose.)
4. [§06, mcp / auth] Is excluding all employee data from the assistant (A7) the intended legal reading?
5. [§06, mcp / auth] The assistant may cancel a scheduled company purge (A15). Was that intended?
6. [§06, mcp / auth] Do ADR 0005's provisional parts (MC-6..MC-8) stand?

## auth

1. [§02] Equalize response timing on `POST /auth/sessions` (SEC-04)?
2. [§02] Outsider lock-out (R-01): accept, or add a notification or other mitigation?
3. [§03, auth / data_export] `assistant_connections.company_id`/`scope` remain as legacy nullable columns after the multi-company change. Can they be dropped (needs explicit approval)?
4. [§03, auth / data_export] Inbox tables are never pruned. Is a retention policy wanted?

## audit

1. [§03] Partitions are created only 2 months ahead and there is no default partition. Is an alert on partition creation wanted? Retention ("forever") needs a decision before volume grows.

## party

1. [§01] Are other company kinds (cooperative, trading, farm acting as a merchant) planned beyond `Farm` and `GrainMerchant`?
2. [§03] Must one partner be able to hold several CPF/CNPJ (e.g. a producer with several farms or state registrations, a group of companies)? Today that needs one partner per document.
3. [§03] Should names be normalized for display (title case) or kept as typed? Only a search key is normalized today.
4. [§03] Is a migration/import of partners from the previous system expected? None exists.
5. [§03] When does release R3 of #65 (drop `party.partners.phone`) happen, and what is the status of partner groups (#71 S5, branch `build/be-71-s5-party`)?
6. [§03] `phone_proven_at` was backfilled as `confirmed_at` for some users without evidence: acceptable as "proven"?
7. [§04] Several CNPJs per entity: where does the group live (party), and when is S5 scheduled? The user asked twice (2026-11-03, 2026-11-10) and it does not exist.
8. [§04] Title-case names: was a rule requested? No spec or decision was found. Confirm whether names should be normalized (and whether existing names are migrated).
9. [§04] Legacy migration of partners or opening balances from the previous system: is there a planned import beyond the assistant's 100-item preview? Who validates duplicates without a document?
10. [§04] B11: what counts as an "open account" (any open title? only grain-related?), and does the guard also block `remove` or only `purge`?
11. [§05] R10: When will the "one entity, several CNPJs" group come (the #71 "Grupo" filter, client credit)? Should purchases ever take it? G-1 excludes them for now.
12. [§06, party / platform admin] After D13 (2026-11-27), does ADR 0014 (TOTP admin, directory, backup panel) stay, shrink, or need replacing (Q-PA1)?
13. [§06, party / platform admin] Is the CPF-takeover risk accepted by the Maestro (A18) acceptable for a multi-customer product?

## finance

1. [§02] When will the grain-merchant-only finance features (lousa, grain purchases, withdrawals, contracts, withholdings, harvest closing) be enforced by company kind in the API, not only in the screens (backlog #59)?
2. [§02] Should manual records be able to reference a partner, so a partner purge anonymizes their text (Pending)?
3. [§03] Corrections in place (ADR 0022) vs reversal rows: is the audit trail alone enough for the accountant, or is a visible correction history per lançamento or baixa required?
4. [§03] When a stock reversal leaves a sale or purchase `reverted` because the title has settlements, what is the expected user workflow, and should there be a worklist?
5. [§03] Who runs the `installments.company_id` backfill and contract step, and when?
6. [§03] Should a missing finance record for a stock movement (dead-lettered event) be detected and alerted on?
7. [§03] Should the monthly withholding payable keep growing after it is paid, or should a new payable open (`withholdings.md` l.96)?
8. [§03] Harvest closing snapshot vs live position: how should divergence after a closing be presented?
9. [§04, finance (contracts, lousa, withdrawals)] Sale contract with several buyers: production keeps a principal buyer and Fixed-only, while the 2026-11-10 decision removed the principal and allows ToBeFixed with a CNPJ per fixação. Confirm the migration of existing contracts and the slice order.
10. [§04, finance (contracts, lousa, withdrawals)] B14 / B15: confirm permission names, whether the owner bypasses, and whether a negative adicional also applies to ToBeFixed contract premiums (today `Contract` refuses `premium < 0`).
11. [§04, finance (contracts, lousa, withdrawals)] B12: the time zone and field for `purchased_at`. Should the lousa's retroactive posting (past `effective_at`) be restricted or audited as a correction?
12. [§04, finance (contracts, lousa, withdrawals)] Withdrawal fee: under B10, which rate applies to grain received before the table existed (Q-F4)? Should `withdrawal update` of `fee_per_sack` survive?
13. [§04, finance (Funrural)] Is Funrural withheld only on purchases backed by a producer NF? Production withholds regardless of NF, and no rule was found either way.
14. [§04, finance (Funrural)] Funrural for farms: the 2026-10-26 decision says grain merchant only, but the backend serves both kinds and the competence spec lists Farm. Confirm.
15. [§04, finance (Funrural)] Competence Q-7 (a document whose key is ignored never uses its typed date): confirm the default.
16. [§04, finance (Funrural)] The recompute screen (slice 4c): is it needed before the first production recompute, or is the API enough?
17. [§04] What is "Sicredi - Marco Filho"? An account of which company, a sócio's personal account used for company payments, or a label for "money that isn't the company's" (#47 assumption, never answered)? How should its balance count in Caixa / receiving capacity?
18. [§04] Retirada de sócio (money): should it be a distinct concept, for example a transaction kind or a system category excluded from the expense and category reports as equity, or stay a manual `Out` with a user category, as today?
19. [§04] Card purchases in installments: confirm the #47 decisions (card registry, payable to the bank per bill due date, bill paid at once) and the priority. Today a card is only an account.
20. [§04] "Somente o Dono" for correcting transactions and settlements: owner by default but grantable (as built), or never grantable? Open since 2026-11-13.
21. [§04] Inter-company settlements (ADR 0025 U-5): do the companies settle the amounts between them later?
22. [§04, finance documents (attachments)] Is search by amount, issuer/CNPJ, access key or boleto line needed in `GET /documents`? Today it searches the file name and description only.
23. [§04, finance documents (attachments)] OCR / extraction (phase 2): when, and for which types first (comprovante PIX, boleto, cupom)?
24. [§04, finance (recurring bills)] Recurring payables ("contas recorrentes", e.g. Procer Automação): which fields are needed (supplier, amount fixed or variable, due day, category, plantio or cost center, start and end, adjustment index)? Should it launch ahead (like #74's two open months) or remind only?
25. [§04, finance (recurring bills)] Should a recurring bill be able to target a machine cost center, once machines exist?
26. [§05, finance — withholdings (Funrural)] R1: Should a purchase carry an "NF / S/ Nota" mark that decides Funrural, replacing or adding to the producer's setting? Today the code never looks at whether there is an NF. Where was this rule decided? It is not in `decisions.md`.
27. [§05, finance — withholdings (Funrural)] R1: Should the API refuse withholding taxes for a `Farm` company (backlog #59), or is the screen-only restriction enough?
28. [§05, finance — withholdings (Funrural)] R2: After the whf1 release, who runs the first recompute dry run on production history, and when?
29. [§05, finance — withdrawals and fees] R6 / B10: Do the moisture and impurity ranges come from the ticket's discount codes (the moisture mark), from the measured values, or from both? What happens to tickets received before the table exists (the rate locked at receipt is missing)?
30. [§05, finance — withdrawals and fees] R6: The per-withdrawal fee override needs only `withdrawal:update` today. Does B10's "permission + mandatory reason" replace it for every withdrawal?
31. [§05, finance — withdrawals and fees] R7: Until #84 is deployed, should Porto Cereais' withdrawals keep the generic fee? Should someone correct the ones already charged after "pode aplicar"?
32. [§05, finance — input purchases and fiscal] R8: Should the system know about venda-futura NFs (CFOP 5922/6922) and block "Criar conta a partir das duplicatas" on them? Should it link each remessa (5116/5117) to its venda futura, warning on a double payable?
33. [§05, finance — accounts] R12: Does "owner only" still stand for correcting an opening balance once there are transactions? The question of 2026-11-13 has no answer in `decisions.md`.
34. [§07, Finance] Must an API or integration-key settlement, transaction or transfer always carry `version` or an idempotency key, so a retry cannot pay twice?
35. [§07, Finance] When `installments.settled` disagrees with the settlements, should the system refuse the estorno (and alert) instead of clamping to zero?
36. [§07, Finance] Is pricing a harvest closing at the lousa in effect *now* (not at the closing date) intended?
37. [§07, Finance] Should a shrink of a title total spread over earlier open installments instead of refusing when the last installment is too small?
38. [§07, Finance] Should a fixation value above the title amount be reported instead of silently ignored (`release_fixation_items`)?
39. [§07, Finance] Withholding competence Q2 ("paid month never emptied") and F-8 (hold all leavers vs a minimal subset): still open (IN PROGRESS — branch `origin/agent/whf1`).

## fiscal

1. [§03] Inutilização of skipped numbers (rejected or denied notes): when will it be specified (`fiscal/docs/pending.md`)?
2. [§03] Homologation and production share `next_number` and the issued-number unique key. Should the first production note restart the numbering?
3. [§03] Should `fiscal.invoices.total` / duplicatas be reconciled against finance titles for the same operation?
4. [§04, fiscal (NF-e import)] ADR 0018 Decision 10 names three pinning tests that are not in the tree, including `inventory_consumes_only_its_known_inputs`. Should they be added before more fiscal or event work? (For the team, but it guards a user rule.)
5. [§04, fiscal (NF-e import)] When do the link suggestion and note↔manual-title linking (S5 part 2) ship? Both are disabled today.
6. [§04, fiscal (NF-e import)] Retention U-1 (5 years from issue vs. from 1 January of the following year): the accountant's answer is pending, and the purge job is off.
7. [§07, Fiscal] May the série change after notes are issued? If so, should each (série, environment) have its own counter?
8. [§07, Fiscal] Priority of inutilização and CC-e (`pending.md` item 2) and of reconciling lost cancellations (item 5).
9. [§07, Fiscal] The note for a sale a fixar (item 3), and the vehicle UF for plates (item 4).

## inventory

1. [§02] Should `GET /movements` and `GET /movements/{id}` hide the other company's `product_id`, `owner_id`, `harvest_id` on inter-company transfers, as the data export already does (Pending 2)?
2. [§02] Storage fee: confirm it stays unbuilt and that nothing new may block it.
3. [§03] Should there be a periodic reconciliation of `stock_balances` against `movement_lines` (quantity exact, value by replay), and who acts on a mismatch?
4. [§03] Is a negative partner balance with `value = 0` acceptable to show in reports as "deve grãos", and must it be settled before a harvest closing?
5. [§03] Pending item 2 (`inventory/CLAUDE.md`): should the API hide the other company's ids on inter-company transfer lines?
6. [§04, inventory (ownership, withdrawals)] B13 / #99 Q-H1..Q-H4: the position of sem safra, the remainder beyond every harvest, the own stock, and existing tickets. Should the manual harvest choice on repost for outbound tickets be removed entirely?
7. [§04, inventory (ownership, withdrawals)] Should the receiving capacity count what negative-balance producers owe?
8. [§04, inventory / finance (insumos)] Should receiving and conferência of insumos be a step of its own (ordered → received → checked → in stock), or is "input purchase = entry" enough?
9. [§04, inventory / finance (insumos)] Seeds: should they be bought and stocked in bags (sacas) and converted with a fixed factor? Is that 25 kg per bag, per product or per cultivar, or the seed count? Should seeds leave stock only through planting applications (Q-6 note, 2026-11-19)?
10. [§04, inventory / finance (insumos)] The setting "Defensivos só saem do estoque por aplicação" (Q-5): when? And the production clean-up of the manual "Uso na Soja 2026/27" exits before field applications are recorded: when will "pode aplicar" be given?
11. [§05, inventory / weighing] R5 / B13: Should a withdrawal larger than the oldest safra's balance be split into several movements (one per safra)? Which safra goes negative when every safra is used up? Does manual harvest choice on `POST /movements` and repost go away too?
12. [§06, inventory / weighing / scale-app] Should backlog #83 be closed as delivered by manual-movement-reversal (C5)?
13. [§06, inventory / weighing / scale-app] Do the scale-app provisional parameters (A17: weight tolerance, N = 30 days, several products per ticket) need individual review before a second customer uses the app?
14. [§07, Inventory] On reopening a harvest closing, what should happen to the surplus already posted: an automatic reversal, a new adjustment on re-close, or a manual fix?
15. [§07, Inventory] Should stock value (cost basis) be reconciled with the movement costs, and which number is authoritative when they differ?
16. [§07, Inventory] Should one active stock movement per ticket, field application or closing be enforced by the database?
17. [§07, Inventory] Integration keys and the assistant cannot confirm a negative balance (ADR 0031 L-2): refuse, or allow with a confirmation?
18. [§07, Inventory] S4: the setting "Defensivos só saem do estoque por aplicação" (Q-5).

## weighing

1. [§01, weighing / scale-app] Will other scale programs (besides Balanças Jundiaí) be supported? Should the release channel move off a personal GitHub account?
2. [§02, weighing / desktop scale app] Scale facts (units, time columns, cancel flag, product name) are still pending for the BJ adapter. Who supplies them, and when does the Windows build get verified?
3. [§02, weighing / desktop scale app] Should the `register` record get subjects when participants are linked later (Pending)?
4. [§03] Should a ticket whose stock movement was reverted be purgeable while inventory/finance keep movements naming it?
5. [§03] What should happen to #84 service statements (snapshotted weights and moisture) when a billed ticket is corrected (revert/correct/repost) or removed?
6. [§03] Who reconciles a ticket stuck in `requested`/`reversal_requested` after its event failed permanently?
7. [§03] Pending in `weighing/CLAUDE.md`: subjects of `register` audit records for aliases linked later (LGPD anonymization).
8. [§04, weighing / drying (receipt)] B10 / #98 Q-F1..Q-F7, especially Q-F3: fee per receipt requires splitting a producer's balance by receipt, which contradicts the current single-balance model.
9. [§04, weighing / drying (receipt)] Impurity: the scale has no impurity mark today. Which discount code carries impurity at each scale, and what if several do?
10. [§04, weighing / drying (receipt)] #84 S2 ("no moisture table") vs B10 (moisture/impurity table): confirm that service-linked tickets never use the table (Q-F5) and that the two fees can never apply to the same saca.
11. [§07, Weighing] Should a soft-deleted ticket free its scale `external_id` for a re-send?
12. [§07, Weighing] AC-2a (the own-stock status/counter split) is still not delivered: when?

## drying

1. [§03] Readings can be edited or deleted with no history except audit. Is that acceptable for quality disputes with producers?
2. [§06, drying / finance] The drying module removal (decided 2026-10-28/29, re-confirmed 2026-11-14) has not happened on the production lineage. Does it still stand, given the 2026-11-27 B10 decision on a variable drying/cleaning fee table? Is the lost ADR 0007 to be rebuilt?
3. [§06, drying / finance] Are the agent defaults A3, A4, A5 and A10 accepted as business rules: board-price valuation of unpriced purchases, max 50 sócios, sobra valued at 0 without a board price, closed sale contracts counting as "Vendido em contrato"?
4. [§06, drying / finance] Was the R$ 100 bilhões money cap (security L-1) approved by the user? decisions.md line 26 lists it as open.

## farming

1. [§03] A colheita never enters stock. Is a farm that also stores its own grain (no cerealista) out of scope?
2. [§03] `harvest_records.ticket_code` is free text with no link to `weighing` tickets. Is that intended?
3. [§04] Integrada "Simples Remessa de Futura Entrega": how should the pair of notes (venda futura with duplicatas + remessa) be recorded so that only one payable exists? Options: register the input purchase only and forbid the duplicata payable on the venda-futura note, or link both notes to the input purchase. Should the system enforce this across notes?
4. [§04] Should the printed Ficha de Aplicação (#87) later become the source of a field application (the request leaves it out of scope)? Must the issued sheet number be stored on the application?
5. [§04] Should payroll allocated to `field` cost centers reach the plantio cost (decision U-9 of 2026-11-05)? It is not wired today.
6. [§04, farming / inventory (harvest history)] What does "harvest history from Milho 2026 onward" mean? - (a) Colheitas are recorded only from Milho 2026, and earlier safras are never typed? - (b) A multi-safra comparison report starting at Milho 2026? - (c) A data cut-over for an import? None of these is specified.
7. [§04, farming / inventory (harvest history)] Is a safra-over-safra report needed (the same talhão across safras, crop by crop), given that `GET /farming/reports/harvest` takes one safra only?
8. [§04, farming / inventory (harvest history)] Should a farm have its own "close" of a safra (a frozen produced / sold / cost per saca), as the grain merchant has with `harvest_closings`?
9. [§04, farming / inventory (harvest history)] Does backlog #50 (colheita read from the cerealista's tickets) replace manual typing for the history, and from which safra?

## payroll

1. [§01] Should `farm_october_2026` (the SCVC accountant's rubric codes) be seeded for every new Farm, or only offered as a template?
2. [§01] Are the `grain_merchant_default` values (Lucro Real, FPAS 515, RAT 0%) right for SCVC? Are they acceptable as defaults for other merchants?
3. [§03] Revenue codes for DCTFWeb/DARF and FGTS Digital (seeded empty) and the farm's code for the 13th advance (`payroll/CLAUDE.md` Pending 1-2).
4. [§03] Should a finance title linked to a guide be protected from edit/removal, or is re-reading at query time enough?
5. [§04, payroll / cost reporting] Expose employer cost per cost center (`EmployerCostsUseCase`) as a route and screen? Which permission: `payroll_summary:read`?
6. [§04, payroll / cost reporting] Cost per machine: is a machines register (fuel, maintenance, hours, operator) wanted, and in which slice? Today there is no entity and fueling is booked against a plantio.
7. [§04, payroll / staff] Transfers between Fazenda and Cerealista: should the system link the two employment records (same person, two employers), carry tenure and provision balances, or split one person's cost between companies? Today a move is a termination plus a new registration.
8. [§04, payroll / staff] "Paulo César Arica": confirm the rule, e.g. "his salary is always a Fazenda expense and must never be paid from or shown in Cerealista accounts". If it is a rule, should intercompany payments (ADR 0025) refuse payroll-category titles, or titles of named employees?
9. [§04, payroll / staff] The Cerealista gets no rubric seed (`ensure.rs`). Will the Cerealista's accountant codes be provided, and are the Cerealista's FPAS 515 / RAT / FAP values confirmed?
10. [§04, payroll / staff] Priority and order of the unbuilt payroll slices: - P5, "Ajustar conta ao líquido"; - P6, labor in the plantio cost, the cost-center report and the Fazenda × Cerealista compare; - P8, the employee cost-center field.
11. [§04, payroll / staff] The revenue codes (DCTFWeb/DARF, FGTS Digital) and the farm's 13th-advance code are still waiting on the accountant: who follows up, and by when?

## staff

1. [§03] Is it acceptable that purging an employee keeps finance payments/payables whose `origin_id` points to deleted launches?
2. [§03] Should the history of salary terms be kept in tables (today the history is replaced on each raise and the rest is in audit)?
3. [§03] Time clock as an internal control, not a REP-P: still to be confirmed with the accountant/labour lawyer (`staff/docs/time-clock.md`).
4. [§05, staff / payroll] R9: Should a guard in the system keep an employee's salary away from Cerealista accounts (e.g. block shared/intercompany payments of salary titles), or is it a data-entry rule (register him only at the Fazenda)?
5. [§06] #88: are Q-1 (c) and Q-2 (a) final, as decisions.md says, and is Q-3 still open (C8)? What priority for the security gap that a terminated employee keeps access?
6. [§07, Staff / payroll] Should a punch at the same instant for the same employee be rejected as a duplicate?
7. [§07, Staff / payroll] DCTFWeb/DARF and FGTS revenue codes, and the 13th-advance code: waiting on the accountant (`payroll/CLAUDE.md` Pending).

## procurement

1. [§02, procurement / notification / payroll / staff] Procurement typed names (requester, buyer, stores) are never anonymized by a person's purge. Is that acceptable?
2. [§02, procurement / notification / payroll / staff] Notification: SMS stays out of scope? What to show when a name cannot be found?
3. [§02, procurement / notification / payroll / staff] Payroll: DCTFWeb/DARF and FGTS Digital revenue codes, and the farm's code for the 13th advance (Pending A3-S, A5-1).
4. [§02, procurement / notification / payroll / staff] Staff face check: which provider, and when?
5. [§03] Should undoing a choice/purchase keep the previous choice/approval as history in the data, not only in audit?
6. [§03] Should `requested_by`/`bought_by`/store names reference employees or partners (Pending 1, backlog #34)?

## notification

1. [§03] Should `PurchaseApprovalRequested`/`PurchaseApprovalDecided` and `DailyReportReady` be delivered? If yes, their templates and subscribers are missing. If no, should procurement stop enqueuing them, given that they accumulate in `outbox.events`?
2. [§03] `ticket_removed_at_scale` is allowed by the `CHECK` but has no template in code: planned or obsolete?
3. [§03] Retention of `notification.deliveries` (destinations are personal data) is unbounded until the user is purged. Is a retention period required?

## tasks

1. [§02] Routines (`Routine`, `RoutineRun`, `routine:*` permissions) and the daily report job are documented but missing from production code. Were they lost with the stale lineage, and should they be rebuilt (and in what order versus #80/#81)?
2. [§03] Routines are specified (`docs/routines.md`) but have no tables or code in production: confirm their priority and whether the doc should be marked "not built".

## printable_forms

1. [§04] The board (w192) still lists "user approval of spec and ADR" as the blocker, while ADR 0035 says accepted. Confirm that spec v5 is approved, and approve the texts in `texts.md` so DBA slice 1 can start.
2. [§04] After this delivery: which standard template first (the Ficha de Aplicação), and when should issued forms link to the lançamento da aplicação?

## assets (tools/machines)

1. [§04] Is a machines / implements / tools registry wanted? Minimum fields: identity, type, plate/serial, location, custodian, hours/fuel, maintenance. Should it link `payroll.cost_centers` (`machine_id`) and farming applications (abastecimento)?
2. [§04] Tools today can only be stock products (`PartType::Tool`). Should tools be tracked individually (custody per employee), or stay consumables?

## monitoring (cameras)

1. [§02, monitoring (in progress)] ADR 0033 Q-P13 (how the recordings disk is unlocked), and confirming the accepted risks: Control API protected only by network, RTMP in clear.
2. [§04, monitoring (cameras, GPS)] GPS trackers: which devices, which use (machine location, hours, fuel, theft), and should they live in `monitoring` as A2 anticipates?
3. [§04, monitoring (cameras, GPS)] The camera slice 1 go-live depends on the field tests (A9, Q7) and the lawyer's view on consent (B6). Who owns these, and when do they happen?
4. [§04, monitoring (cameras, GPS)] Q-D1 (a disk notice to the person registering a camera) and Q-P13 (unlocking the encrypted recordings disk after a reboot, manual or automatic) are needed before slice 2.
