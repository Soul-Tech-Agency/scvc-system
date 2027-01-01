# ADR 0048: Encontro de contas (#126): one payable and one receivable of the same partner settled against each other, and how it fits #128 and #131

**Note of 2026-12-30, what was built differently:** (1) `GET /offsets/export.csv` (D4.3) is not streamed in keyset pages: one query, cut at 10,000 rows, with the last line `truncado`. (2) In the company export's `compensacoes.csv` (D10.4), "Conta a pagar lançada por" is the member's id, not the name, like the other author columns of that file. A title the assistant entered counts as that member's.

**Status:** **proposed, Revision 6 (2026-12-15 night, America/Sao_Paulo)**: the user's answers to Q-19..Q-24 (encontro) and Q-4 (não cobrar) ("aceito as recomendações") folded, section R6; nothing is open with the user. **Revision 5**: round 3 text and plan items folded, section R5 (no further round). **Revision 4**: contract gaps from the designer's screens (`agent/ux-offset` @ `2db90d16`, `frontend/docs/design/screens/finance/encontro-*.md`, `encontros.md`) folded, contract only, section R4. **Revision 3**: round 2 (DBA APPROVED, QA [Security] APPROVED, Code Reviewer APPROVED WITH CHANGES) text and plan items folded in place, section R3 (no further review round). **Revision 2**: review round 1 (Database Architect, Code Reviewer, QA [Security]: all APPROVED WITH CHANGES) and the user's answers to Q-1, Q-2 and Q-3 (encontro) (Lauro, 2026-12-15) folded in place; section R2 lists finding → change and wins where an earlier text was missed. Revision 1 (same day) by the Software Architect (`arch-offset`). Track **Full** (money, permissions, an authorization rule on title authors, a partner-purge subscriber, migrations, three modules). Reviews: Database Architect (D9, D2.3, D3.2, D9.1), QA [Security] (D2.2, D3.1, D4, D6, D9, D9.1, D11), Code Reviewer on each slice. Nothing here is built. Nothing is open with the user (Revision 6).
**User decisions of 2026-12-15 (through the Maestro):** Q-1 (encontro): the agreement date can't be earlier than the issue date of the newer of the two titles (as "Não cobrar"); an earlier verbal agreement goes in the reason. Q-2 (encontro): the reversal works like "Não cobrar": owner only, reason of at least 10 characters, nothing deleted, both sides reopen together, refused in a closed month until it is reopened. Q-3 (encontro): option (b): on a partner's data-deletion request the amounts, the date and who acted are kept (legal retention) and the free-text reasons become the fixed text "Removido a pedido do titular".
**Spec:** `docs/product/features/offset-settlement.md` on `agent/po-offset` @ `4cf2ef5c` (decisions Q-1..Q-18, the last three answered 2026-12-14; AC-1..AC-27 with AC-20a/b/c and AC-22a/b/c). The user's answers above change AC-6 (date floor), AC-17/AC-22 (reversal owner only, reason ≥ 10) and add a partner-purge rule: the PO folds them (Notes for the PO). Module rules on the same branch: `backend/crates/finance/docs/titles-and-settlements.md` § "Encontro de contas (#126)", `documents.md`, `expense-report.md`; `backend/crates/weighing/docs/stock.md`, `scales-and-import.md`; `backend/crates/inventory/docs/transfers-and-reversals.md`. **Backlog:** #126 (and #128, #131 for the fit).
**Builds on, and does not repeat:**
- **ADR 0042** (`docs/adr/0042-shared-no-bank-settlement-and-waiver.md`, on `main`, with revision R/R2 on `agent/adr0042r`): D1 (one no-bank mechanism, `SettlementKind::Offset` + `offsets.purpose`; `encontro` is one purpose), D2 (the rules every non-barter purpose follows), D3 (reports), D4.6 (the encontro's owner rule and the title author columns, user Q-D of 2026-12-11), D5 (the two-company pair), D9 (M1/M1a migrations, Q-A approved), D9.R (`guard_reversal` and the purge setting).
- **ADR 0042 amendment #140** (`docs/adr/0042-amendment-140-not-charged.md` on `agent/arch-alloc`, A1..A12): names (`not_charged`, never `waiver`), A2.4 (the owner-only reverse with a reason of at least 10 characters, which the user now applies to the encontro), A6 (N1a builds `generalize_offsets`), A11.1 (the shared guard `finance.assert_offsets_checks_known()`, the trim and invisible-character class), A11.2 (one "something is settled" predicate and the origin-path table), A11.3 (readers of settlements), A11.4 (lock orders, date floor), A12.3 (who sees a reason). N1a and N1b1 are built on branches (`agent/n1a`, `agent/n1b1`), not on `main`.
- **ADR 0043** (`agent/arch-alloc`): §7.1 and A8 (a live encontro blocks ending a part; `received` counts it), §15 RAT-01.
- **ADR 0045** (`agent/arch-close`): D1 period keys (step −1), D3 `PeriodTouch`, D7.5 (offsets: key and `check_month` on the agreement date; S2-A4 "offset hook, needs #126"), D9 `period_closed`, R2.4 (purge bypass).
- **ADR 0047** (`agent/arch-socio`, Revision 6): D3.2/D3.3 (a bill "por conta do sócio" settled by an encontro debits the sócio's ledger), D4.1 (`ledger` refused on the encontro routes), D4.5 (`settled_elsewhere`), Revision 2 F1 (the guard-function fallback pattern).
- ADR 0003 (barter), ADR 0016 (documents), ADR 0022 (correction), ADR 0025 (Delta 11 shared objects, lock order), ADR 0032 D3.4 (the `HarvestClosingDirectory` port pattern), ADR 0004 (assistant classes), ADR 0008 (ticket removed at the scale; review).

**Route contracts:** [0048-encontro-de-contas.openapi.yaml](0048-encontro-de-contas.openapi.yaml).
**Privacy:** no production names, ids or amounts. The examples are invented.

## Context

Facts from `main` (`3c31c945`) and the branches named above:

1. **Settlements.** `SettlementKind` is `Payment { account_id }`, `Offset { offset_id }`, `Intercompany { payment_id }` (`crates/finance/src/enterprise/entities/settlement.rs`). `settlement_is_offset` already refuses a correction of an offset (`settlement.rs`, `usecases/settlement/update.rs`). `Title::has_settlements()` has about 50 call sites outside tests (edits, removal, revaluation, cancels), so a **live** offset already blocks them. `DELETE /settlements/{id}` on a barter offset reverses the whole offset (`usecases/settlement/remove.rs` → `reverse_offset`).
2. **Offsets on `main`.** `finance.offsets` and `OffsetRecord` have `contract_id` and `sale_id` required, no purpose, no reason, no author (`enterprise/entities/offset.rs`). Only the barter writes it.
3. **Offsets on the N1 branches (not on `main`).** `agent/n1a`/`agent/n1b1` carry `20261215100000_generalize_offsets` (purpose `TEXT NOT NULL DEFAULT 'barter'`, `reason`, `created_by`, `reversed_by`, `reversal_reason`; `contract_id`/`sale_id` nullable; `offsets_purpose_check` already lists `encontro`; Q-A's shape CHECKs), `validate_offsets`, `add_offsets_not_charged_reason`, the guard `finance.assert_offsets_checks_known()` (it **raises on any CHECK name or purpose it does not know**), `OffsetPurpose`, and `POST /offsets/{id}/reverse { reason, version }` (owner checked before the body is read). #126 adds **no purpose value** and reuses that route as it is.
4. **Purge facts.** `finance.settlements.title_id` and `finance.installments.title_id` are `ON DELETE CASCADE` (`20261015200000_create_finance_tables`). `purge_title` (`infra/database/unit_of_work.rs`), `Title::check_removable()` and `has_settlements()` look only at **live** settlements, so a title whose settlements were all reversed can be purged today and its reversed settlements cascade away. `finance.purging_company`, `authorize_purge` and a `BEFORE TRUNCATE` guard are designed (ADR 0042 D9.R, ADR 0045 R2.4) but **built nowhere** (not on `main`, not on `agent/n1a`).
5. **Title authors.** `finance.titles` stores `created_at` and no author; who created a title is only in the audit. ADR 0042 D4.6's M1a is **not built on any branch**.
6. **Documents.** `finance.document_links_type_target_check` (`20261105130000_add_documents`) allows `comprovante`, `recibo`, `outro` on a settlement; `DocType::goes_on(TargetKind)` (`enterprise/value_objects/doc_type.rs`) is the use-case refusal. Retention: every type but `outro` is kept for the legal period **after its last link** (`DocType::is_retained`). Nobody else widens the CHECK on an open branch.
7. **Operations and stock movements.** `finance.sales.movement_id`, `finance.withdrawals.movement_id`, `finance.purchases.stock_movement_id` (nullable, no index) and the input purchase's entry movements tie an operation to its movement. A stock reversal reaching `finance` for an operation whose title has settlements keeps the title and marks the operation `Reverted` (`usecases/movement/apply.rs`): AC-20c's fallback.
8. **Upstream undo.** `weighing` publishes `TicketStockReversalRequested` from three use cases: `RevertTicketUseCase` (`usecases/ticket/revert.rs`; direct revert and the first step of a correction), `RevertScaleRemovalUseCase` (`usecases/ticket/revert_scale_removal.rs`, `POST /tickets/{id}/scale-removal/revert`, the review's "Estornar do estoque") and `DecideScaleChangeUseCase` with the decision Apply (`usecases/ticket/decide_scale_change.rs`, the review's "Aplicar alteração"), each reading `ticket.stock().movement_id()`. `TicketSources` has no `finance` port. `inventory`'s manual reversal (`usecases/movement/reverse.rs`) already reads `finance` through `HarvestClosingDirectory` (adapter `app/src/adapters/finance_harvest_closing_directory.rs`). The scale's automatic reversal of 2026-12-03 is built (B2/B3): the jobs `resolve_scale_removals` and `resolve_scale_changes` (`infra/jobs/mod.rs`, use cases in `usecases/ticket/resolve_scale_removals.rs` and `resolve_scale_changes.rs`) reverse a ticket that is not linked, else send it to review.
9. **Period close.** ADR 0045 (S1 not on `main`) gives `share_periods`, `PeriodTouch { company_id, month, account_id: None }`, `period_closed`; S2-A4 reserves "the offset hook (needs #126 merged)".
10. **Sócios.** `Settings.shareholder_ids` is on `main`; ADR 0047's `shareholder_bill_links` and ledger are not built.
11. **Partner purge.** `finance` does **not** consume `PartnerPurged` today: titles and their texts are kept under legal retention with the partner id as history (user, 2026-11-27; `crates/finance/docs/integration.md`, "Personal data on a partner's purge"); only the audit anonymizes, through `personal_fields`. Q-3 (encontro) adds one narrow exception for encontro reasons (D9.1).
12. **Errors.** A 403 always answers code `forbidden` (`backend/docs/http.md`, `shared_kernel`); a specific text goes through `UseCaseError::ForbiddenBecause { permission, message }`. `ErrorDetail` has no free `detail` object.

## D1. Boundaries

| Concern | Module | Why |
|---|---|---|
| The encontro (offset row, its two settlements, reversal), its checks, labels, reports, export, documents, audit, the author columns of titles | `finance` | every row it touches is `finance`'s; one transaction per write |
| "Does this movement's operation have a title with a live encontro?" | `finance` public query, read by `weighing` and `inventory` through **their own ports** | ports only read, on their own connection (ADR 0045 D2) |
| Refusing a ticket revert / a manual stock reversal | `weighing` / `inventory` | the refused write is theirs |
| Replacing encontro reasons on a partner's purge | `finance` subscriber of `party`'s existing `PartnerPurged` | the rows are `finance`'s; the event exists |
| Who is a sócio | `finance` `Settings.shareholder_ids` | own table, same transaction |
| Names of members and partners | `party` through the existing directories | — |

No new event; no payload change. Two new port methods (D6) and one new subscriber (D9.1).

## D2. The encontro: shape and rules

### D2.1 What is written (one commit; AC-1, AC-3, AC-11)

- One `finance.offsets` row: `purpose = 'encontro'`, `amount`, `settled_on` (the agreement date), `reason`, `created_by` (the member), `contract_id`/`sale_id`/`allocation_id` NULL (Q-A's non-barter branch, as built by N1a).
- Two settlements of kind `offset`, **exactly one on a payable installment and one on a receivable installment**, each of `amount`, `settled_on` = the row's, interest = discount = 0, no account, no transaction, `company_id` = the row's.
- Each installment's `settled` grows by `amount`; each title's `version` +1. Nothing else, except the sócio hook of D7.2.

The domain gets one value, `Encontro`: built from two `(Title, installment_number)` sides, the amount, the date and the reason, it runs every pure rule of D2.2 and returns the `PlannedOffset` (row and two settlements). **#131's `intercompany_offset` reuses it** for each company's half (D8).

### D2.2 Checks, in this order, all before any write

`POST /offsets` with `purpose: "encontro"` (`finance_offset_register`):

1. **Caller.** `require_user`: an integration key or `System` gets **403 `forbidden`** (AC-22c). Then owner or `settlement:create` (403, body unread; AC-22).
2. **Body** (`deny_unknown_fields`; `invalid` with `field`): `purpose` = `encontro`; `amount` > 0 and ≤ the money cap (AC-5); `settled_on` present ("Informe a data do acordo."), ≤ today in Brasília ("A data do acordo não pode ser depois de hoje.", proposed) (AC-6); `reason` trimmed (Unicode spaces included, #140 A11.1's trim), 1..200 characters, no control or invisible character (N1a's class) ("Informe o motivo do encontro de contas."; AC-7); no `interest`, `discount`, `fine`, `account_id` (AC-8).
3. **Titles found.** Both `title_id`s of the active company, not removed, each `installment_number` existing: else **404 `not_found`** (AC-4). A title the caller can't read (an employee's) answers the same 404.
4. **Date floor (user Q-1 (encontro), 2026-12-15).** `settled_on` ≥ the issue date of the **newer** of the two titles. Titles have no `issued_on` column: the issue date is N1b1's helper `not_charged::issued_on(title)` (the Brasília date of `created_at`, immutable), **reused, not copied** (moved to a shared place in `usecases` if E2b needs it outside `not_charged`); the same rule as "Não cobrar", #140 A11.4: else `invalid` on `settled_on`, "A data do acordo não pode ser antes da emissão das contas." (proposed). An earlier verbal agreement is written in the reason; the dialog's hint says so.
5. **Kinds.** One `Payable` and one `Receivable`: else 422 `encontro_title_kinds` "Escolha uma conta a pagar e uma conta a receber." (AC-3).
6. **Exclusions** (422, nothing written): origin `employee_payment`, `monthly_withholding`, or a payroll title (`finance.payroll_titles`, which includes a manual title in a payroll category: see the note for the PO, CR-L4): `encontro_title_excluded` "Esta conta não pode entrar em um encontro de contas." (AC-9); an inter-company origin: `offset_title_intercompany` with **the spec's approved text** "As duas contas precisam ser do mesmo parceiro." (AC-2; ADR 0042 D5.6 gave the code another text: delta in D15); a retired title (`title_reversed`, once ADR 0037 R2's pointer exists).
7. **Same partner.** Both titles name the same `partner_id`: else 422 `encontro_partner_mismatch` "As duas contas precisam ser do mesmo parceiro." (AC-2; a payable "Sem favorecido" too).
7a. **Partner purged** (SEC-R2, follows from the user's Q-3): the partner is asked from `party` through the existing `PartnerDirectory::exists(company_id, partner_id)`; a purged partner's row is deleted by `party` (`partner_repository.rs`, `DELETE FROM party.partners`), so `exists` answers false: 422 `encontro_partner_purged` "Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele." (proposed). E2b checks whether `exists` also answers false for a partner only **removed** (soft) in `party`; if it does, the refusal also covers removed partners and that is acceptable (a removed partner gets no new operations); if a purged and a removed partner must be told apart, the **shared change** is a `party` query `find_partner_states(company_id, ids) -> { id, state: active | removed }` (absent = purged) with its `PartnerDirectory` method and `app` adapter, listed for the integration task. The candidates route refuses the same way.
8. **Sócio** (Q-17, AC-25): the partner is in `Settings.shareholder_ids` now: 422 `encontro_shareholder` "Encontro de contas de sócio é feito na conta corrente do sócio." Read in the same transaction (own table): a partner made sócio in the same instant is either seen or the encontro precedes it, which the spec accepts.
9. **Owner rule** (D4.2; AC-22a).
10. **Period pre-check** (D5): `check_month(settled_on)`.
11. **Lock and re-read** (D2.3): period key, titles `FOR UPDATE` in id order, both `version`s compared (409 `conflict`), open amounts, `partner_id` and `deleted_at` re-read.
12. **Amount vs open** (AC-5): `amount` ≤ the open amount of **each** installment: 422 `settlement_exceeds_installment` "O valor passa do que falta pagar desta parcela." with `field` = `payable.installment_number` or `receivable.installment_number`.

**Why the unlocked checks are safe (DBA-L5).** Steps 3–9 read without a lock. `created_at` (so the issue date of step 4), `created_by_kind`, `created_by` and `origin` never change; `partner_id` (a title update) and `deleted_at` (a removal) **can** change before the lock, but every such change bumps the title's `version`, and step 11 compares the version under `FOR UPDATE`: a stale read ends in 409 and nothing is written. The sócio list is not versioned on the title; the window it leaves is the one the spec accepts (step 8).

### D2.3 Concurrency (AC-10)

- Lock order: `share_periods` (ADR 0045 step −1) on the month keys of the write, **deduplicated and taken in ascending order** (on create: the month of `settled_on`; with D7.2 on a reversal: also today's month) → both titles `FOR UPDATE` in id order → insert the offset row → insert the two settlements → update installments and titles (`expect_one` with version).
- Two encontros, or an encontro and a payment, on the same installment: the second gets 409 or 422 `settlement_exceeds_installment`; `installments.settled ≤ amount` always.
- Against a reversal of the same encontro: the reversal locks the same titles first (D3.2), so they serialize.

### D2.4 What an encontro never touches

No account, transaction, statement, receipt indicator, barter figure (`offset_value`, `remaining_value`, `Offset::plan`), receiving capacity "Caixa", withholding, competence or Funrural payable (AC-11, AC-12, AC-26). The purchase's payable is already the producer's net, so AC-12 needs no code.

**RAT-01 (ADR 0043 §15) does not apply**: an encontro uses no lançamento and writes no transaction. Its only period rule is the company's month close (Q-18, D5).

## D3. Reversal, correction, origin

### D3.1 What is reversed (AC-17 as changed by the user's Q-2 (encontro))

`POST /offsets/{id}/reverse { reason, title_id, version }` (N1b1's route **unchanged in its gate and order**; `title_id` is new, required for `encontro`, optional for other purposes; additive under `deny_unknown_fields`), called from **either** settlement; `version` is the acting title's.

- **Who (user, 2026-12-15): owner only, for every purpose**, as #140 A2.4: `require_user` (integration key 403), then `require_owner` (403 `forbidden`) **before the body is read** (N1b1's order stands). `settlement:delete` is not enough for an encontro. The assistant never reverses (D11).
- After the gate: the offset is loaded by `(company_id, id)` (another company's id or an unknown one: 404), then the per-purpose branch: `encontro` and the "Não cobrar" purposes go on; `ledger` → 422 `offset_is_shareholder_ledger`; the pair purposes → 422 `offset_is_intercompany`; `reversal` → 422 `reversal_is_final`; `barter` → as N1b1.
- **`title_id` (SEC-F8).** When present, for any purpose, it must be one of the offset's titles: else 422 `invalid` on `title_id`. Required for `encontro`.
- **Reason (user, 2026-12-15):** **10..200 characters**, trimmed, no control or invisible character, **the same rule as "Não cobrar"** for every purpose on this route: "Escreva o motivo do estorno (pelo menos 10 caracteres)." (#140's text). The encontro's **create** reason stays 1..200 (AC-7, unchanged by the answer).
- **Partner purged (SEC-R2).** When the encontro's partner is purged (`PartnerDirectory::exists` false, D2.2 step 7a), the reversal still runs (the owner may need to undo it), but stores **"Removido a pedido do titular"** in `reversal_reason` and in the audit record's `after`, **never the typed text** (the typed text is validated, then discarded); the guard of D9.1 doesn't need to open, because the value is written by the ordinary reversal.
- **Answer (CR-M5 (b)).** 200 with the **acting title** (`title_id`), as N1b1 answers.
- **One commit, append-only, both sides together.** One `UPDATE` sets `deleted_at`, `reversed_by`, `reversal_reason` on the row **together**, from NULL; one `UPDATE` sets `deleted_at` on both settlements; both installments' `settled` drop by `amount`; both titles `version` +1. Nothing is deleted; both titles show "Estornado" with who, when, reason. A second reverse answers 404.
- **Closed month (user; Q-18):** refused with `period_closed` while the month of the encontro's `settled_on` is closed; allowed again after "Reabrir mês" (D5).
- **Write-once in the database** (D9, E2a): on an `encontro` row and its settlements, `to_jsonb(NEW) − {allowed columns} = to_jsonb(OLD) − {allowed columns}` must hold; the allowed columns go from NULL to set **once and together**; any other `UPDATE` (except D9.1's anonymization), and any `DELETE` outside the company purge, raises. When #136's insert-only reversal table (ADR 0037 R2 §11) is built, every no-bank purpose moves to it together, with no visible change (the user's "like Não cobrar").

### D3.2 Reversal locks

After the D3.1 checks: period pre-check on the month of the offset's `settled_on` → `share_periods` on that month (and today's with D7.2; deduplicated, ascending) → both titles `FOR UPDATE` in id order → the offset `FOR UPDATE`, `deleted_at IS NULL` (else 404) → the acting title's `version` (409) → marks. The other title is re-checked under its lock, never versioned by the client (#140 A11.4).

### D3.3 Other paths on an encontro's settlements

| Path | Answer |
|---|---|
| `DELETE /settlements/{id}` | 422 `offset_reason_required`; message by purpose (CR-M5 (d)): encontro "Estorne o encontro de contas pelo botão Estornar, informando o motivo." (proposed); "Não cobrar" keeps #140's |
| `PATCH /settlements/{id}`, ADR 0022 correction | 422 `settlement_is_offset`, the user's purpose-neutral text "Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la." (also for the barter, AC-18) |
| A comprovante or recibo on it | 422 `offset_has_no_payment` (as today) |
| Assistant `finance_settlement_update`/`_remove` | the same refusals at the preview |

### D3.4 The origin can't be undone, and a title with encontro history can't be purged (Q-6, AC-19, AC-20)

- `has_settlements()` already blocks edit, removal and revaluation of a title with a **live** encontro (AC-19; regression test EC-20).
- Every **origin path** of #140 A11.2's table keeps its code (`title_has_settlements` or the built one) and, when a blocking live settlement is an `encontro`, answers "Estorne o encontro de contas antes." (the user's). One predicate picks the text: `Title::live_offset_purposes()`. One test per path (EC-9). Never an automatic reversal; never an encontro left without its origin.
- **Single-title purge with offset history (DBA-H1).** Because settlements cascade with their title (Context 4), purging a title whose encontro was **reversed** would delete the reversed settlements and leave the encontro row with one settlement or none. `POST /titles/{id}/purge` (and every purge of a single title) answers **422 `title_has_offset_history`** ("Esta conta tem compensações no histórico e não pode ser excluída definitivamente.", proposed) when **any** settlement of the title, live or reversed, belongs to an offset of a guarded no-bank purpose (every purpose but `barter`). Checked in `check_removable`'s purge branch and re-checked under the title lock; the deferred triggers of D9 are the backstop. The company purge is not affected. The same gap was routed to the #140 lane; one check serves both.

### D3.5 Undo started outside `finance` (Q-16 (a), AC-20a, AC-20b, AC-20c): D6.

## D4. Who may record: the owner rule and the author of a title (AC-22a, AC-22b, AC-22c)

ADR 0042 D4.6 (user Q-D, 2026-12-11) is the design; this section closes what was open.

### D4.1 The author columns (E1)

- `finance.titles` gains `created_by_kind TEXT` (`user` | `system` | `integration`) and `created_by UUID`, nullable, **no backfill**: existing titles stay NULL = "Autor desconhecido" (user, 2026-12-11).
- Every title insert sets them in the repository insert (never in an update):
  - `user` + the member: a person's request, **whatever the origin** (manual, or generated by an operation the member registered); the assistant acting as the member is the member;
  - from an event: the envelope's `actor: CallerKind` (a member → `user` with the id; an integration key → `integration`); no actor → `system`. **Multi-hop chains** (a member's request → event → subscriber → event → subscriber that creates the title) carry the original actor through every envelope, so the title says `user` (SEC-F9);
  - `integration`: a request with an integration key; `system`: a job or subscriber with no actor.
- One helper `TitleAuthor::from_actor(&Actor)`. An **architecture test** lists the `Title::new*` constructors and the title-creating subscribers and fails when one takes no `TitleAuthor` or drops the envelope's actor.
- **CHECKs, `NOT VALID` then validated in a second migration (DBA-L1)** (the columns are new and NULL, so the scan proves nothing new, but `VALIDATE` under `SHARE UPDATE EXCLUSIVE` keeps the first migration's `ACCESS EXCLUSIVE` to a catalog change on a large table):
  - `titles_created_by_kind_check CHECK (created_by_kind IS NULL OR created_by_kind IN ('user','system','integration'))`;
  - `titles_created_by_shape CHECK ((created_by_kind IS NULL AND created_by IS NULL) OR (created_by_kind = 'user' AND created_by IS NOT NULL) OR (created_by_kind IN ('system','integration') AND created_by IS NULL))`.
- **Backstop (DBA-L2):** `finance.guard_title_author()` `BEFORE UPDATE OF created_by_kind, created_by, created_at ON finance.titles`: raises when any of the three changes.

### D4.2 The rule (D2.2 step 9)

A caller who is **not an owner** is refused when the payable was created **at or after** the receivable (`titles.created_at`; a tie counts, as the user decided in Q-D: "at or after") **and** the payable is
- the caller's own (`created_by_kind = 'user' AND created_by = caller`), or
- of unknown author (`created_by_kind IS NULL`), or
- **created through an integration key** (`created_by_kind = 'integration'`; SEC-F3: an integration key can be handled by any member, so its payables are treated like unknown author).

`system`, another member's payable, or any payable created before the receivable pass on `settlement:create`. An owner always passes. The receivable's author plays no part.

- **Answer (CR-M1):** 403 `forbidden` through `UseCaseError::ForbiddenBecause { permission: "owner", message }`; no own code, no `detail`. Messages (proposed, for the PO):
  - own: "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia." (the spec's);
  - unknown author: "Não se sabe quem lançou esta conta a pagar (ela é anterior a este controle). Este encontro de contas precisa ser feito por um dono da companhia.";
  - integration: "Esta conta a pagar foi lançada por uma integração depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia."
- The values read are immutable: no lock needed. The assistant runs it at preview and at apply for the member it acts for.
- **Accepted residual risks (SEC-F10; for the delivery log):** two members acting together (one creates the payable, the other offsets it); a member who created a payable **before** the receivable (or raised its amount later, an audited edit) and offsets it. Both visible through "Encontros por autor" and the audit; accepted under the user's Q-D decision. The owner-only reversal (Q-2) removes the reversal side of this risk.

### D4.3 The list and the filter "Encontros por autor" (AC-22b)

`GET /offsets?purpose=encontro` (`finance_offset_list`, `full_read`): **owner or (`settlement:read` and `title:read`)** (SEC-F4), paginated as `http.md` (`per_page` 1..100, default 20), ordered `settled_on desc, created_at desc, id`, served by `offsets_encontro_company_idx` (D9):
- filters: `from`/`to` (on `settled_on`), `partner_id`, `created_by`, `payable_created_by`, `payable_author=same|different|unknown|system|integration`, `status=live|reversed|all` (default `all`);
- each line: `offset_id`, `settled_on`, `amount`, `reason`, `partner_id`/`partner_name`, both sides (`title_id`, `description`, `installment_number`), **`created_by`** (member id) and `created_by_name`, `created_at`, **`payable_created_by`** (member id, null unless `user`), `payable_created_by_kind`, `payable_created_by_name` (null unless `user`), `payable_created_at`, `reversed: { by_name, at, reason } | null`.
- `GET /offsets/export.csv` (`finance_offset_list_export`, same permission and parameters, no paging): every cell through the export's guarded cell type (formula-injection safe; a test like `export/tests/values.rs:752`); read in keyset pages and streamed, capped at the module's CSV row cap with a final "truncado" line when reached; the module's CSV format (`;`, UTF-8 BOM).
- Only member ids and names answered; a title the caller can't read is never listed. The ids let the screen draw "Mesma pessoa" when `created_by = payable_created_by`.
- **Member source for the two pickers** (`created_by`, `payable_created_by`), for a caller without `member:read`: `GET /offsets/encontro-authors` (`finance_offset_encontro_author_list`, `full_read`), same permission as the list (owner or (`settlement:read` and `title:read`); `settlement:read` alone → 403). **Built on the same query as `finance_offset_list`** (SEC-L1): company scoping on offsets and titles and the title-readability exclusion; from those rows, the distinct ids of who recorded the encontro and who created the payable (kind `user`), then names in one call to `party`'s member directory; **an id whose name the directory no longer resolves is left out**. Each item `id` and `name` only, ordered by name. So it reveals nothing the list doesn't already show.

## D5. Period close (Q-4, Q-18, AC-6, AC-17)

- Only the **company's month close** applies. Governing date: the offset's `settled_on` (ADR 0045 D1).
- **Create and reversal** add `PeriodTouch { company_id, month: settled_on's month, account_id: None }`; the unit of work takes the shared key first and refuses with `period_closed` (`scope = month`, `month`), ADR 0045's text. Pre-check `check_month` for the early message. A reversal refused for a closed month is allowed again after "Reabrir mês" (user, Q-2).
- **Backstop (one trigger for every non-barter purpose, DBA-L3).** Agreed with ADR 0045's S2-A4: a single `finance.guard_offset_period()` on `finance.offsets` `BEFORE INSERT OR UPDATE OF deleted_at … WHEN (NEW.purpose <> 'barter')` takes the same shared key and raises `SC001` (`month:<yyyy-mm>`) when a live `month_closes` row exists for the month of `NEW.settled_on`. It serves `encontro`, `not_charged` and every later purpose (the event-dated purposes, `reversal` and `ledger`, never land in a closed month by design: their writers move the date first). It does not fire on D9.1's reason replacement (no figure changes).
- **Who builds it.** If ADR 0045's S1 (`month_closes`, `PeriodTouch`) is on `main` when E2b/E3a start, they add the touch, and E3a's migration adds the trigger. Otherwise E2b/E3a call `check_month` as a no-op and ADR 0045's S2-A4 adds touch and trigger; until then only "today or earlier" applies. E3a's migration either comes after S1's `month_closes` migration or guards itself with `to_regclass('finance.month_closes') IS NOT NULL` (absent: it creates nothing).
- Writer catalog: `finance.offsets` (`encontro`) create, reverse and D9.1's anonymization go into `crates/finance/docs/period-close.md` with their rule and test.

## D6. Undo started outside `finance` (Q-16 (a))

### D6.1 The `finance` query

`finance::find_movements_with_live_encontro(pool, company_id, movement_ids: &[Uuid]) -> Result<Vec<Uuid>, RepositoryError>`: the movement ids, among those asked, whose operation has a title with a live `encontro` settlement. One query (`= ANY($2)`):
- operations: `sales.movement_id`, `withdrawals.movement_id`, `purchases.stock_movement_id` (new partial index, D9), and the input purchase's entry movements;
- titles: those whose `origin`/`origin_id` is that operation, a sale's `sale_allocation` titles (ADR 0037), a withdrawal's fee receivable;
- live: settlement `deleted_at IS NULL`, its offset `purpose = 'encontro'` and `deleted_at IS NULL`.
- Not included: freight (already makes a ticket linked) and brokerage titles (ADR 0037 R2's floor counts an encontro as settled).

### D6.2 The ports

```rust
// weighing::application::ports::encontro_directory, and the same trait in inventory
#[async_trait]
pub trait EncontroDirectory: Send + Sync {
    /// The movements, among `movement_ids`, whose finance operation has a title with a live encontro de contas.
    async fn with_live_encontro(&self, company_id: Uuid, movement_ids: &[Uuid]) -> Result<Vec<Uuid>, UseCaseError>;
}
```

`app` has one adapter `FinanceEncontroDirectory` implementing both. Fakes in each module's `ports/fakes/`.

### D6.3 Where it is called (AC-20a, AC-20b)

- **`weighing`**, just before writing the reversal request, with `ticket.stock().movement_id()`; a hit → **422 `operation_has_encontro`** "Estorne o encontro de contas antes.", ticket and stock unchanged, no event:
  - `RevertTicketUseCase` (direct revert, and the first step of a correction);
  - **`RevertScaleRemovalUseCase`** (`POST /tickets/{id}/scale-removal/revert`, the review's "Estornar do estoque", which publishes `TicketStockReversalRequested` itself) (CR-H1);
  - **`DecideScaleChangeUseCase` with Apply** (the review's "Aplicar alteração", which also publishes `TicketStockReversalRequested` itself), a separate guarded path (E6-W build).
  `TicketSources` (or each use case's constructor) gains the port.
- **The scale's automatic reversal** (built: `resolve_scale_removals`, `resolve_scale_changes`): both resolvers get the same port and count "an operation whose title has a live encontro" as **linked**: nothing reversed, the ticket goes to review (AC-20b). Tests in EC-10.
  - **A port error is a per-ticket failure** (as every other resolver error): the ticket is logged as an error, nothing is written for it, its removal episode or change stays open and is retried on the next run; the run's other tickets go ahead. It never reverses.
  - **The link kind `encontro`.** A live encontro adds one ticket link of kind **`encontro`** (`TicketLinkKind::Encontro`, `TicketLinkKindData` value `encontro`), with `record_id` and `reference` **null** (the port answers movement ids only); the ticket goes to review with reason `linked`. The value is additive in the review answer's link kinds (`openapi.json` through E-I). The review screen needs its label: **"Encontro de contas"** (proposed, for the designer and the PO).
- **`inventory`**: the manual reversal (`POST /movements/{id}/reverse`) of a `Purchase`/`Sale` transfer, an input purchase's entries (all at once), or a manual `Exit` from a producer's balance, after the harvest-closing check, just before the write: same 422.
- **Race accepted** (as ADR 0032 D8): the read is outside the writer's transaction; AC-20c below.

### D6.4 The race fallback and its review list (AC-20c)

- `finance`'s `apply` keeps today's rule: operation `Reverted`, title and live encontro unchanged.
- **A derived read, no table:** `GET /offsets/encontro-reviews` (`finance_offset_encontro_review_list`, `full_read`; owner or (`settlement:read` and `title:read`)): the operations in status `Reverted` whose title still has a live encontro, with the operation, the title, the encontro and the text "Operação desfeita no estoque com encontro de contas ativo: confira o encontro." (proposed). The query **starts from the company's live encontros** (`offsets_encontro_company_idx`, then their settlements and titles) and joins out to the operations. An item leaves when its encontro is reversed. Being derived, it also lists cases that are not races (see the note for the PO, CR-L6). Each item answers `checked: null` until E3d exists.
- **"Conferido" (Q-20 (encontro) = yes, user 2026-12-15 night): slice E3d.**
  - **Storage:** one insert-only table `finance.encontro_review_checks` (`id`, `company_id`, `offset_id`, `operation_kind`, `operation_id`, `checked_by`, `checked_at`), every column `NOT NULL`, `CHECK (operation_kind IN ('purchase','sale','withdrawal','input_purchase'))`, unique `(company_id, offset_id, operation_id)`, composite FK `(offset_id, company_id)` → `finance.offsets (id, company_id)`.
  - **The FK needs `offsets_id_company_key`** = `UNIQUE (id, company_id)` on `finance.offsets`, added guarded by content like `20261110140000_add_accounts_id_company_key` (the `DO` proof, then the constraint). A unique index over existing rows: **approved by the user, Q-24 (encontro), 2026-12-15 night** (it can't fail: `id` is already the primary key); the E3d task states the approval. One owner for it, shared with ADR 0047's ledger FK and #140 N1d's `commission_reversals` FK: whichever slice lands first adds it; the others check it exists by content and add nothing. E3d's down drops the table and **leaves the unique key in place** (other FKs use it).
  - **One guard function** `finance.guard_encontro_review_checks()`: `UPDATE` refused; `DELETE` only under `purge_authorized(OLD.company_id)`; `BEFORE TRUNCATE` refused. In `PURGE_ORDER` the table is deleted **before** `finance.offsets` (test). The down refuses while any row exists.
  - **Route** `POST /offsets/encontro-reviews/checks { offset_id, operation_kind, operation_id }` (`finance_offset_encontro_review_check`, `closed` for the assistant), `require_user`; **no `version`**: the unique index serializes, and a unique violation maps to 409 `conflict`. The triple must match one item of the **active company's** derived list now; an unknown id and another company's id get the same **404 `not_found`** (both tested); an item that was in the list and no longer is (its encontro reversed) gets 422 `encontro_review_not_pending` ("Esta operação não está mais para conferir.", proposed).
  - **Who: owner only** (Q-23 (encontro), user 2026-12-15 night; consistent with Q-2's owner-only reversal): `require_user`, then `require_owner` before the body is read. A member with `settlement:create` and `title:read` who is not an owner, the encontro's own author included, gets 403 (test).
  - **Audit** `finance.offset.encontro_review_check` (operation, offset, who; no text). The list gains `checked: { by_name, at } | null` per item and the filter `status=pending|checked|all` (default `pending`). A check is never undone. No migration and no route exist unless (b) is chosen for Q-20.

## D7. Fit with #128 (sócio current account, ADR 0047)

### D7.1 Sócio titles are refused (Q-17)

D2.2 step 8; the candidates (D10.1) leave them out. An encontro recorded before the partner became a sócio stays and is reversed by D3 (the check is on create only). `ledger` offsets keep `offset_is_shareholder_ledger` on the reverse route. ADR 0047 D4.5's `settled_elsewhere` can only meet a pre-sócio encontro: no change.

### D7.2 A bill "por conta do sócio" settled by an encontro (ADR 0047 D3.2/D3.3)

Such a bill's payee is a third party, so it may enter an encontro with that third party. ADR 0047 D3.2 already decides the effect:
- **Create:** in the same commit, when the payable has a live `shareholder_bill_links` row with `charge = true`, one `on_behalf_payment` ledger debit of `amount`, `occurred_on = settled_on`, `settlement_id` = the payable side's settlement. Permission: `settlement:create`.
- **Reversal:** in the same commit, the entry's `reversal` dated today (ADR 0047 D3.3), so today's month key too (D2.3). ADR 0047 D3.3 also requires `shareholder_account:post`; the encontro's reversal is owner-only, and an owner has it, so no extra check is reachable.
- **Who builds it:** whichever of #126 (E2b/E3a) and #128 S2 lands second adds the hook, through S2's `ShareholderBillLedger::on_settlement_registered` / `on_settlement_reversed`.

### D7.3 Nothing else

Ledger `title_settlement` and the encontro never meet on the same title. S0's position reads open titles: no double count.

## D8. Fit with #131 (between the Fazenda and the Cerealista)

- **One mechanism.** #131's "encontro entre companhias" (AC-7) is ADR 0042 D5's pair: two same-company offsets of `purpose = 'intercompany_offset'`, each built with `Encontro` (D2.1), tied by one `finance.intercompany_settlements` row of `kind = 'offset'` (table and value from #140's N2a).
- **What #126 leaves ready:** `Encontro`, the reason rules, the date floor, the purpose branches of labels/export/reports, D3.4's origin text (the pair's: "Estorne o encontro entre companhias antes.", proposed), D3.4's purge refusal, the write-once and shape triggers (their `WHEN` extends to `intercompany_offset` in #131's migration), the author columns (unused by the pair: its gate is "owner of both").
- **What stays #131's:** `intercompany_offset` in `offsets_purpose_check` by content (the guard already knows it); the pair use case and lock order (ADR 0042 D5.4, #140 A11.4); both companies' month keys (ADR 0045 D7.5); no report change; whether D9.1's anonymization applies to the pair (the pair has no partner, so nothing to do). It waits for #131 Q-1 and Q-6 and for N2a/N2b.
- The single-company encontro refuses inter-company titles (D2.2 step 6): ADR 0042 D5.6's matrix keeps #78 AC-33 closed.
- **#71's customer credit (ADR 0024, kind `credit`, decided 2026-11-10, on no branch):** the evaluation the user asked for. Every compensation of **two existing obligations** without money is an `offset` row with a purpose; a customer credit is **money already received** with no title to settle yet, applied later to a receivable, so it stays ADR 0024's settlement kind `credit`. Nothing to build now. Note for ADR 0024's author: a credit represented as a payable to the customer ("Crédito do cliente") settled by an encontro would remove the `credit` kind; to weigh when #71 S5 is designed.

## D9. Data model and migrations (additive only)

Versions assigned at build time, after every `finance` migration on `main` and open branches (ADR 0025 Delta 11 rule 1); each starts with `SET LOCAL lock_timeout = '5s'`; each down refuses while a row it would lose exists.

**The shared guard function (DBA-M3).** `finance.assert_offsets_checks_known()` is N1a's and raises on any CHECK it does not know. **Preferred (assumed by this ADR; the Maestro routes it to the N1a lane, which is not on `main` yet):** N1a's function already knows `offsets_encontro_reason_check` (name and text) and the purpose `ledger`, so E2a only adds the CHECK. **Fallback** if N1a merges first without them: ADR 0047 Revision 2 F1's pattern (E2a's migration replaces the function by content: compares its full current body with N1a's text, raises on anything else, and installs N1a's body plus the two items; its down restores N1a's body by content).

**The company-purge authorization (DBA-M1, SEC-F5).** `finance.purging_company`, `authorize_purge` and the `BEFORE TRUNCATE` guard are built nowhere. **E2a builds them if they are still absent** (one shared function for every guard of `finance`, so ADR 0042 D9.R's `guard_reversal` and ADR 0045 R2.4 use the same one later): If they are still absent when E2a starts, they are **their own half-day slice, E2a0** (CR-N3). Signatures, fixed now and aligned with ADR 0042 D9.R and ADR 0045 R2.4 (DBA-L3):
  - `finance.authorize_purge(p_company_id uuid) RETURNS void LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp`: `PERFORM set_config('finance.purging_company', p_company_id::text || ':' || txid_current()::text, true)` (transaction-local); called as the **first statement of `finance`'s `PURGE_ORDER`**;
  - `finance.purge_authorized(p_company_id uuid) RETURNS boolean LANGUAGE sql STABLE SET search_path = pg_catalog, pg_temp`: `coalesce(current_setting('finance.purging_company', true), '') = p_company_id::text || ':' || txid_current()::text`;
  - `REVOKE EXECUTE … FROM PUBLIC` on `authorize_purge` and `purge_authorized`, then `GRANT EXECUTE … TO current_user` at migration time (DBA-L2 of the ADR 0046 review): no role name, which may not exist in sqlx test databases or in development;
  - a grep test proves no other file sets `finance.purging_company` or calls `authorize_purge` outside the purge repositories.
  - **Whichever lane lands second** (E2a0, ADR 0042 D9.R's builder, ADR 0045 R2.4's): `to_regprocedure('finance.authorize_purge(uuid)') IS NOT NULL` → compare `pg_get_functiondef` with the text above and raise on any difference; absent → create it.

| Slice | Migration | Content | Existing rows |
|---|---|---|---|
| E1 | `<v>_add_titles_created_by` | `created_by_kind`, `created_by` (catalog only); the two CHECKs of D4.1 `NOT VALID`; `guard_title_author` trigger | no change. Down: refuses while any title has `created_by_kind` set |
| E1 | `<v>_validate_titles_created_by` | `VALIDATE` both | proof only |
| E2a0 | `<v>_add_purge_authorization` (only if absent) | `authorize_purge`, `purge_authorized`; `BEFORE TRUNCATE` on `finance.offsets` and `finance.settlements`, always refused | none |
| E2a | `<v>_add_offsets_encontro_rules` | (1) `offsets_encontro_reason_check CHECK (purpose <> 'encontro' OR (reason !~ <N1a's invisible class> AND (reversal_reason IS NULL OR reversal_reason !~ <class>) AND length(<N1a's trim>(reason)) >= 1 AND (reversal_reason IS NULL OR length(<trim>(reversal_reason)) >= 10)))` `NOT VALID` (create reason ≥ 1, reversal reason ≥ 10: the user's Q-2); (2) **write-once** `finance.guard_encontro_offset()` on `offsets` `BEFORE UPDATE OR DELETE … WHEN (OLD.purpose = 'encontro' OR NEW.purpose = 'encontro')` (for `DELETE`, `OLD` only): a `purpose` change is refused; `UPDATE` must satisfy `to_jsonb(NEW) - '{deleted_at,reversed_by,reversal_reason}' = to_jsonb(OLD) - '{…}'`, with the three going from all NULL to all set in one statement, **or** D9.1's anonymization branch (built here, in E2a, inert until E8's authorization function sets the value: DBA-L3's suggestion, so E8 replaces no trigger function); `DELETE` only when `purge_authorized(OLD.company_id)`; (3) the same on `settlements` `BEFORE UPDATE OR DELETE … WHEN (OLD.offset_id IS NOT NULL)`: the function looks up the offset, returns at once for other purposes **and when the offset row no longer exists** (purge order), allows only `deleted_at` NULL → set; (4) **deferred shape trigger on settlements** `finance.check_encontro_shape()` `AFTER INSERT OR UPDATE ON finance.settlements DEFERRABLE INITIALLY DEFERRED … WHEN (NEW.offset_id IS NOT NULL)`; (5) **deferred shape trigger on offsets** (DBA-M2 (a)) `AFTER INSERT OR UPDATE ON finance.offsets DEFERRABLE INITIALLY DEFERRED … WHEN (NEW.purpose = 'encontro')`. (4) and (5) call one check: exactly two settlements, one on a payable installment, one on a receivable installment, each `company_id` = the offset's, each `amount` and `settled_on` = the offset's, and `deleted_at` agreeing: all three NULL, or all three set | none: the CHECK names a purpose no row has; triggers fire only on `encontro` rows. Down: refuses while any `encontro` row exists |
| E2a | `<v>_validate_offsets_encontro_rules` | `DO` proof (`count(*) WHERE (<expr>) IS NOT TRUE` = 0), then `VALIDATE` | proof only |
| E2a | `<v>_add_offsets_encontro_company_idx` (DBA-M4) | `CREATE INDEX offsets_encontro_company_idx ON finance.offsets (company_id, settled_on DESC, created_at DESC, id) WHERE purpose = 'encontro'` (table small: in a transaction; `CONCURRENTLY` in its own `-- no-transaction` migration if the DBA's production count says otherwise) | none |
| E3c | `<v>_add_purchases_stock_movement_idx` (DBA-M4) | `CREATE INDEX CONCURRENTLY IF NOT EXISTS purchases_stock_movement_idx ON finance.purchases (company_id, stock_movement_id) WHERE stock_movement_id IS NOT NULL`, own `-- no-transaction` migration, one statement | none |
| E3a (or ADR 0045 S2-A4) | `<v>_add_offsets_period_guard` | D5's single backstop (after `month_closes` exists, or guarded by `to_regclass`) | none |
| E5 | `<v>_widen_document_links_offset_contract` | `document_links_type_target_check` replaced **by content** (full text compared with `20261105130000`'s, else raise) by the same expression with `'contrato'` in the settlement branch, `NOT VALID`, validated in a second migration; `finance.guard_document_link_contract()` `BEFORE INSERT OR UPDATE OF doc_type, target, settlement_id ON finance.document_links WHEN (NEW.target = 'settlement' AND NEW.doc_type = 'contrato')` (DBA-M2 (f)): the settlement must be of kind `offset` (**any purpose**, CR-M6: the spec's Q-9 says "on an offset's settlement"), else raise `SC002` | widening. Down: refuses while **any** `contrato` link on a settlement exists, live or unlinked (DBA-L6), then restores the original text by content |
| E8 | `<v>_add_encontro_partner_anonymization` | D9.1: `finance.authorize_partner_anonymization(p_company_id uuid, p_partner_id uuid) RETURNS void LANGUAGE plpgsql SET search_path = pg_catalog, pg_temp` (`PERFORM set_config('finance.anonymizing_partner', p_company_id::text || ':' || p_partner_id::text || ':' || txid_current()::text, true)`); `REVOKE EXECUTE … FROM PUBLIC`, `GRANT EXECUTE … TO current_user` at migration time (no role name; DBA-L2 of the ADR 0046 review). The guard's branch is already in E2a's function; if E2a shipped without it, E8 checks `to_regprocedure('finance.guard_encontro_offset()')`, compares `pg_get_functiondef` with E2a's text, and replaces it by content | none |

- **No new purpose value**, no change to `settlements_kind_check`, no new table (D6.4 is a read).
- **Q-A untouched**; no migration here narrows an existing row, so **no user approval is needed** (the DBA confirmed the classification in round 1).
- **Purge:** the company purge calls `authorize_purge` first and passes every guard; tests: a company purge with live **and** reversed encontros succeeds; a session-level `SET finance.purging_company`, or a value set by another transaction, opens nothing (EC-8). The single-title purge: D3.4.
- **For `backend/docs/production-data.md` (DBA-M2 (e); E2a adds the line):** a future backfill or data fix touching `finance.offsets`/`finance.settlements` rows of a guarded purpose meets the write-once guards; it must go through a use case (a reversal), never an `UPDATE`.
- **Rollback facts (DBA-L7):** E1 does not need N1a. Rolling back the binary after E1 is safe: new titles written by the old binary get NULL authors, which the rule reads as "unknown", the stricter answer. After E2a/E2b, an old binary's `DELETE /settlements/{id}` on an encontro settlement fails with a 500 (the write-once trigger refuses), never corrupts. Forward-fix only after the first encontro (an old binary can't decode the purpose: N1a's rule).

### D9.1 A partner's data-deletion request (user Q-3 (encontro) (b), 2026-12-15; SEC-F1 (b))

- **What:** when `party` publishes `PartnerPurged` for a partner of company C, `finance` keeps every encontro row, its amounts, dates and who created and reversed it (legal retention), and **replaces `reason` and, when set, `reversal_reason`** of the `encontro` offsets of company C whose titles carry that partner with the fixed text **"Removido a pedido do titular"** (28 characters: passes `offsets_encontro_reason_check`'s minimums, 1 for `reason` and 10 for `reversal_reason`, and the 200 maximum; a test asserts it). Titles, their descriptions and the other purposes keep the 2026-11-27 rule (Context 11), **except the "Não cobrar" purposes**: the user answered Q-4 (não cobrar) yes (2026-12-15 night), so the reasons of `not_charged` and `creditor_forgave` offsets get the same treatment, through this same mechanism, by **#140 slice N1e** (D9.2). `intercompany_not_charged` has no partner and is untouched.
- **Subscriber:** `AnonymizeEncontroReasonsOnPartnerPurged` (`finance`, through the inbox, idempotent: a redelivery finds the text already replaced and changes nothing). Idempotency rests on the inbox's deduplication (SEC-R3); the `UPDATE` also skips rows already done. In one transaction:
  1. `SELECT finance.authorize_partner_anonymization($company_id, $partner_id)`, the **only** function that sets `finance.anonymizing_partner` = `<company_id>:<partner_id>:<txid>` (transaction-local; SEC-R1);
  2. the target offsets, found **ignoring `deleted_at`** on settlements and titles (a reversed encontro and a removed title are included; SEC-R4) and filtering titles **and** offsets by `company_id = $1`, are locked `SELECT … FOR UPDATE` in id order (SEC-R2), then one `UPDATE finance.offsets SET reason = 'Removido a pedido do titular', reversal_reason = CASE WHEN reversal_reason IS NULL THEN NULL ELSE 'Removido a pedido do titular' END WHERE company_id = $1 AND purpose = 'encontro' AND id = ANY($locked) AND (reason <> 'Removido a pedido do titular' OR (reversal_reason IS NOT NULL AND reversal_reason <> 'Removido a pedido do titular'))` (rows already done are skipped; DBA-L2);
  3. one audit record **`finance.partner_purged`** (the action name of `gateways-and-audit.md` for a module's purge of a partner's data; SEC-R3): company, the partner as subject, **counts only** (offsets changed), no text.
- **The guard's branch (E8):** `guard_encontro_offset()` allows an `UPDATE` that changes **only** `reason` and `reversal_reason` when **all** hold: `current_setting('finance.anonymizing_partner', true)` equals `OLD.company_id || ':' || <partner_id> || ':' || txid_current()` for a partner that **one of this row's settlements' titles carries** (looked up in the trigger, ignoring `deleted_at`, titles filtered by `OLD.company_id`; SEC-R1, SEC-R4); the new `reason` is exactly the fixed text; the new `reversal_reason` is NULL when the old was NULL, else exactly the fixed text; every other column unchanged (`to_jsonb` comparison). Anything else raises. A session-level `SET`, a value from another transaction, or another partner's id opens nothing.
- **No figure changes**, so D5's period trigger (on `deleted_at`) does not fire and closed months are no obstacle; the writer catalog records it as "not a governed write: text only".
- **Grep test:** only E8's migration, E2a's guard and N1e's guard (D9.2) mention `finance.anonymizing_partner`, and **only the subscriber's repository calls `authorize_partner_anonymization`** (SEC-R1).
- Wiring the subscriber is E-I's (`app`'s inbox registration), and `crates/finance/docs/integration.md` gains the line under `PartnerPurged` (the PO's or E8's doc change).


### D9.2 "Não cobrar" reasons on a partner's purge (user Q-4 (não cobrar), 2026-12-15 night): #140 slice N1e

- **What:** the same treatment as D9.1 for the `not_charged` and `creditor_forgave` offsets of company C whose title carries the purged partner: `reason` and a set `reversal_reason` become "Removido a pedido do titular" (passes `offsets_not_charged_reason_check`'s minimum of 10 after trim and its maximum of 200); amounts, dates and who acted are kept.
- **Same mechanism, nothing new:** E8's `authorize_partner_anonymization` and bypass value, the same subscriber (its `UPDATE` widens to `purpose IN ('encontro','not_charged','creditor_forgave')`, the skip-done clause and the `FOR UPDATE` lock kept), the same audit record `finance.partner_purged` (counts per purpose), the same grep tests.
- **Guard for the two purposes:** #140's rows have no write-once guard today. N1e adds one with the encontro's rules minus the shape: `finance.guard_not_charged_offset()` on `finance.offsets` `BEFORE UPDATE OR DELETE … WHEN (OLD.purpose IN ('not_charged','creditor_forgave') OR NEW.purpose IN ('not_charged','creditor_forgave'))`: no purpose change; an `UPDATE` sets the three reversal marks together once (what #140 A2.4's reverse already does), **or** D9.1's anonymization branch (one title per offset: the partner looked up through its settlements, ignoring `deleted_at`, titles filtered by `OLD.company_id`); `DELETE` only under `purge_authorized`. The settlements side: `deleted_at` NULL → set only.
- **Owner and order:** **N1e belongs to the #140 lane** (`Owns: finance`, ½ day) and runs **right after ADR 0048 E8** on the finance lane (it needs E8's function and subscriber; it is not part of E8, so #140's rows change only under #140's slice). Tests (#140 NC-20): replacement of both purposes, reversed rows included, a NULL `reversal_reason` kept NULL; other partner, other company, `intercompany_not_charged` untouched; every refusal of EC-23's guard list for the two purposes; N1b1's reverse still works under the new guard; a second run changes nothing.

## D10. Reads, screens' contract, reports, export, documents

### D10.1 Candidates

`GET /titles/{id}/encontro-candidates` (`finance_offset_encontro_candidates`, `full_read`): owner or (`settlement:create` and `title:read`). The partner's open installments **of the other kind** (same company, not removed, open > 0), excluding every refusal of D2.2, each with `title_id`, `kind`, `description`, `origin`, `installment_number`, `issued_on`, `due_on`, `open_amount`, `version`, `requires_owner` (D4.2 for this caller; the server still decides), and **`owner_reason`** (`own` | `unknown` | `integration` | null; null exactly when `requires_owner` is false) so the row shows the right one of D4.2's three texts before the attempt. `integration` is a real value: the user kept D-A8 (Q-21 (encontro), 2026-12-15 night). `issued_on` is computed with the same helper as D2.2 step 4 (`not_charged::issued_on`, the Brasília date of `created_at`) and lets the dialog show the earliest allowed date. The title itself not eligible (its partner purged included, D2.2 step 7a): 422 with its D2.2 code; the title read's `can_encontro` hides the button.

### D10.2 Title and settlement answers (AC-14)

- Each settlement answers `kind` and `offset: { id, purpose, contract_id, sale_id, reason, counterpart: { title_id, kind, description, installment_number } | null, reversed: { by_name, at, reason } | null } | null`. `purpose` is an **open string** in the contract (CR-L2): today `barter`, `encontro`, `not_charged`, `creditor_forgave`, `intercompany_not_charged`, later `intercompany_offset`, `ledger`, `reversal`, `transaction_link`; clients show an unknown value as "Compensação".
- The title read gains `can_encontro` (the caller may record one from this title now), `can_reverse_encontro` (the caller is an owner) and `issued_on` (the `not_charged::issued_on` helper of D2.2 step 4).
- **Reversed encontros stay listed.** `settlements[]` of the title read includes the settlements of **offsets** (every non-barter purpose) whether live or reversed, each with `deleted_at`/`offset.reversed`, so a reversed encontro shows who, when and why; reversed **payments** stay out, as today. Every total of the answer (`open_amount`, `settled_amount`, the installments' `settled`) keeps counting live settlements only; a test proves a reversed encontro adds nothing to them.
- **`offset.partner_purged`** (boolean, on an `encontro` offset): the title's partner is purged, so the reversal dialog warns that the typed reason won't be kept (D3.1). Computed by `PartnerDirectory::exists(company_id, partner_id)` (company-scoped), **only on the single-title read (`GET /titles/{id}`) and only when the title has an encontro settlement** (DBA I-1); never on lists. False for other purposes.
- **The row menu** of the titles list reads `GET /titles/{id}` before showing "Encontro de contas" (CR-L1); list rows carry no `can_encontro`.
- **For E-FE (CR-L5):** screen code that sums `settlements[]` skips rows with `deleted_at` set (reversed offset settlements are listed for history only).
- The agreement is read by target as `document-attachments.md` does today (the documents of a settlement); no document id is added to the offset.
- Screen line (Q-10): "Encontro de contas · Compensado com a conta a receber "{descrição}", parcela {n}" (or "a conta a pagar"), link to the counterpart, "Motivo: {motivo}"; no account. Barter keeps "Compensado na troca".
- **Who sees the reason** (#140 A12.3): whoever can read the title. Never in logs or traces.

### D10.3 Reports (AC-13, Q-7, Q-8)

- **Category report:** `done` includes `encontro`; new **`encontro_done`** per category and in totals (part of `done`; "Pago por encontro de contas" / "Recebido por encontro de contas").
- **Expense report:** `paid` includes it on `settled_on`, under the partner in suppliers; new **`encontro_paid`**; `offset_paid` becomes `purpose = 'barter'` only. Comparisons alike.
- **Receiving capacity:** "Caixa" unchanged; open figures fall by construction (AC-11).
- **Contract barter figures:** barter only (AC-26). **ADR 0043 parts:** `received` counts a live encontro; a part with one can't end until it is reversed.

### D10.4 Export (AC-16)

- `baixas.csv`: type "Encontro de contas", the offset id, account empty.
- `compensacoes.csv` (appended columns): purpose label, `reason`, both sides, created by/at, "Conta a pagar lançada por" (name or "Autor desconhecido"/"Sistema"/"Integração"), "Conta a pagar lançada em", reversed by/at, `reversal_reason`. Barter rows: new columns empty. All cells through the guarded cell type. `data_export/docs/contents-and-format.md` updated by E-I.

### D10.5 The agreement document (Q-9, AC-15)

ADR 0016's documents, unchanged limits (10 per target; PDF 20 MB, photo 10 MB): `doc_type = 'contrato'`, linked to **both** settlements of the encontro in one request. **Accepted on any offset's settlement** (CR-M6, the spec): the check goes where `usecases/document/create.rs` already reads `target.settlement_offset` (N1b1: it refuses a payment proof there): a `contrato` on a settlement whose `settlement_offset` is false gets `goes_on`'s **existing refusal** (no new code, no new field on `TargetKind`); D9's trigger is the backstop. Comprovante and recibo stay refused on an offset (`offset_has_no_payment`); an offset never counts in "com/sem comprovante". **Retention:** as every retained type, the legal period **after the document's last link** (`DocType::is_retained`). The screens' Documentos section (`document-attachments.md`) offers "Contrato" on an encontro's settlement for "Anexar acordo" later: a frontend change; the API already accepts it (R4 item 4).

### D10.6 Audit (AC-21)

`finance.offset.create` (encontro) and `finance.offset.reverse`: the row, both settlements and titles (ids, descriptions, installments), amount, `settled_on`, `reason`, the payable's `created_by_kind`/`created_by`/`created_at`; on reverse, `before`/`after`, `reversal_reason`, who. `subject_ids` = the partner. `personal_fields`: `/reason`, `/reversal_reason`, `/titles/*/description`, `/partner_name`; `read_permission = title:read`. Reads write nothing; a 403 of D4.2 or D3.1 is audited as every 403. With D7.2, the ledger entry rides in the same record. D9.1 writes `finance.partner_purged` (counts only).

## D11. Assistant (AC-23)

- Classes (`backend/assistant-operations.txt`, E-I): `finance_offset_encontro_candidates`, `finance_offset_list`, `finance_offset_encontro_review_list` `full_read`; **`finance_offset_list_export` `closed`** (SEC-F7); `finance_offset_register` `closed` until E7; **`finance_offset_reverse` stays `closed` for every purpose** (the reversal is owner-only on the screen, as "Não cobrar": the user's Q-2).
- **E7:** `finance_offset_register` becomes `write_s` with an enricher (partner, both titles and installments, amount, date, reason, what stays open, "O saldo das contas não muda."), the D4.2 check at preview and apply. Nothing else opens. AC-23's "a reversal's preview" is withdrawn by the user's Q-2 (Notes for the PO).

## D12. Errors (new or reused)

| Code | Status | pt-BR | When |
|---|---|---|---|
| `forbidden` | 403 | — or D4.2's three texts (`ForbiddenBecause`, `permission: "owner"`) | integration key / `System`; no permission; the owner rule; a reverse by a non-owner |
| `invalid` | 422 | the spec's texts and D2.2 step 4's | body, date floor, reasons, `title_id` |
| `not_found` | 404 | — | title, installment, offset of another company or removed; second reverse |
| `encontro_title_kinds` | 422 | Escolha uma conta a pagar e uma conta a receber. | D2.2 5 |
| `encontro_title_excluded` | 422 | Esta conta não pode entrar em um encontro de contas. | D2.2 6 |
| `offset_title_intercompany` | 422 | As duas contas precisam ser do mesmo parceiro. | D2.2 6 |
| `encontro_partner_mismatch` | 422 | As duas contas precisam ser do mesmo parceiro. | D2.2 7 |
| `encontro_partner_purged` | 422 | Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele. (proposed) | D2.2 7a, candidates |
| `encontro_shareholder` | 422 | Encontro de contas de sócio é feito na conta corrente do sócio. | D2.2 8 |
| `settlement_exceeds_installment` | 422 | O valor passa do que falta pagar desta parcela. | D2.2 12, `field` names the side |
| `conflict` | 409 | — | version |
| `period_closed` | 422 | ADR 0045's | D5 |
| `offset_reason_required` | 422 | by purpose (D3.3, proposed) | `DELETE /settlements/{id}` |
| `settlement_is_offset` | 422 | Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la. | D3.3 |
| `title_has_settlements` (or the path's code) | 422 | Estorne o encontro de contas antes. | D3.4 |
| `title_has_offset_history` | 422 | Esta conta tem compensações no histórico e não pode ser excluída definitivamente. (proposed) | D3.4 single-title purge |
| `operation_has_encontro` | 422 | Estorne o encontro de contas antes. | D6.3 (`weighing`, `inventory`) |

## D13. Invariants (each a test)

| Id | Statement |
|---|---|
| EC-1 | A create writes one `encontro` row and two settlements (one payable, one receivable installment), same amount and date, no transaction; each open amount falls by exactly `amount` (AC-1). |
| EC-2 | No account balance, statement, transaction, receipt indicator, barter figure or "Caixa" changes on create or reverse (AC-11, AC-26). |
| EC-3 | Every refusal of D2.2, in order, writes nothing (no offset, settlement, audit other than a 403's). **Date floor:** `settled_on` the day before the newer title's issue date → `invalid`; equal → created. |
| EC-4 | Concurrency: two encontros, or an encontro and a payment, on the last open amount, many runs: one 409 or 422; `settled ≤ amount` (AC-10). A title's partner changed, or the title removed, between the unlocked checks and the lock → 409. |
| EC-5 | Owner rule (403 `forbidden`, the right text): own payable after / tie / before; another member's; unknown author after / before; **`integration` after (refused) / before (passes)**; `system`; a generated payable of an operation the caller registered after the receivable; owner always passes; assistant preview and apply; integration key caller 403. |
| EC-6 | Author columns: each title-creating use case and subscriber sets the right kind; **multi-hop event chains from a member's request end in `user`**; the architecture test fails when a constructor or subscriber drops the actor; no update path changes the columns or `created_at` (trigger); the migration leaves existing titles NULL. |
| EC-7 | Reverse: both settlements and the row marked together, nothing deleted, both installments reopen together; **a member with `settlement:delete` who is not an owner gets 403 with the body unread**; owner with a reason under 10 characters (after trim) → `invalid`, also refused by the CHECK on a direct write; second reverse 404; another company's offset id 404; stale acting version 409; integration key 403; the answer is the acting title; `DELETE`/`PATCH` refused (AC-17 as changed, AC-18). |
| EC-8 | Write-once and shape: any `UPDATE` of an encontro row or settlement other than setting the reversal marks together once (or D9.1's branch), a purpose change, a half-reversed encontro (row reversed, one settlement live), a settlement of another `company_id`, a third settlement, all raise; `DELETE` outside the company purge raises; `TRUNCATE` raises; a company purge with live and reversed encontros succeeds; a session-level `SET` or another transaction's value opens nothing. |
| EC-9 | Every origin path of D3.4 with a live encontro: refused with "Estorne o encontro de contas antes.", nothing written; after the reversal, the path works. **Single-title purge of a title whose encontro is reversed (and of one with a reversed `not_charged`): 422 `title_has_offset_history`, nothing deleted.** |
| EC-10 | `weighing` `RevertTicketUseCase` (direct, correction), **`RevertScaleRemovalUseCase`** (`POST /tickets/{id}/scale-removal/revert`) and **`DecideScaleChangeUseCase` (Apply)**; the resolvers `resolve_scale_removals` and `resolve_scale_changes` treat a live encontro as linked (review, no reversal); and `inventory`'s manual reversal (purchase, sale, input purchase entries, manual exit), with a live encontro: 422 `operation_has_encontro`, nothing written, no event; without one, unchanged (fakes, plus an `app` adapter test over Postgres). |
| EC-11 | Race: fallback (operation `Reverted`, title and encontro kept) and the item listed; it leaves after the reversal. |
| EC-12 | Sócio: create refused on either side; candidates leave him out; a pre-sócio encontro is reversible. |
| EC-13 | Period: create and reverse in a closed month refused, open accepted; a reverse refused in a closed month is accepted after "Reabrir mês"; a direct insert of a non-barter row dated in a closed month raises `SC001`; two month keys taken once each, ascending. |
| EC-14 | Reports: `done`/`encontro_done`, `paid`/`encontro_paid`, `offset_paid` barter only (AC-13, AC-26). |
| EC-15 | Documents: `contrato` on both settlements of an encontro accepted, and on a barter offset's settlement; on a payment's settlement refused (use case and trigger, also by an `UPDATE` of `doc_type`/`target`/`settlement_id`); comprovante/recibo on an offset refused; receipt indicators unchanged. |
| EC-16 | List, CSV and reviews: the five `payable_author` filters; **403 without `title:read` (with `settlement:read`) on the list, the CSV and the reviews**; a title the caller can't read never appears; every CSV cell through the guarded cell type (a formula-like reason exported inert); keyset streaming and the cap. |
| EC-17 | Audit: one record per create and reverse with the personal fields; the reason never in logs. |
| EC-18 | Migrations over a database with barter and `not_charged` rows: rows unchanged, CHECKs valid; the guard function raises on an unknown text; up and down in every order with N2a's and R2's widenings (#140 NC-15's test gains E2a's migrations). |
| EC-19 | D7.2 (in the slice that lands second): debit on create; reversal entry on reverse. |
| EC-20 | **AC-19 regression:** a title with a live encontro can't change installments, be removed or revalued (`title_has_settlements`), exactly as with a payment. |
| EC-21 | **AC-24 regression:** the whole flow on a `Farm` and on a `GrainMerchant` company. |
| EC-22 | `title_id` on the reverse route that is not one of the offset's titles, for an encontro and for a `not_charged` offset: 422 `invalid`, nothing written. |
| EC-23 | **Partner purge (D9.1):** a `PartnerPurged` for partner P replaces `reason` (and a set `reversal_reason`, keeping a NULL one NULL) of every encontro of P's titles in that company with "Removido a pedido do titular"; amounts, dates, `created_by`, `reversed_by`, `deleted_at` unchanged; encontros of another partner, of another company, and every other purpose untouched (the "Não cobrar" purposes until N1e, D9.2); **a reversed encontro and an encontro whose title was removed are replaced too**; a redelivery changes nothing (and a second run of the `UPDATE` touches no row); the fixed text passes the CHECK; the guard refuses: the same `UPDATE` without the setting, with a **session-level `SET` holding another txid** (SEC-I1), with another transaction's value, with another company's or another partner's id, with any other text, or changing any other column; the grep tests on the setting and on the function's callers; `authorize_partner_anonymization` not executable by `PUBLIC`; the audit record `finance.partner_purged` has counts and no text. **After the purge:** create and candidates refuse the partner (`encontro_partner_purged`); an owner's reversal of his encontro stores "Removido a pedido do titular" in `reversal_reason` and in the audit `after`, never the typed text (SEC-R2). |
| EC-24 | Title read: reversed offset settlements appear in `settlements[]` with `deleted_at` set, while `open_amount`, `settled_amount` and every installment's `settled` count only live settlements; reversed payments stay out. |
| EC-25 | `partner_purged` is true only for an encontro whose partner is purged; false for a live partner and for every other purpose; `PartnerDirectory::exists` is called only on the single-title read of a title with an encontro settlement. |
| EC-26 | Authors route: lists only the active company's encontro authors (another company's never appear), from the list's query (a title the caller can't read contributes no author), ids the directory no longer resolves left out, each item `id` and `name` only; `settlement:read` without `title:read` → 403. |
| EC-27 | Candidates: `owner_reason` is null exactly when `requires_owner` is false, and names the D4.2 case otherwise (`own`, `unknown`, `integration`; Q-21 (encontro)). |
| EC-28 | E3d: check → 201 and listed as checked; a second check → 409 (unique violation); an unknown id and another company's id → 404; an item whose encontro was reversed → 422 `encontro_review_not_pending`; owner only: a non-owner with `settlement:create` and `title:read`, the encontro's own author included → 403, nothing written; `UPDATE` and `TRUNCATE` refused, `DELETE` only under the company purge; `PURGE_ORDER` deletes it before offsets; the down refuses while rows exist and keeps `offsets_id_company_key`; audit without text. |

## D14. Slices (each ≤ 1 day), entry criteria, owners

`finance` has one owner at a time; code starts after this ADR is approved and after #123 is in production; #126 and #131 together right after #128 S0 (built). The Maestro sequences them with #140 N1, ADR 0047 and ADR 0045 on the finance lane. The user's questions are answered, so no slice waits for the user.

| # | Slice | Owner (`Owns:`) | Size | Depends on | Tier |
|---|---|---|---|---|---|
| E0-UX | dialog (candidates with issue and due dates, the earliest allowed date, the confirmation, the `requires_owner` warning, a hint in "Motivo" to write an earlier verbal agreement there and not to type personal data), the attachment step, the settlement line, the owner-only reversal dialog (reason ≥ 10), "Encontros por autor", where the review list goes | ux-ui-designer | ½ d | this ADR | fast |
| **E1** | D4.1: author columns and CHECKs (two migrations), `guard_title_author`, `TitleAuthor`, every insert, the architecture test; EC-6 | backend-dev `finance` | 1 d | finance free (**not** N1a) | top |
| **E2a0** | only if the purge authorization is still absent: D9's `authorize_purge`, `purge_authorized`, `TRUNCATE` guards, grants, grep test, the purge's first statement; EC-8's purge cases | backend-dev `finance` | ½ d | finance free | top |
| **E2a** | D9's E2a migrations: encontro reason CHECK, write-once guard (with D9.1's inert branch) and shape triggers, index, the `production-data.md` line; EC-8, EC-18 | backend-dev `finance` | 1 d | N1a on `main` (with the guard function knowing the encontro CHECK and `ledger`, or the fallback); the purge authorization on `main` (E2a0 or another lane) | top |
| **E2b** | D2 + D4.2: `Encontro`, `POST /offsets` (encontro), checks (date floor included), locks, audit, period touch (if ADR 0045 S1 is on `main`), D7.2 hook (if #128 S2 is on `main`); EC-1..EC-5, EC-12, EC-13 (create), EC-17, EC-21 | backend-dev `finance` | 1 d | E1, E2a, N1b1 on `main` | top |
| **E3a** | D3.1–D3.3: reverse for encontro (owner-only gate kept, `title_id`, reason 10..200, messages), refusals; period backstop migration (if S1 is on `main`); EC-7, EC-13 (reverse), EC-22 | backend-dev `finance` | 1 d | E2b | top |
| **E3b** | D3.4: origin texts on every path, the `title_has_offset_history` purge refusal; EC-9, EC-20 | backend-dev `finance` | 1 d | E3a; **N1b2 on `main`** (A11.2's predicate and origin guards are in the same files) | top |
| **E3c** | D6.1 query with its `CONCURRENTLY` index migration, D6.4 review read; EC-11 | backend-dev `finance` | 1 d | E3b | top |
| **E4a** | D10.1, D10.2: candidates with `requires_owner` and `owner_reason`; the title read (`can_encontro`, `can_reverse_encontro`, `issued_on`, `partner_purged`, reversed offset settlements); EC-24, EC-25, EC-27 | backend-dev `finance` | 1 d | E3c | top |
| **E4b** | D4.3: list with member ids, the authors route, filters, CSV; EC-16, EC-26 | backend-dev `finance` | 1 d | E4a | top |
| **E5** | D10.3–D10.5: reports, export, documents widening and trigger; EC-14, EC-15 | backend-dev `finance` | 1 d | E4b; **N1c on `main`** (same report code) | top |
| **E8** | D9.1: migration (authorization function, guard branch), subscriber, audit, grep test; EC-23 | backend-dev `finance` | ½–1 d | E2a (any time after it) | top |
| **E6-W** | D6.2/D6.3 in `weighing`: port, fake, checks in `RevertTicketUseCase`, `RevertScaleRemovalUseCase` and `DecideScaleChangeUseCase` (Apply), and the resolvers `resolve_scale_removals` / `resolve_scale_changes` treating a live encontro as linked; EC-10 | backend-dev `weighing` | ½ d | this ADR (**parallel**) | fast |
| **E6-I** | D6.2/D6.3 in `inventory`; EC-10 | backend-dev `inventory` | ½ d | this ADR (**parallel**) | fast |
| **E-I** | Integration: `app` adapter (+ Postgres test), the two ports' wiring (including the `encontros` argument of `weighing::router` and the new port argument of the resolvers `resolve_scale_removals` / `resolve_scale_changes` in `app`'s jobs; the link kind `encontro` (record_id and reference null) in the review answer's `openapi.json` and in the frontend's `schema.ts`, with its label "Encontro de contas" (proposed)), the `PartnerPurged` subscriber's inbox registration, any shared `party` change of D2.2 step 7a, `openapi.json`, `assistant-operations.txt` (D11), `data_export` docs; whole-area validation | backend-dev (Integration) | ½ d | E3c, E4a, E4b, E3d, E5, E8, E6-W, E6-I approved | fast |
| E-FE / E-FA | screens with MSW; then `schema.ts` and visibility | frontend-dev | 1 d + 2 h | E0-UX; E-I | fast |
| **E3d** | D6.4's "Conferido" (owner only): `offsets_id_company_key` (if absent; approved, Q-24), table, guard, purge order, route, audit, list field and filter; EC-28 | backend-dev `finance` | ½ d | E3c | top |
| **E7** | D11's register enricher | backend-dev `finance` + `mcp` | ½ d | E-I | top |
| (ADR 0045 S2-A4) | D5's touch and the single backstop, if S1 was not on `main` at E2b/E3a | ADR 0045's lane | — | #126 merged | top |
| (#128 S2) | D7.2, if #126 landed first | ADR 0047's lane | — | — | top |
| (#131 P-E) | D8: the pair on `Encontro` | backend-dev `finance` | 1 d | N2a, N2b, E2b; #131 Q-1, Q-6 | top |

Every backend slice: `backend-qa` + Code Reviewer in parallel; QA [Security] on E2a0, E2a, E2b, E3a, E3b, E3c, E3d, E4a, E4b, E7, E8; Database Architect on E1, E2a0, E2a, E3c, E3d, E5, E8's migrations. **In parallel now:** E0-UX, E6-W, E6-I. **Rules for code-writing agents:** `cargo check` while editing; `cargo test -p <crate> <filter>` at the end through the queue; own worktree and branch; containers `scvc-system-<agent>-<service>` on a free port, removed at the end.

## D15. What other ADRs' owners fold (nothing here edits them)

- **ADR 0042 D4.6:** its 422 `encontro_requires_owner` is superseded by D4.2 (403 `forbidden`, `ForbiddenBecause`), and `integration` payables are treated like unknown author. D2.6's "reversed by `settlement:delete`" for `encontro` is superseded by the user's Q-2 (owner only).
- **ADR 0042 D5.6:** `offset_title_intercompany` answers, on `POST /offsets` (encontro), the user's text "As duas contas precisam ser do mesmo parceiro." (AC-2), not the proposed "Contas de acerto entre companhias só se compensam…".
- **#140 amendment / N1a / N1b1:** the guard function knows `offsets_encontro_reason_check` and `ledger` (D9); the reverse route keeps its owner-before-body gate and gains `title_id` and the `encontro` branch; the single-title purge refusal `title_has_offset_history` covers `not_charged`/`creditor_forgave` too (D3.4).
- **ADR 0045:** S2-A4's backstop is the single non-barter trigger of D5; `authorize_purge` is shared (D9) if E2a builds it first.

## Consequences

- #126 adds no purpose, kind or table: two columns on `titles`, one CHECK, guard and shape triggers, two indexes, a widened documents CHECK with its trigger, a narrow partner-purge subscriber, and the purge authorization if no one built it.
- The encontro and "Não cobrar" now reverse the same way (owner only, reason ≥ 10, closed month refused).
- `weighing` and `inventory` gain one read port each; the race left is the accepted AC-20c, made visible by a derived list.
- Old payables stay "Autor desconhecido" forever (no backfill): the owner rule is strictest on them.
- A title with any no-bank compensation in its history can no longer be purged alone.
- `finance` consumes `PartnerPurged` for the first time, for encontro reasons only.

## Decisions taken in this ADR (Architect; the user or a reviewer may overturn any)

- D-A1: the owner-rule refusal is 403 `forbidden` with three texts (the spec's status, `http.md`'s code).
- D-A2: an inter-company title keeps the code `offset_title_intercompany` with the user's approved text.
- D-A3: the reversal carries `title_id` + that title's `version`; the answer is the acting title.
- D-A4: the race review is a derived read.
- D-A5: a tie on `created_at` counts, as the user's Q-D says ("at or after"); the PO aligns AC-22a's wording ("created after").
- D-A6: `contrato` on any offset's settlement (the spec), enforced by `goes_on` and a trigger.
- D-A7: #71's customer credit stays a separate settlement kind.
- D-A8: payables created through an integration key are treated like unknown author. **Decided by the user, Q-21 (encontro), 2026-12-15 night**; it supersedes the 2026-12-11 decision that "Integração" payables never trigger the rule (spec AC-22a). `owner_reason` says `integration` for them (D10.1).

## Notes for the PO (spec alignment and items for the user through the PO; no decision here)

- **Fold the user's answers of 2026-12-15:** AC-6 gains the date floor (D2.2 step 4; text proposed); AC-17 and AC-22 (and the Q-1 row "`settlement:delete` reverses it"): the reversal is **owner only**, reason **10..200** ("Escreva o motivo do estorno (pelo menos 10 caracteres)."), refused in a closed month until it is reopened; AC-23: no assistant reversal; a new AC for D9.1 (the partner's purge replaces the reasons with "Removido a pedido do titular"); `integration.md` under `PartnerPurged`.
- AC-22a: three texts (D4.2), proposed; "created after" reads "at or after" (D-A5); integration payables (D-A8).
- AC-17: route `POST /offsets/{id}/reverse` from either settlement; `DELETE /settlements/{id}` stays the barter's.
- AC-13: field names `encontro_done`, `encontro_paid`. AC-20c: `GET /offsets/encontro-reviews`.
- New proposed texts: D2.2 step 4's date floor, D3.3's `offset_reason_required` (encontro), `title_has_offset_history`, the pair's origin text (D8).
- **CR-L4 = Q-19 (encontro), decided 2026-12-15 night:** a **manual title in a payroll category** is refused (it is in `finance.payroll_titles`), owners included; the PO narrows AC-9/Q-14's "any category" accordingly.
- **CR-L6:** the derived review list also shows cases that are not races (an operation already `Reverted` with a settled title, then an encontro recorded on that title), and has no "conferido" action; an item leaves only when its encontro is reversed. The PO and the designer decide whether that is acceptable or a dismiss action (a small table) is wanted.
- `titles-and-settlements.md` Encontro section links this ADR; `documents.md`: `contrato` on any offset's settlement.

## Perguntas para o usuário

Nenhuma aberta. Respondidas pelo usuário: Q-1, Q-2 e Q-3 (encontro) em 2026-12-15; Q-19 a Q-24 (encontro) e Q-4 (não cobrar) em 2026-12-15 à noite ("aceito as recomendações"), registradas na seção R6.

## R2. Revision 2 (2026-12-15): review round 1 (DBA, Code Reviewer, QA [Security]: APPROVED WITH CHANGES) and the user's answers

| Finding | Change | Where |
|---|---|---|
| USER-PENDING (all three): D9's LGPD claim false | claim removed; the user answered Q-3 (encontro) (b): D9.1 (subscriber, narrow transaction-local bypass, fixed text, grep test, EC-23); Q-4 (não cobrar) asked for #140 | Context 11, D1, D9.1, EC-23, E8, Questions |
| User Q-1 (encontro) | date floor: ≥ the newer title's issue date | D2.2 step 4, D10.1, EC-3, PO notes |
| User Q-2 (encontro) | reversal owner only, reason 10..200, both sides, closed month refused until reopened; no assistant reversal | D3.1, D5, D7.2, D11, EC-7, EC-13, D15, PO notes |
| DBA-H1 | single-title purge refused with `title_has_offset_history` when any guarded no-bank settlement exists, live or reversed; EC-9 | Context 4, D3.4, D12, EC-9, D15 |
| CR-H1 | `RevertScaleRemovalUseCase` (`ticket.stock().movement_id()`) gets the check; EC-10 | Context 8, D6.3, EC-10, E6-W |
| CR-H2 | E2 → E2a/E2b, E3 → E3a/E3b | D14 |
| SEC-F2 / CR-M5 (a) | **not applied**: superseded by the user's Q-2 (owner-only reverse for every purpose; N1b1's owner-before-body order stands). The company-scoped load and per-purpose branch after the gate, and EC-7's 404 for another company, are kept | D3.1, EC-7 |
| CR-M5 (b) | answer = acting title | D3.1, fragment |
| CR-M5 (c) | **not applied**: one length for every purpose on the route, 10..200 (user Q-2) | D3.1, D9 |
| CR-M5 (d) | `offset_reason_required` message per purpose | D3.3 |
| SEC-F3 | `integration` payables treated as unknown author; EC-5 | D4.2, EC-5, D-A8 |
| SEC-F4 | list, CSV and reviews need owner or (`settlement:read` and `title:read`); EC-16 | D4.3, D6.4, EC-16, fragment |
| CR-M1 | 403 `forbidden` through `ForbiddenBecause`; own code and `detail` dropped; 0042 D4.6 delta | D4.2, D12, D15, fragment |
| DBA-M1 / SEC-F5 | purge authorization built by E2a if absent (shared, transaction-local, grep test); purge tests | Context 4, D9, EC-8 |
| DBA-M2 / SEC-F6 / CR-L5 | (a) offsets-side deferred trigger with company and `deleted_at` agreement; (b) OLD or NEW purpose, purpose change refused; (c) jsonb comparison, marks together; (d) missing offset tolerated; (e) `production-data.md` line; (f) documents trigger on UPDATE of the three columns | D9, EC-8, EC-15 |
| DBA-M3 | the guard function knows the encontro CHECK and `ledger` in N1a (preferred, routed by the Maestro); ADR 0047 R2 F1 fallback | D9, D14, D15 |
| DBA-M4 | `offsets_encontro_company_idx`; `purchases_stock_movement_idx` (`CONCURRENTLY`, in E3c since Revision 3); review query starts from live encontros | D9, D4.3, D6.1, D6.4 |
| CR-M3 | E3b after N1b2; E5 after N1c | D14 |
| CR-M6 | `contrato` on any offset's settlement; `goes_on`'s existing refusal | D9, D10.5, EC-15, D-A6 |
| SEC-F7 | guarded CSV cells, keyset streaming with a cap; export `closed` for the assistant | D4.3, D10.4, D11, EC-16 |
| SEC-F8 | `title_id` validated for any purpose; EC-22 | D3.1, EC-22 |
| SEC-F9 | multi-hop chains assert `user`; architecture test on dropped actors (`actor: CallerKind`) | D4.1, EC-6 |
| SEC-F10 | residual risks recorded for the delivery log | D4.2 |
| DBA-L1 | CHECKs `NOT VALID` + validate; exact shape with both NULL | D4.1, D9 |
| DBA-L2 | `guard_title_author` on `created_by`, `created_by_kind`, `created_at` | D4.1, D9, EC-6 |
| DBA-L3 | `WHEN` on `NEW.purpose`; stale purge-bypass text removed; one non-barter period trigger agreed with S2-A4; `to_regclass` guard | D5, D9 |
| DBA-L4 / CR-L8 | month keys deduplicated, ascending | D2.3, D3.2, EC-13 |
| DBA-L5 | why the unlocked checks are safe (version re-check) | D2.2, EC-4 |
| DBA-L6 | E5 down counts every `contrato` link on a settlement | D9 |
| DBA-L7 | rollback facts; E1 does not need N1a | D9, D14 |
| CR-L1 | `per_page` default 20 | D4.3, fragment |
| CR-L2 | `purpose` an open string | D10.2, fragment |
| CR-L3 | `offset_title_intercompany`'s text recorded as a 0042 delta | D2.2, D15 |
| CR-L7 | about 50 `has_settlements()` calls; retention after the last link | Context 1, 6, D10.5 |
| CR-L9 | EC-20 (AC-19), EC-21 (AC-24) | D13 |
| CR D-A5 | tie = "at or after" per Q-D; PO aligns AC-22a | D4.2, D-A5, PO notes |
| CR-L4, CR-L6 | for the PO | Notes for the PO |

## R3. Revision 3 (2026-12-15): round 2 (DBA APPROVED, QA [Security] APPROVED, Code Reviewer APPROVED WITH CHANGES); text and plan only

| Item | Change | Where |
|---|---|---|
| CR-N1 | issue date = N1b1's `not_charged::issued_on(title)` (Brasília date of `created_at`, immutable), reused; dropped from the "can change before the lock" note; candidates' `issued_on` computed the same way | D2.2 step 4, D2.2 note, D10.1, EC-4 |
| CR-N2 | E3b (D3.4, purge refusal; EC-9, EC-20) and E3c (D6.1 with its `CONCURRENTLY` index, D6.4; EC-11); E-I depends on E3c to E5 | D9, D14 |
| CR-N3 | purge authorization, if still absent, is its own ½-day slice E2a0 | D9, D14 |
| CR hint | the `contrato` check where `document/create.rs` reads `target.settlement_offset`; no field on `TargetKind` | D10.5 |
| SEC-R1 | bypass value `<company_id>:<partner_id>:<txid>`, compared with `OLD.company_id`; grep test on the callers of `authorize_partner_anonymization`; `REVOKE EXECUTE FROM PUBLIC` | D9 (E8 row), D9.1, EC-23 |
| SEC-R2 + DBA-L1 | create and candidates refuse a purged partner (`encontro_partner_purged`, through `PartnerDirectory::exists`, a purged row being deleted by `party`; a `party` shared change listed if purged and removed must differ); a reversal after the purge stores the fixed text in `reversal_reason` and the audit `after`; the subscriber locks the offsets `FOR UPDATE`; EC-23 | D2.2 7a, D3.1, D9.1, D10.1, D12, EC-23 |
| SEC-R3 + DBA-L2 | audit action `finance.partner_purged`, counts only; the `UPDATE` skips rows already done; the inbox deduplicates | D9.1, EC-23 |
| SEC-R4 | lookups ignore `deleted_at` on settlements and titles and filter titles by `company_id`; EC-23 has a reversed encontro and a removed title | D9.1, EC-23 |
| SEC-I1 | the session-level `SET` test uses another txid | EC-23 |
| SEC-I2 | "Não cobrar" reasons unchanged on a partner purge until Q-4 (não cobrar) is answered | D9.1 |
| DBA-L3 | SQL signatures of `authorize_purge`, `purge_authorized`, `authorize_partner_anonymization` fixed; whoever lands second checks `to_regprocedure` and compares the function body; the anonymization branch lives in E2a's guard, so E8 adds only the authorization function | D9, D9.1 |

## R4. Revision 4 (2026-12-15): contract gaps from the screen specs (`agent/ux-offset` @ `2db90d16`; contract only)

| Item | Change | Where |
|---|---|---|
| 1. Candidates' owner reason | `owner_reason` (`own` \| `unknown` \| `integration` \| null) beside `requires_owner`; `integration` depends on Q-21 (encontro) | D10.1, D-A8, fragment |
| 2. Title read | `can_encontro`, `can_reverse_encontro`, `issued_on`; reversed offset settlements stay in `settlements[]` (reversed payments still out; totals count live only); `offset.partner_purged` | D10.2, fragment |
| 3. List and pickers | `created_by`, `payable_created_by` ids; `GET /offsets/encontro-authors`: the company's encontro authors only, id and name, same permission as the list | D4.3, fragment |
| 4. Documents | "Contrato" on an encontro settlement is already allowed (CR-M6, D10.5: any offset's settlement); `document-attachments.md`'s Documentos section must offer it there, which is the frontend's change (no API change); the agreement is read by target as today | D10.2, D10.5 |
| 5. Q-20 (encontro) "Conferido" | optional slice E3d, only with answer (b): insert-only `finance.encontro_review_checks`, a write route, audit, list field and filter; nothing built otherwise | D6.4, D14, fragment |
| 6. Text "Estorne o encontro de contas primeiro." | unchanged (user-approved 2026-12-10) until the user answers the voice question | D3.4, D6.3 |
| Maestro, accepted | no server preview for the dialog: the client subtracts the two open amounts; the API stays the authority (D2.2 step 12) | D2.2 |

**For the user (through the Maestro):** Q-20 (encontro) ("Conferido") and Q-21 (encontro) (integration payables) are open in the designer's specs; the text of item 6 waits for the voice question.

## R5. Revision 5 (2026-12-15): round 3 (DBA APPROVED; QA [Security] and Code Reviewer APPROVED WITH CHANGES); text and plan only

| Item | Change | Where |
|---|---|---|
| CR-M1 | E4 split into E4a (candidates' `owner_reason`, title read) and E4b (list with ids, authors route, filters, CSV), in sequence before E5; tests EC-24..EC-27 | D14, D13 |
| CR-L1 | the row menu reads `GET /titles/{id}` before showing "Encontro de contas"; no `can_encontro` on list rows (also stated for R4 item 2) | D10.2 |
| CR-L4 | the purge audit action is **`finance.partner_purged`** everywhere (D9.1, D10.6, EC-23) | D10.6 |
| CR-L5 | note for E-FE: sums over `settlements[]` skip rows with `deleted_at` | D10.2 |
| DBA I-1 | `PartnerDirectory::exists` company-scoped, only on the single-title read of a title with an encontro settlement | D10.2, EC-25 |
| SEC-L1 | authors route from the list's query; unresolved ids left out; tests | D4.3, EC-26 |
| E3d | completed: permission pending Q-23 (encontro) with both variants; no `version`, unique → 409; triple matched against the active company's list, unknown and other company → 404; `offsets_id_company_key` pending Q-24 (encontro), shared owner with ADR 0047; composite FK, `NOT NULL`, kind CHECK, unique; one guard; purge order; down keeps the key; in the DBA and Security lists and D13 (EC-28); E-I waits for E3d when built | D6.4, D13, D14 |

**For the user (through the Maestro):** Q-23 (encontro) (who may mark "Conferido": (a) owner or `settlement:create` + `title:read`, or (b) owner only, recommended) and Q-24 (encontro) (approve `UNIQUE (id, company_id)` on `finance.offsets`: a unique index over existing rows that cannot fail, since `id` is already the primary key; recommended yes) matter only if Q-20 (encontro) is answered (b).

## R6. Revision 6 (2026-12-15 night): the user's answers ("aceito as recomendações")

| Question | Answer | Change | Where |
|---|---|---|---|
| Q-19 (encontro) | payroll-category manual titles refused, owners included | CR-L4 note closed; the PO narrows AC-9 | Notes for the PO |
| Q-20 (encontro) | "Conferido" is built | E3d a normal slice; E-I waits for it | D6.4, D14 |
| Q-21 (encontro) | integration payables need an owner (D-A8), superseding the 2026-12-11 decision | `owner_reason` `integration` real | D10.1, D-A8, EC-27 |
| Q-22 (encontro) | API text "Estorne o encontro de contas antes." | every live text changed (the pair's too: "Estorne o encontro entre companhias antes."); history sections keep the old text | D3.4, D6.3, D8, D12, EC-9 |
| Q-23 (encontro) | only the owner marks "Conferido" | owner-only gate before the body; 403 test for a non-owner author | D6.4, EC-28 |
| Q-24 (encontro) | `offsets_id_company_key` approved | approval stated; shared with ADR 0047 and #140 N1d | D6.4, D14 |
| Q-4 (não cobrar) | "Não cobrar" reasons also replaced on a partner's purge | D9.2: #140 slice N1e right after E8, same mechanism, new guard for the two purposes | D9.1, D9.2 |
