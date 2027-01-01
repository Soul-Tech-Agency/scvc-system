# ADR 0042 amendment: "Não cobrar" (#140), slices N1 (one company, item by item) and N2 (#78 inter-company titles, both companies at once)

**Status:** **proposed (2026-12-14 night, America/Sao_Paulo)**, Software Architect. **Revision 5 (2026-12-16):** the shape of the expense report's `forgiven` block and the status of the export label "Estorno", section A14, additive (it defines what A2.6, A11.3 and A12.1 left open and changes nothing they decided). Section A15 (same day) answers two N1-I integration questions (assistant preview reach, the token key). Section A16 (same day): K-15 (the withheld-taxes category is excluded) and D-34's contract (a forgiven payable moved into it), slice N1c-W; A16.5 to A16.9 fold the user's M-1 to M-3 = (a) (D-35 to D-37) and K-16, and win over A16.1 to A16.4 where they differ. **Revision 4 (2026-12-15 night):** the user's answer to Q-4 (não cobrar) and the text NC-19, section A13, which wins over every earlier section. Round 4 (DBA and QA [Security] approved `fe9c3776`): notes folded as text in A13.4. **Revision 3:** the user's answers of 2026-12-14 (night, 4) to Z-1..Z-5 are folded in section A12, which wins over every earlier section. **Revision 2** (same night, review round 1 on `74130b9e`): section A11 wins over every earlier section where they differ. Track **Full** (money, two companies at once, owner-only writes, migrations). Reviews needed: Database Architect (A3, A6), Code Reviewer, QA [Security] (A4, A5: owner gates and the reopening of #78 AC-33 by the pair).
**Amends:** ADR 0042 (`docs/adr/0042-shared-no-bank-settlement-and-waiver.md`; text as revised on `agent/adr0042r`, revision R): D1 (purpose names), D2 (rules), D3 (reports), D4.1, D4.4 (single-company "Não cobrar"), D5 (the pair, waiver kind only), D8.6 (the negative-balance read), D9 (which M1 migrations N1 builds). Where this amendment and ADR 0042 differ, **this amendment wins**. Reconciled with [ADR 0043](0043-part-money-sources-and-assistant-split.md) (section A8) and ADR 0037's R2 amendment (`agent/adr0037r2`).
**Spec:** `docs/product/features/waive-charges.md` on `agent/po-waive` @ `6c87ad50` (rev 3: D-1..D-21, AC-1..AC-37, slices N0..N7, conflicts K-1..K-10, open W-2..W-10). **User decisions:** `docs/delivery/decisions.md` on `agent/delivery-1210`, "2026-12-14 (night)" and "(night, 2)".
**Route contracts:** [0042-amendment-140-not-charged.openapi.yaml](0042-amendment-140-not-charged.openapi.yaml).
**Privacy:** this document carries no production names, ids or amounts; the spec's examples are referred to by label.

## A1. Names (resolves K-2)

"waiver" already names #84's **withdrawal fee exemption** in `finance` (`WithdrawalWaiverAllocation`, `withdrawal_waiver_allocations`, `Withdrawal.waived_quantity`, glossary "Isenção da taxa de retirada"). ADR 0042's "Não cobrar" is renamed before anything is built, so the two never share a word in code, routes, audit or export:

| ADR 0042 (withdrawn) | This amendment | pt-BR |
|---|---|---|
| purpose `waiver` | purpose **`not_charged`** (on a receivable) | "Não cobrado" |
| — (K-1, new) | purpose **`creditor_forgave`** (on a payable, only with W-2 (a)) | "Perdoado pelo credor" |
| purpose `intercompany_waiver` | purpose **`intercompany_not_charged`** | "Não cobrado entre companhias" |
| pair kind `waiver` (`intercompany_settlements.kind`) | pair kind **`not_charged`** | — |
| `POST /waivers` | **`POST /titles/{id}/not-charged`** (+ `/preview`) | "Não cobrar" |
| category report `waived` | **`not_charged`** | "Não cobrado" |
| audit `finance.offset.create` for a waiver | **`finance.title.not_charged`**, **`finance.title.not_charged_reverse`** | — |

Every reference to `waiver` in ADR 0042 D2, D3, D4, D5, D9, ADR 0043 §7.1 step 1 and R2 reads as the new name. #84's names don't change. The grain-debt "Dívida perdoada" transfer (#127) keeps its own name (`inventory`).

## A2. N1: "Não cobrar" on one title of one company

### A2.1 What may be closed

- **Receivable (purpose `not_charged`):** any open receivable of the active company, **of any origin except** `employee_payment`, `monthly_withholding`, the inter-company origins (A3.5), payroll titles (`finance.payroll_titles`, or a category with `is_payroll`) and **any title in the withheld-taxes category** (system key `withheld_tax`, whatever its name), manual titles included (**K-15**, user 2026-12-16; 422 `not_charged_origin_excluded`; A16.1). This includes the manual titles between the two companies (spec shape (b), the user's first examples), the withdrawal's drying and cleaning fee, a service statement, a shortfall charge, a sale, a `sale_allocation` and a fixation receivable. A **reversed** title (R2 §10.5) is refused (`title_reversed`).
- **Payable (purpose `creditor_forgave`, K-1):** only if the user answers **W-2 (a)**: any open payable of the active company with the same exclusions, closed as "Perdoado pelo credor". The company's own expense, category and plantio cost don't change (D-8): the payable's category stays, only its open amount falls, and the expense report never counts it as paid (A2.6). With **W-2 (b) or (c)** the value `creditor_forgave` is not added (A6 note) and a payable answers 422 `not_charged_receivable_only` ("Só contas a receber podem deixar de ser cobradas.", proposed). Nothing else in this amendment depends on W-2.
- **One title at a time (D-10, AC-3).** The route takes one title. No batch route, no list body, no job, no event subscriber, no rule by kind, origin or amount writes these purposes. A test enumerates every writer of `finance.offsets` and proves only the two use cases of A2 and A3 write them.

### A2.2 The request and its rules

`POST /titles/{id}/not-charged/preview` (writes nothing) and `POST /titles/{id}/not-charged`, same body:

```json
{ "amount": 120000, "settled_on": "2026-12-14", "reason": "Combinado com o dono: este serviço não será cobrado.", "version": 7, "preview_token": "…" }
```

Checks, in this order, every one before any write:
1. `require_user` (an integration key gets 403) and the caller is an **owner** of the active company (`OwnerDirectory::is_owner`), else 403 `forbidden` with the body unread (AC-2). No permission grants it (ADR 0042 D4.4).
2. Body: `reason` trimmed, **at least 10** and at most `REASON_MAX` characters, no control character (`invalid` on `reason`, "Escreva o motivo para não cobrar (pelo menos 10 caracteres).", proposed); `settled_on` today (Brasília) or earlier, never prefilled (`invalid`, "A data não pode ser depois de hoje."); `amount` > 0 (`invalid`).
3. The title exists in the company, not removed (404); its kind and origin allowed (A2.1; 422 `not_charged_origin_excluded` / `offset_title_intercompany` / `not_charged_receivable_only` / `title_reversed`).
4. `PeriodGuard::check_month(company_id, settled_on)` (no-op until #129).
5. Lock: the title row `FOR UPDATE`; `version` compared (409 `conflict`); open amount re-read under the lock.
6. `amount` ≤ the title's open amount (422 `settlement_exceeds_installment`, "O valor passa do que está em aberto.").

`REASON_MAX` is **one constant**, 200 or 500 by the user's **W-9**. It is used by the domain and written into the migration's CHECKs (A6); nothing else changes between the two answers. **No amount is ever refused for being large** (D-13): no threshold, no second confirmation, no extra permission.

**Preview answer** (AC-5): the title (description, partner name, issue date, kind, origin), its amount, its open amount now, the amount not charged, what stays open, the installments it will close (oldest `due_on` first), the reason as typed, and a `preview_token` = hash of `(title_id, version, open amount, amount, settled_on, reason)`. The register takes the same body and refuses 409 `preview_stale` when the recomputed token differs from the one sent (`preview_token` is required on the register), so "Confirmar" writes exactly what was shown.

### A2.3 What it writes (one commit)

- One `finance.offsets` row: `purpose` = `not_charged` (or `creditor_forgave`), `amount`, `settled_on`, `reason`, `created_by` = the owner, `contract_id`/`sale_id`/`allocation_id` NULL (Q-A's non-barter branch of `offsets_purpose_shape`, as approved).
- Settlements of kind `offset` over the title's open installments **oldest `due_on` first** (`Offset::settle_in_order`), no account, no transaction, interest = discount = 0. `installments.settled` grows.
- The title's `version` +1 (as any settlement).
- Nothing else: no transaction, no account, no category, no origin operation changes (AC-8, AC-20).

### A2.4 Undo (D-12, AC-6)

`POST /offsets/{id}/reverse { reason, version }` (ADR 0042 D2.6's route): owner only (the same check as A2.2 1), the reason under the same rule (≥ 10, `REASON_MAX`; "Escreva o motivo do estorno (pelo menos 10 caracteres).", proposed). In one commit it marks the offset row and its settlements reversed (`deleted_at`, `reversed_by`, `reversal_reason`; rows **kept**, Q-A's `offsets_reversal_shape`) and the installments open again. Nothing is deleted; the history shows both lines ("Não cobrado … — Estornado por {quem} em {data}: {motivo}"). Never edited (`PATCH /settlements/{id}` → 422 `settlement_is_offset`, the "Não cobrar" text of ADR 0042 D2.5). `DELETE /settlements/{id}` on it → 422 `offset_reason_required`. When append-only settlement reversals (#136, R2 §11) are built, this route moves to that mechanism with no change visible to the user.

### A2.5 Guards on the origin and on other paths

- **D2.7:** cancelling, reverting or removing through `finance` an operation whose title has a live `not_charged`/`creditor_forgave` answers 422 "Estorne o Não cobrado antes." (NC-19, user 2026-12-15 night; A13). An undo that starts outside `finance` (a ticket reversal event) follows ADR 0042's #126 Q-16 fallback: the title and its offset stay, the operation is marked `Reverted`.
- **ADR 0043 (A8):** a part's blocking check counts a live `not_charged` as a settlement (the change is refused until it is reversed); `received` never includes it.
- **A reversed title** never gets one (R2 §14.1 triggers already keep it closed).

### A2.6 Reads, statuses and reports (AC-1, AC-28, AC-29, AC-33; W-8 either way)

- **Title detail and history:** each live or reversed `not_charged`/`creditor_forgave` offset as a line: amount, reason, who, when, and the reversal (who, when, reason). Fields: `not_charged: [{ offset_id, purpose, amount, settled_on, reason, created_by_name, created_at, reversed: { by_name, at, reason } | null }]` and `not_charged_amount` (live sum).
- **Status (W-8).** One function `TitleStatus::derive(installments, settlements_by_purpose)`:
  - **W-8 (a):** a title with open amount 0 whose live settlements are **only** `not_charged`/`creditor_forgave` (reversal excluded) answers status `not_charged` ("Não cobrado"); a title closed by a mix of money and "Não cobrar" answers `settled` ("Quitado") with the badge from `not_charged_amount`.
  - **W-8 (b):** `settled` always, with the badge.
  - The answer's `status` enum gains `not_charged` only under (a). The badge and the filter work the same under both.
- **Titles list:** filter `not_charged=true` (titles with a live one); "Em aberto" and "Vencido" totals exclude waived amounts by construction (they are no longer open).
- **Category report:** a new column `not_charged` ("Não cobrado") per category, **never** inside `done`; `creditor_forgave` on payables likewise apart, never in `done`.
- **Expense report:** `paid` and `offset_paid` never include either purpose; a block `forgiven` ("Perdoado pelo credor") lists them apart (only with W-2 (a)). Comparison periods follow the same rule.
- **Receiving capacity, account balances, statements, conciliation:** unchanged (no transaction); "A receber"/"A pagar" fall by the open amount closed.
- **Sócio's position (ADR 0042 D8, on `main`):** its `not_charged` block (empty today) lists the sócio's titles with a live one; never in a sum.
- **Export:** `baixas.csv` type "Não cobrado" / "Perdoado pelo credor"; `compensacoes.csv` appends purpose, reason, created by, reversed by, reversal reason (ADR 0042 D2.10 with the new names).

### A2.7 Launch-and-not-charge (N4, AC-23)

Unchanged from ADR 0042 D4.2 with the new name: the manual receivable's register merges with A2's use case in one commit, every check of both first; a non-owner asking for it gets 403 and nothing is written. It is slice N4, not N1.

## A3. N2: "Não cobrar" on a #78 inter-company pair, both companies at once

ADR 0042 D5 with only the not-charged kind (the encontro between companies, the position and S1 stay where they are).

### A3.1 Who (W-3, either way)

One policy, `PairNotChargedPolicy`, fixed by the user's **W-3** answer, used by create, preview and reverse:
- **W-3 (a) `OwnerOfBoth`:** the caller is an owner of the active company **and** of the other company, read live (ADR 0042 D5.3). Consequence (AC-14): if the companies stop sharing an owner, nobody can reverse a pair.
- **W-3 (b) `CreditorOwner` (revision 2, Sec M-1):** ADR 0042 D5.3 step 1 always applies, so the caller is an owner of the **active** company **and** an owner of the **creditor** company (the one holding the `intercompany_receivable`). In practice: from the creditor company, its owner; from the debtor company, only a person who owns both. The debtor company's offset is written under that person's name; its audit record says so. A reversal needs the same, so after an ownership split the creditor's owner can still reverse from the creditor company.
- Option (c) of W-3 (a granted permission) would be a third variant; not designed unless chosen.
Any other caller gets 403 with the same answer as a non-owner (no oracle about the other company).

### A3.2 Request

`POST /intercompany-settlements/preview` and `POST /intercompany-settlements`:

```json
{ "kind": "not_charged", "title_id": "…", "amount": 800000, "settled_on": "2026-12-14", "reason": "…", "version": 3, "preview_token": "…" }
```

`title_id` is an own inter-company title (receivable or payable) of the active company; the mirror is found **server-side** through the `finance.intercompany_payments` row that created it (ADR 0042 D5.2). No id of the other company comes from the client. Checks in ADR 0042 D5.3's order with A3.1's policy in place of the owner-of-both step, A2.2's reason rule, and the amount against the open amount of **both** sides ("O valor passa do que está em aberto nesta companhia." / "… na outra companhia.", never the other's figure). The preview answers both sides (each company's name, its title's description, amount, open, not charged, what stays) and the `preview_token` over both titles' versions and open amounts.

### A3.3 What it writes (one commit, ADR 0042 D5.4's lock order)

Payment row(s) `FOR SHARE` → both titles `FOR UPDATE` in global id order → one pair row (`finance.intercompany_settlements`, `kind = 'not_charged'`) → one offset per company (`purpose = 'intercompany_not_charged'`, `intercompany_settlement_id` = the pair) → their settlements. The diesel-style expense stays the debtor's; the creditor's reports and accounts don't change (AC-11). Inter-company titles stay out of the category and expense reports with all their settlements (ADR 0025), so the purpose changes no report.

### A3.4 Reverse

`POST /intercompany-settlements/{id}/reverse { reason, version }` from either company, A3.1's policy, the A2.4 reason rule; both companies' rows in one commit (ADR 0042 D5.5).

### A3.5 Single-company paths stay closed (AC-15, #78 AC-33)

ADR 0042 D5.6's table, renamed: `POST /titles/{id}/not-charged` on an `intercompany_receivable` or `intercompany_payable` → 422 `offset_title_intercompany` ("Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas.", proposed); every other row of that table unchanged. QA [Security] reviews A3 as the reopening of AC-33 (only the pair writes both mirrors).

## A4. Audit, permissions, assistant

- **Audit (AC-34):** `finance.title.not_charged` and `finance.title.not_charged_reverse` (single company); `finance.intercompany_settlement.create` / `.reverse` with `kind` (pair; one `ActionPerformed` per company, the active one first, each with its own ids and only the other company's **name**). Each carries the title, amount, date, purpose, reason and reversal reason; `subject_ids` = the title's partner. `personal_fields`: `/reason`, `/reversal_reason`.
  - **K-9:** as ADR 0042 D2.4, the reasons are personal fields: shown to whoever may read the record in full (the owner, `change_record:read` with personal data), hidden from a reader who has only `change_record:read` without it. The user confirms if "shown in the audit" (D-11) meant a wider audience (question Z-4).
- **Assistant (AC-35, W-5):** every write and preview of this amendment is **`closed`**: `finance_title_not_charged_preview`, `finance_title_not_charged_register`, `finance_offset_reverse` (already closed for non-barter purposes), `finance_intercompany_settlement_preview`, `_register`, `_reverse`. The not-charged data reach the assistant only through the existing reads (`finance_title_get`, `finance_title_list` with `not_charged=true`, the sócio's position), within their classes; reasons pass through the privacy filter like descriptions. W-5 (b) later = a `write_s` enricher on the preview only, the apply staying on the screen.
- An integration key gets 403 on every write here (`require_user`).

## A5. The negative balances read includes residue products (K-8)

`inventory::find_negative_grain_balances` (on `main`, `Grain` products only) is generalized, additively:
- new public query **`find_negative_partner_balances(company_id, owner_ids: Option<&[Uuid]>)`**: every balance below 0 owned by a partner, of **any product category**, with `product_id`, `category`, `harvest_id`, `owner_id`, `quantity`, ordered as today. Negative partner balances exist only for products a partner can owe (grain and its residue, quirera), so no category list has to be maintained and no residue marker (#127 S5's) is needed first.
- `find_negative_grain_balances` stays as a wrapper that filters `Grain` (its current callers keep their meaning until each opts in).
- Callers that switch: #127 S2's "Dívidas de grão" (AC-27), and the sócio's position (D-21: S1's quirera shows under his debts) through a new `StockDirectory::negative_partner_balances`. N5 (quirera) uses it.
- No index (the company prefix of `stock_balances_key`, as today). Slice I-K8, ½ day, `inventory` + `app` adapter; it can run now.

## A6. Schema and the M1 sequence (resolves K-5)

`finance.offsets` is an ADR 0025 Delta 11 shared object; three ADRs widen it. **The order is first-come**, each later migration widening **by content**:

| Migration | Built by | Content |
|---|---|---|
| `<v>_generalize_offsets` | **N1a** (first) — or R2's 1-0a if it lands first | exactly ADR 0042 D9's M1 text (`purpose` column default `barter`, `reason`, `created_by`, `reversed_by`, `reversal_reason`; `contract_id`/`sale_id` nullable; Q-A's `offsets_purpose_shape`, `offsets_reversal_shape`, `offsets_reversal_reason_check` **unchanged**), except `offsets_purpose_check`'s list, which is **`('barter','encontro','not_charged'` + `,'creditor_forgave'` only with W-2 (a) + `)`**: `purpose_check` names only the new column, so its list is not part of Q-A's approval |
| `<v>_validate_offsets` | N1a | ADR 0042 D9 as written |
| `<v>_add_offsets_not_charged_reason` | N1a | `offsets_not_charged_reason_check CHECK (purpose NOT IN ('not_charged','creditor_forgave','intercompany_not_charged') OR (length(btrim(reason)) >= 10 AND (reversal_reason IS NULL OR length(btrim(reversal_reason)) >= 10)))` `NOT VALID`, then validated (every existing row is `barter`); with **W-9 = 500**, `offsets_reason_check` and `offsets_reversal_reason_check` are written with 500 in `generalize_offsets` instead of 200 (a widening of Q-A's approved text, by content, no approval) |
| `<v>_add_offsets_reversal_purpose` (+ validate) | R2 1-0a | ADR 0042 D9.R; its content guards accept the purpose list with or without `not_charged`/`creditor_forgave` |
| `<v>_add_offsets_transaction_link_purpose` (+ validate) | ADR 0043 1-B1 | its guards accept every list above |
| `<v>_add_intercompany_settlements` (+ validate) | **N2a** | ADR 0042 D9's S-P row with the new names: `finance.intercompany_settlements` (`kind IN ('offset','not_charged')`, `offset` reserved for #131's encontro), `offsets.intercompany_settlement_id` FK `NOT VALID` → validated, the partial index, `offsets_purpose_check` widened by content with `'intercompany_not_charged'` (and `'intercompany_offset'` reserved, added only by the encontro slice), Q-A's `offsets_intercompany_shape` as approved |

- **Content guards (every one of these migrations):** read `pg_get_constraintdef` of `offsets_purpose_check` and accept exactly the set of texts any order of the above can produce (a test builds every permutation of N1a, R2 1-0a, ADR 0043 1-B1, N2a on a fresh database, up and down).
- **Sequence:** N1a needs only ADR 0041's B2 on `main` (ADR 0042 D9: M1 after B2). It does **not** wait for B3/B4/R2. So **N1 goes first** (the user's priority, D-14), and R2's 1-0a (ADR 0043 §9.1) shrinks to `add_offsets_reversal_purpose` + validation, plus `Offset.purpose`'s `reversal` branch; the domain field `Offset.purpose`, the `Option<Uuid>` decodes and the barter-reader filters are N1a's. The R2 integration branch merges `main` after N1 and rebases its 1-0a.
- **The Rust domain (N1a):** `OffsetPurpose { Barter, Encontro, NotCharged, CreditorForgave, IntercompanyNotCharged, … }` (unknown values never decoded silently: an unknown text is an error); every decode of `offsets.contract_id`/`sale_id` becomes `Option<Uuid>`; every barter reader filters `purpose = 'barter'` (ADR 0042 D3, D9).
- **Purge:** unchanged order for offsets and settlements; `intercompany_settlements` as ADR 0042 D5.8.
- **Production data (AC-36, D-9):** no existing row changes. Every existing offset reads as `barter`. The CHECKs over existing rows are Q-A's (approved 2026-12-11) plus `offsets_not_charged_reason_check`, which constrains only the new purposes (no existing row has them), added `NOT VALID` and validated. Items of the S0 report are closed only by the owner's action on each item after "pode aplicar" (W-7).

## A7. Invariants (each a test)

| Id | Statement |
|---|---|
| NC-1 | A non-owner, an integration key and the assistant get 403 (or the `closed` refusal) on every write and preview of A2–A3, and nothing is written (no offset, settlement, audit) |
| NC-2 | No account balance, statement, transaction or receiving-capacity "Caixa" changes on any register or reverse (before/after fingerprint of every account) |
| NC-3 | The register writes exactly one offset and its settlements; the title's open amount falls by exactly `amount`; every installment stays `settled ≤ amount`, also under two concurrent registers of the last open amount (one 409 or 422) |
| NC-4 | A reason under 10 characters (after trim), over `REASON_MAX`, or with a control character is refused by the use case and by the database CHECK |
| NC-5 | No amount is refused for its size: the largest open title in the test data is closed in one request with no extra step |
| NC-6 | Only A2's and A3's use cases write the three purposes (enumeration test over the writers of `finance.offsets`); no batch body is accepted (`deny_unknown_fields`, one `title_id`) |
| NC-7 | A reverse keeps every row (counts of offsets and settlements never decrease), reopens exactly the closed amount, and needs a ≥ 10 reason; a second reverse answers 404 |
| NC-8 | `PATCH`/`DELETE /settlements/{id}` and ADR 0022 correction on these settlements are refused; cancelling the origin operation while one is live is refused |
| NC-9 | The pair always writes or reverses both companies' rows in one commit; an amount above either side's open amount is refused with the side named and no figure of the other company; no client-supplied id of the other company is accepted |
| NC-10 | Every single-company path of A3.5 refuses an inter-company title, with nothing written |
| NC-11 | Reports: the category report shows `not_charged` apart and `done` is unchanged by a register; the expense report's `paid`/`offset_paid` never include `creditor_forgave`; inter-company purposes change neither report |
| NC-12 | W-8: the status derivation gives the right answer for "only not charged", "paid + not charged", "partly not charged and open", under the chosen reading |
| NC-13 | Preview → register with a changed title (version, open amount) or changed body answers 409 `preview_stale` |
| NC-14 | `find_negative_partner_balances` returns the residue product's negative balances; `find_negative_grain_balances` returns the same as before |
| NC-15 | The migrations run in every order of A6 (up and down) with the content guards; every existing offset reads `barter` after them |
| NC-16 | Audit: one record per write (one per company for a pair), reasons in `personal_fields`, the other company only by name |

## A8. Reconciliation with ADR 0043 and R2

- ADR 0043 §7.1 step 1's list "`barter`, `encontro`, `waiver`" reads "`barter`, `encontro`, `not_charged`": a part whose own title has a live "Não cobrar" can't end until it is reversed.
- ADR 0043 D5 "received" = live settlements except `reversal`, **`not_charged`** (and `creditor_forgave` on the purchase side); the FIFO attribution of a linked title (D2) uses the same filter. A linked title may be "não cobrada" by its owner; the part then shows less received and the difference stays visible.
- ADR 0043's content guards (D4.2) and R2's (D9.R) add the new purpose names to their accepted texts (A6).
- R2's `reversal` and this `not_charged` are different meanings on the same mechanism: a `reversal` is the system's undo of a part, final; a "Não cobrar" is the owner's decision, reversible with a reason.

## A9. Slices (each ≤ 1 day)

| # | Slice | Owner | Size | Depends on |
|---|---|---|---|---|
| N1-UX | dialog, preview, badge/status, "Estornar", history lines (pair included) | ux-ui-designer | ½ d | this amendment |
| I-K8 | `find_negative_partner_balances` + `StockDirectory` port method + adapter | backend-dev (`inventory`, then integration for `app`) | ½ d | none; can run now |
| **N1a** | A6 migrations (`generalize_offsets`, `validate_offsets`, `add_offsets_not_charged_reason`), `OffsetPurpose`, `Option` decodes, barter filters | backend-dev `Owns: finance`, top tier | 1 d | B2 on `main`; W-2 and W-9 (they set two literals; defaults if unanswered: W-2 (b) → no `creditor_forgave`, W-9 200) |
| **N1b** | A2.2–A2.5: preview, register, reverse (owner-gated), guards, audit, export | finance lane | 1 d | N1a |
| **N1c** | A2.6: title detail/list fields, status per W-8, filter, category and expense reports, sócio's position block | finance lane | 1 d | N1b; W-8 (default (a)) |
| N1-I | Integration: `openapi.json`, `assistant-operations.txt` (all `closed`), `schema.ts` | backend-dev Integration, then frontend Integration | ½ d | N1b |
| N1-FE | screens against the fragment with MSW | frontend-dev (finance) | 1 d | N1-UX; starts before N1-I |
| **N2a** | A6 `add_intercompany_settlements` (+ validate) | finance lane | ½ d | N1a |
| **N2b** | A3: pair preview/create/reverse, policy per W-3, lock order, A3.5 refusal matrix, audit per company | finance lane | 1 d | N2a; W-3 (default (a)); QA [Security] on A3 |
| N2-FE | pair dialog (both sides) | frontend-dev | ½ d | N2b's fragment |

Every backend slice: `backend-qa` + Code Reviewer in parallel; QA [Security] on N1b and N2b. `finance` has one owner at a time: N1a–N1c and N2a–N2b run before the #121 R2 integration branch resumes on the finance lane (the Maestro sequences; the R2 branch merges `main` after them).

## A10. Perguntas para o usuário (pt-BR) — **respondidas em 2026-12-14 (night, 4)**; o que mudou está em A12

- **Z-1 = W-2. Quando a Cerealista deixa de cobrar um lançamento manual, a Fazenda fecha a conta a pagar dela como "Perdoado pelo credor"?** (a) sim, o dono marca na conta a pagar, item por item, com motivo, sem mexer em banco; (b) não, fica em aberto; (c) converter em "Acerto entre companhias". **Recomendação: (a)** (fecha os dois lados sem pagamento falso).
- **Z-2 = W-3. Entre as duas empresas, quem pode "não cobrar" e estornar?** (a) só quem é dono das duas; (b) o dono da empresa que tem a receber (a credora), agindo a partir dela (a partir da outra empresa, só quem é dono das duas). Consequências: com (a), se um dia as empresas deixarem de ter um dono em comum, ninguém mais consegue estornar; com (b), o dono da credora decide sozinho por uma baixa que também aparece nos livros da outra empresa, sem que o dono dela confirme; e, para não revelar quanto está em aberto na outra empresa, a prévia de quem não é dono das duas só diz se o valor cabe, com limite de prévias por minuto. **Recomendação: (a)**, porque mexe nos livros das duas empresas.
- **Z-3 = W-8 e W-9.** Uma conta fechada só por "não cobrar" aparece como (a) "Não cobrado", com filtro próprio, ou (b) "Quitado" com o selo "Não cobrado: R$ x"? E o motivo pode ter até 200 ou até 500 caracteres? **Recomendação: (a) e 200** (igual aos outros motivos do financeiro).
- **Z-4 = K-9 (ampliada). Quem vê o motivo de um "não cobrar"?** O motivo pode falar de pessoas e acordos. (a) Só o dono, na tela, na auditoria e no assistente (para a conta de um sócio, também quem tem acesso à posição dos sócios); os demais veem "Não cobrado: R$ x", sem o motivo. (b) Todos que veem a conta. **Recomendação: (a).**
- **Z-5 (nova). Comissão do corretor quando a conta a receber de uma venda (ou de uma parte de contrato, ou de uma fixação) deixa de ser cobrada.** (a) A comissão continua: o corretor fez a venda; você decide à parte se paga. (b) A comissão é estornada na mesma proporção do valor não cobrado; se ela já foi paga, o sistema propõe um débito do corretor (como nas partes estornadas), sempre para você confirmar. **Recomendação: (a)**: "não cobrar" é uma decisão sua com o cliente, não um desfazimento da venda; se quiser também deixar de pagar a comissão, você faz isso na comissão, com o seu motivo.

## A11. Revision 2: review round 1 on `74130b9e` (wins over every earlier section)

### A11.1 Schema and guards (DBA F1, F2, F5, F7, F8; CR 1, 5, 8)

- **One shared content guard (F1).** N1a creates `finance.assert_offsets_checks_known()` (a SQL function, kept in `finance`), which every migration that touches `finance.offsets`' CHECKs calls in its up and its down, before and after its change: N1a, R2's 1-0a, ADR 0043's 1-B1, N2a, and later S-P/M1a. It:
  - parses `offsets_purpose_check`'s `IN (...)` list **as a set** (order and spacing ignored) and requires it to be a subset of the known values `{barter, encontro, not_charged, creditor_forgave, intercompany_not_charged, intercompany_offset, reversal, transaction_link}` that contains `barter` and `encontro`; anything else raises, naming the text found;
  - checks `offsets_purpose_shape` and `offsets_intercompany_shape` by their known branches (Q-A's non-barter branch, D9.R's `reversal` branch, the intercompany branch), each matched as a normalized text from a fixed list;
  - checks the reason CHECKs' bounds are 200 or 500.
  NC-15 becomes: a test builds **every order** of N1a, N2a, R2 1-0a and ADR 0043 1-B1 on a fresh database, runs each up and down, and the guard passes at each step.
- **Names, never `waiver` (F2, CR 1).** Whoever builds `generalize_offsets` uses this amendment's list (`barter`, `encontro`, `not_charged`, plus `creditor_forgave` with W-2 (a)), never `waiver`. N2a writes `offsets_intercompany_shape` as `(intercompany_settlement_id IS NOT NULL) = (purpose IN ('intercompany_offset','intercompany_not_charged'))`. **Note on Q-A:** the user approved these CHECKs on 2026-12-11; only the purpose **names** change (`waiver` → `not_charged`, `intercompany_waiver` → `intercompany_not_charged`), not their meaning, and their effect on existing rows is identical (every existing row is `barter` with no pair). The Maestro records this note with the approval.
- **N1a is the sole builder of `generalize_offsets` and `validate_offsets` (CR 8).** R2's 1-0a drops its copy and keeps only `add_offsets_reversal_purpose` + validation (ADR 0043 §9.1, §9.2 and §9.3 edited in place: 1-0a shrinks; the migration order puts N1a first after B2; the R2 PR merges `main` after N1). **B2's merge to `main` is the first step of the urgent path.**
- **Control characters and trimming in the database (F5, CR 5, Sec I-2).** `offsets_not_charged_reason_check` requires, for the three purposes: `reason !~ '[[:cntrl:]]'`, `reversal_reason IS NULL OR reversal_reason !~ '[[:cntrl:]]'`, and a length of at least 10 after removing leading and trailing white space **including Unicode spaces**: `length(regexp_replace(reason, '^[[:space:]\u00a0\u2000-\u200b\u3000]+|[[:space:]\u00a0\u2000-\u200b\u3000]+$', '', 'g')) >= 10` (the same for `reversal_reason` when set; the exact character class is fixed by the DBA at build). The use case applies the same trim first and stores the trimmed text. NC-4 keeps a test where a reason padded with U+00A0 / U+2003 reaches 10 only with the padding: refused by the use case **and**, inserted directly, by the CHECK.
- **`title_reversed` (F7)** exists only once R2's 1-0b adds `titles.reversed_by_offset_id`; N1b refuses a reversed title from then on (a branch the R2 slice adds to the N1 use case, with its test). Before R2, no title can be reversed, so nothing is missing.
- **W-9 = 500 (F8)** writes 500 into `offsets_reason_check` and `offsets_reversal_reason_check`, which are Q-A-approved texts: a **widening**, no approval needed, recorded beside the Q-A note; the shared guard accepts 200 and 500.

### A11.2 One predicate for "something is settled" and every origin path (DBA F3)

`Title::has_live_settlement_except_reversal()` (one domain predicate; the SQL readers use the same filter `deleted_at IS NULL AND NOT (offset purpose = 'reversal')`) is what "refused while a Não cobrar is live" means: any live settlement of any kind or purpose except `reversal`. Every origin path below already refuses on `has_settlements()`; each gets the "Não cobrar" text when the blocking settlement is `not_charged`/`creditor_forgave` ("Estorne o Não cobrado antes.", NC-19, user 2026-12-15 night; A13) and one NC-8 test:

| Path | Refusal |
|---|---|
| manual title remove (`DELETE /titles/{id}`) and purge (`POST /titles/{id}/purge`) | 422 `title_has_settlements` |
| withdrawal cancel | 422 (built code) |
| service statement regenerate / cancel | 422 (built code) |
| shortfall charge cancel | 422 (built code) |
| sale cancel; B4/ADR 0043 part end (§7.1 step 1) | 422 `title_has_settlements` |
| fixation release (receivable lowered below settled) | 422 (built code) |
| ADR 0022 correction or title edit lowering the amount below what is settled | 422 (built code) |
| purchase cancel / revert (payable, W-2 (a)) | 422 (built code) |

### A11.3 Every reader of settlements and `installments.settled` (DBA F4)

| Reader | Rule for `not_charged` / `creditor_forgave` / `intercompany_not_charged` |
|---|---|
| Category report `done` | never; apart as `not_charged` |
| Expense report `paid`, `offset_paid` and comparisons | never; apart as `forgiven` (W-2 (a)) |
| DRE, cash flow | no such route today; any future one: never as cash |
| Titles aging, "Em aberto", "Vencido" | the closed amount is no longer open (by `settled`) |
| "Recebido/Pago no período", receipt views, receiving capacity "Caixa" | never (`offset` kind is no-receipt; no transaction) |
| Brokerage and commission | commissions are earned at delivery (`brokerage.md`, `earned_on`), not on receipt, so a "Não cobrar" changes no earned figure; the commission itself follows Z-5 |
| Contract figures, ADR 0043 `received` and FIFO | never |
| Harvest position | never as received |
| Sócio's position | in its "Não cobrado" block (slice N6), never in a sum |
| Inter-company position (#131 S2) | its "Não cobrado" list, net excludes it |
| Export `baixas.csv` | types "Não cobrado", "Perdoado pelo credor", **"Não cobrado entre companhias"** (CR 6) |
A test registers a not-charged amount and asserts it never appears in received, paid, commission earned or `done`.

### A11.4 Locks and dates (DBA F6, Sec L-4, I-1)

- **Single-company reverse:** the title(s) `FOR UPDATE` by id → the offset `FOR UPDATE` → re-read `deleted_at` (404 when already reversed) → updates. The body's `version` is the title's.
- **Pair reverse (I-1):** the body's `version` is the **active company's** title version; the other company's title is re-checked under its lock (open amount, not removed), never versioned by the client.
- **Date floor (L-4):** `settled_on` ≥ the title's issue date (for a pair, ≥ both titles' issue dates): `invalid` on `settled_on`, "A data não pode ser antes da emissão da conta."

### A11.5 The preview token (CR 3, Sec L-1)

`preview_token` = base64url of `HMAC-SHA256(server key, company_id ‖ actor_id ‖ sorted title ids ‖ their versions ‖ their open amounts ‖ amount ‖ settled_on ‖ normalized reason ‖ expires_at)` plus `expires_at` (15 minutes). The server key is a `finance` sub-key derived by HKDF-SHA256 from `AUTH_CODE_SECRET` with label `not-charged-preview` (A15.2). The register recomputes it from the current rows under the locks; a forged, expired or other-actor token answers 409 `preview_stale`. NC-13 adds: a token forged by changing the amount, a token of another actor, an expired token → refused.

### A11.6 The pair preview shows nothing of the other company (Sec M-1, F10)

`PairSide` for the **other** company answers only `company_name`, `title_kind` and `fits` (true when the amount fits what is open there); never its amount, open amount or description. The amount shown is the request's. The `422 settlement_exceeds_installment` "… na outra companhia." stays figure-free. The pair use case writes **only** `kind = 'not_charged'` until #131's encontro slice adds `offset` (F10). (Fragment changed in place.)

### A11.7 Who sees the reason (Sec L-2, L-3; Z-4)

- **Superseded by A12.3** (the user's Z-4 answer): the reason is answered to whoever can read the title.
- **Audit paths (L-3):** `personal_fields` of `finance.title.not_charged`, `_reverse`, `finance.intercompany_settlement.create`/`.reverse`: `/reason`, `/reversal_reason`, `/title/description`, `/partner_name`; `read_permission` = `shareholder_account:read` when the title's partner is a sócio. NC-16 asserts each path.

### A11.8 Small items (DBA F9; CR 2, 4, 6, 7, 9)

- **I-K8 (F9):** the developer runs, read-only, a count of negative partner balances per product category in production (through DevOps, output outside the repository) and attaches the counts to the PR. The sócio's position shows any category; a product with no reference price answers `grain_value_missing: true` for that line.
- **Commission (CR 2):** default Z-5 (a): a not-charged sale, `sale_allocation` or fixation receivable leaves its commission as it is; test that registering and reversing a not-charged amount change no commission. With Z-5 (b): the N1b use case also writes a proportional commission reversal (R2 §9.2 mechanics) and, if paid, a broker-debit proposal; a test per case.
- **Fragment (CR 4):** `reason` `maxLength: 200` (W-9 may set 500).
- **Texts (CR 6):** `not_charged_origin_excluded`: "Esta conta não pode deixar de ser cobrada (folha de pagamento ou guia de impostos)." (proposed). **For the PO:** rename `waiver` → `not_charged` in the spec's N1/N2 rows.
- **`finance_offset_reverse` (CR 7)** is a new operation (ADR 0042 D2.6 was never built); class `closed`, label "Estornar compensação ou não cobrado".
- **Slices split (CR 9):** N1b → **N1b1** (preview, register, reverse, HMAC token, audit; 1 d) and **N1b2** (A11.2 origin guards with their tests, export; 1 d); N1c → **N1c** (title fields, status per W-8, filter, category and expense reports; 1 d) and the sócio's position block moves to **N6**.

### A11.9 Finding → change

| Finding | Change |
|---|---|
| DBA F1 | A11.1 shared guard function, set parsing, every-order NC-15 |
| DBA F2, CR 1 | A11.1 names; Q-A note (names, not meaning) |
| DBA F3 | A11.2 predicate and path table, NC-8 per path |
| DBA F4 | A11.3 reader table and test |
| DBA F5, CR 5, Sec I-2 | A11.1 control characters and Unicode-space test |
| DBA F6, Sec I-1 | A11.4 lock orders and versions |
| DBA F7 | A11.1 `title_reversed` added by R2 1-0b |
| DBA F8 | A11.1 W-9 = 500 recorded as a widening |
| DBA F9 | A11.8 I-K8 count; any category; `grain_value_missing` |
| DBA F10 | A11.6 pair writes `not_charged` only |
| CR 2 | Z-5; A11.8 commission default and tests |
| CR 3, Sec L-1 | A11.5 HMAC token; NC-13 |
| CR 4 | fragment `maxLength: 200` |
| CR 6 | A11.3 export type; A11.8 text; PO rename note |
| CR 7 | A11.8; fragment |
| CR 8 | A11.1; ADR 0043 §9.1, §9.2, §9.3 edited in place |
| CR 9 | A11.8 slice split; table A9 reads with it |
| Sec M-1 | A11.6; A3.1 W-3 (b) reworded in place; Z-2 consequence; fragment |
| Sec L-2 | A11.7; Z-4 widened |
| Sec L-3 | A11.7 audit paths; NC-16 |
| Sec L-4 | A11.4 date floor |

### A11.11 Round 2 (DBA G1, G2; CR R-1..R-4; Security N-1, N-2)

- **G1, the guard parses the real catalog text.** `pg_get_constraintdef` answers `CHECK ((purpose = ANY (ARRAY['barter'::text, 'encontro'::text, ...])))`, not the `IN (...)` written in the migration. `finance.assert_offsets_checks_known()` extracts the array literal, strips `::text` and the quotes, and compares the resulting set. NC-15 asserts the parse **on the real catalog text** read back from a migrated database (not on a string in the test).
- **G1, the Unicode space class** in `offsets_not_charged_reason_check` is fixed at build against the production database's encoding and collation (UTF8; the DBA checks `[[:space:]]` there) and written as explicit code points (`\u00a0`, `\u2000`–`\u200b`, `\u3000` with `[[:space:]]`); the NC-4 test runs on the same collation as production.
- **G2 = CR R-1:** amounts as A11.10 says (changed in place): `open_amount` from installments; the three display fields; `reversed_amount` added with R2.
- **CR R-2:** A11.3's commission row says commissions are earned at delivery (changed in place).
- **CR R-3, migration versions.** B3's migrations carry fixed versions (`20261211120000`, `…120100`, `…130000`, `…130100`), lower than N1a's (assigned at build, after `main`). Two options, the B3/R2 integration task picks one and states it in its PR: (1) keep them: `sqlx migrate` applies a pending migration whose version is lower than the latest applied one only when it is not marked as missing out of order; the integration test of the R2 branch, run on a database already migrated with N1a, proves it applies them (and fails the build if not); or (2) **re-version** B3's migrations above N1a's when the R2 branch merges `main` (they have never run in production). **Recommendation: (2)**, which leaves no doubt; ADR 0043 §9.3's order already places B3 after N1a/N2a.
- **CR R-4, `fits` under W-3 (b).** With (b), a creditor owner who doesn't own the other company could learn the other side's open amount by repeating previews with different amounts. So under (b): `fits` is answered **only to an owner of both companies**; for anyone else the preview answers `fits: null` and the register refuses an amount above the other side's open amount with the figure-free 422. The previews of the pair route are also limited (10 per minute per actor, the app's existing rate-limit layer). Under (a) every caller already owns both, so nothing changes. Z-2's text carries this consequence.
- **Security N-1 (note):** today the two mirrors of a #78 pair always have the same amount and settlements, because only the pair writes both. **Any future path that settles one mirror alone needs a security review** before it is built (it would make the two sides diverge and `fits` informative).
- **Security N-2:** the fragment's examples use an opaque base64url `preview_token`; `can_not_charge_pair` is resolved **once per distinct other company** in a list or detail answer (one owner lookup per company, cached for the request), never once per row.

### A11.10 Designer's contract gaps (`agent/ux-waive` @ `8cb05532`, not-charged-dialog §9, not-charged-pair §8; fragment changed in place)

- `settlements[]` flags each row `not_charged` (and answers `offset_purpose`), so "Baixas" lists money only; `installments[]` answers `not_charged` per installment.
- **Amounts (round 2, DBA G2 = CR R-1):** `open_amount` = Σ over installments of (`amount` − `settled`), where `installments.settled` includes **every** live settlement (money, "Não cobrar" and, once R2 exists, `reversal`); this is today's stored truth and every reader of "open" keeps it. `settled_amount` (money only: payment, intercompany, barter, encontro, `transaction_link`), `not_charged_amount` and, from R2's 1-0b, `reversed_amount` are **display fields** that split the settled total; per installment the same (`open` = `amount` − `settled`; `settled_money`, `not_charged`, `reversed` for display). A test on a reversed title (R2) and on a partly not-charged one checks `open_amount` against Σ installments and that the three display fields add up to the settled total.
- List items answer `version`, `settled_amount` and `not_charged_amount`.
- Status filter: a title closed only by "Não cobrar" is `status=not_charged` with W-8 (a) (not in `settled`), `status=settled` with W-8 (b); `not_charged=true` finds it either way.
- `not_charged[]` answers `intercompany_settlement_id` and the purpose `intercompany_not_charged`.
- `can_not_charge` and `can_not_charge_pair` (booleans, computed for the caller now; the pair one only on an open inter-company title, from the W-3 policy) let the screen hide the actions (AC-2, AC-13); the server still checks on every write.

## A12. Revision 3: the user's answers (2026-12-14, night, 4) (wins over every earlier section)

Source: `docs/delivery/decisions.md` on `agent/delivery-1210`, "2026-12-14 (night, 4) — #140 Z-answers". DBA, Code Reviewer and QA [Security] re-check only this section and the fragment's matching changes.

### A12.1 Fixed choices (Z-1, Z-2, Z-3, item 6)

- **W-2 (a):** `creditor_forgave` is in. N1a's `generalize_offsets` writes `offsets_purpose_check` with `('barter','encontro','not_charged','creditor_forgave')`; A2.1's payable branch and the expense report's `forgiven` block are built in N1; `not_charged_receivable_only` is withdrawn.
- **W-3 (a):** `PairNotChargedPolicy::OwnerOfBoth` only; the (b) variant, its `fits: null` and its preview rate limit (A11.11 CR R-4) are withdrawn: every caller owns both, so `fits` is always a boolean. The consequence stays known to the user (no reversal after an ownership split).
- **W-8 (a):** status `not_charged` ("Não cobrado") for a title closed only by "Não cobrar"; mixed closings are `settled` with the badge.
- **W-9:** `REASON_MAX` = **200**, final; the CHECKs keep 200; the 500 variants of A6/A11.1 are withdrawn (the shared guard still accepts only 200).
- **Item 6 (screen):** the dialog prefills the amount with the title's open amount (from the preview's `title.open_amount`) with a "Tudo" button, and leaves the date empty with a "Hoje" button. The API is unchanged: `amount` and `settled_on` stay required in the body.

### A12.2 The commission, chosen at the moment (Z-5)

- **Request:** `reverse_commission: boolean` (default `false`) on the preview and the register, accepted only when the title has a live commission. "The title's commission" = the live commission(s) whose origin is the title's origin (R2 rule (a): a `sale` title → the sale's commission; a `sale_allocation` title → the part's commission; legacy `sale` titles through R2's (S) links). A manual, fee, service or fixation title has none, and `reverse_commission: true` on it answers `invalid`. The dialog asks "Estornar a comissão também?" with "Não" preselected; the preview says `commission.present`.
- **`true`:** in the **same transaction** as the "Não cobrar", the commission is reversed **in full** (the question is yes/no; the preview shows the figure), with R2's mechanics (§9.2, §12, §13.1 option 1, §13.2 option 1, §14.4):
  - one `finance.commission_reversals` row (`reason_code` **`not_charged`**, a value added to `commission_reversals_reason_check` by content, a widening; `reason` = the "Não cobrar" reason), the commission's status `reversed`;
  - the broker's brokerage payable **shrinks in place, audited** (`amount_before`/`amount_after`), never below what is settled on it;
  - the part already paid above that floor becomes a **`broker_debit_proposals`** row, shown in the preview, confirmed or declined later by the member (R2 §10.3, §12.3), never applied automatically.
- **Preview answer:** `commission: { present, commissions: [{ commission_id, broker_name, value, paid }], payable: { title_id, amount_before, amount_after, settled }, broker_debit_proposed }` (all null/empty when `present` is false or `reverse_commission` is false, except `present` and the commissions list).
- **Token:** the HMAC (A11.5) also binds `reverse_commission` and the commission figures (value, payable amount, settled), so a changed commission answers 409 `preview_stale`.
- **Undoing the "Não cobrar" never restores the commission.** A commission reversal is final (R2: a reversed commission never reopens). The reverse dialog says so ("A comissão estornada junto com o Não cobrado continua estornada.", approved 2026-12-15, NC-24). If the owner wants to pay the broker again, it is a new payable to the broker, launched by hand. Proposal for the user only if they object: a later "relançar comissão" action.
- **Audit:** the "Não cobrar" record carries the commission reversal, the payable's before/after and the broker-debit proposal.
- **Dependency and order.** These mechanics (tables `commission_reversals`, `broker_debit_proposals`, the `reversed` status and its index swap, `Book::json`'s payable before/after) are R2's step 3, slice **1-0c1** (ADR 0043 §9.1), which ships only in the R2 release. N1 ships **before** R2 (the urgent items between the companies are manual titles, with no commission). So:
  - **N1 refuses "Não cobrar" on a title that has a live commission**, 422 `not_charged_commission_pending` ("Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.", approved by the user 2026-12-17, version (A)), so the user's choice is never skipped silently; `reverse_commission` is not accepted yet (`deny_unknown_fields`).
  - **New slice N1d** (finance lane, ½ day, after 1-0c1 is on `main`): accept `reverse_commission`, the preview's commission block, the token binding, the widening `not_charged` of `commission_reversals_reason_check`, the tests; lifts the 422.
  - Rejected: a minimal commission-reversal path in N1. It would duplicate R2's tables and its approved status and index changes ahead of the R2 dry run the user requires.
- **Tests:** "Não" → commission unchanged; "Sim" with an unpaid commission → reversal, payable shrinks, no proposal; "Sim" with a paid commission → payable at its settled floor, proposal of the excess shown in the preview and written; reversing the "Não cobrar" → commission still reversed; token changed `reverse_commission` → 409; before N1d, a title with a commission → 422 `not_charged_commission_pending`.

### A12.3 Who sees the reason (Z-4; replaces A11.7's first bullet)

- **Screens and API:** `not_charged[].reason` and `reversed.reason` are answered to whoever can read the title (`title:read`, owner always), like the title's description. No other gate.
- **Audit:** `gateways-and-audit.md` requires every free text a user types to be in `personal_fields` (that is what anonymization at a partner's purge uses), so `/reason`, `/reversal_reason`, `/title/description` and `/partner_name` **stay** in `personal_fields`, and the record sets **`read_permission` = `title:read`**: an audit reader with `title:read` (and the owner) sees the reason; one with only `change_record:read` sees `"[restricted]"`, exactly as for whoever can't read the title on the screen. The sócio-specific `shareholder_account:read` of A11.7 is withdrawn.
- **Logs:** the reason is never written to application logs or traces (it is free text); spans carry the title id and the amount only. A test checks the use case's log output has no reason.
- **Assistant (reads):** the reason passes to the assistant through `finance_title_get`/`list` like the description, under the existing privacy filter (employee data dropped; a payroll title never reaches it, M-6 of ADR 0043).

### A12.4 The assistant may build the preview, never apply (Z-4)

- `finance_title_not_charged_preview` becomes an **allow-listed POST with class `full_read`** (it writes nothing), label "Prévia de não cobrar". The API checks the **actor** is an owner of the active company (the assistant acts as the member; a non-owner member's connection gets 403, as on the screen); the answer goes through the MCP privacy filter (employee and payroll data never pass). (No enricher: A12.7.)
- **No token on an assistant connection.** A request carrying `assistant_connection_id` gets the preview with **`preview_token: null`**. The token (A11.5) also binds the **channel** (`session`), and the register refuses (409 `preview_stale`) any token whose channel is not `session`, and refuses outright (403) any request with an `assistant_connection_id`. So nothing the assistant receives can be used to apply.
- `finance_title_not_charged_register`, `finance_offset_reverse`, and every pair route (preview included) stay **`closed`**. Only the owner applies, on the screen.
- Tests: the assistant's preview answers `preview_token: null`; a session token replayed with an assistant connection → 403; a non-owner's connection → 403 on the preview; the preview's answer never carries employee data.

### A12.5 Slices after the answers

N1a, N1b1, N1b2, N1c as A9/A11.8 (with `creditor_forgave`, status `not_charged`, 200); **N1d** (A12.2, after R2's 1-0c1); N1-I also classes `finance_title_not_charged_preview` as `full_read` with its enricher (½ day more in N1-I, mcp tests of A12.4).

### A12.6 Delta → change

| Delta | Where |
|---|---|
| Z-1 W-2 (a) | A12.1; purpose list; `not_charged_receivable_only` withdrawn; fragment |
| Z-2 W-3 (a) | A12.1; (b) policy, `fits: null` and rate limit withdrawn; fragment |
| Z-3 status, 10–200 | A12.1; fragment |
| Z-4 reason visibility | A12.3: `title:read`; audit `read_permission = title:read`; no logs; fragment |
| Z-4 assistant preview | A12.4: `full_read` preview, owner check on the actor, privacy filter, no token on the assistant channel; fragment |
| Z-5 commission per action | A12.2: `reverse_commission`, R2 mechanics, preview block, token binding, no automatic restore, N1d after 1-0c1, 422 until then; fragment |
| Item 6 | A12.1 (screen only) |

### A12.7 Re-check fixes on `c5eee516` (DBA H1–H3, CR 1–3, Security L-1–L-3)

- **No enricher on the preview (CR 1).** `finance_title_not_charged_preview` is `full_read` and has **no enricher** (the mcp generic test keeps "enricher ⇔ `write_s`"). Its answer already names the item, the partner and the figures, and passes the privacy filter. A12.4's "its enricher shows…" is withdrawn; A12.5's extra half day in N1-I is only the class line and the mcp tests.
- **Other titles with a commission (CR 2).** A12.2 covers `sale` and `sale_allocation` receivables only. A **purchase payable** whose purchase has a commission (commission origin `purchase`, reachable now that `creditor_forgave` is in) and a **fixation receivable** that feeds "a fixar" parts with commissions are **refused in N1 and in N1d** with 422 `not_charged_commission_pending` until a later design covers them; one test each.
- **Item 6 prefill (CR 3).** The dialog prefills the amount from the **title read's** `open_amount` when it opens, not from the preview.
- **N1d lock order (DBA H1, Security L-3).** One order, R2 §14.4's: (1) read the title's commission(s) and the broker payable id **unlocked**; (2) lock the receivable and the broker payable `FOR UPDATE` together in **global id order**; (3) lock the commission rows `FOR UPDATE` in id order; (4) re-read everything under the locks (a broker payable that changed since step 1 → 409 `conflict`); (5) recompute and compare the HMAC token **after** all locks. Security L-3's proposed "title → commission → payable" is replaced by this order, which matches every other path that writes commissions and brokerage payables (no cycle). Concurrency test: a "Não cobrar" with `reverse_commission` and a settlement of the same broker payable, run together many times: one 409 or both valid, the payable never below its settled amount.
- **Token binding (Security L-3).** The token binds `commission.present`, every `commission_id` with its status, and the broker payable's `title_id` and `version`, **also when `reverse_commission` is false** (a commission reversed by another path after the preview → 409 `preview_stale`; test).
- **Widening (DBA H2).** `commission_reversals_reason_check` gains `not_charged` **by content**, through the shared guard pattern (A11.1: the guard function gains this CHECK's known texts), `NOT VALID` → `VALIDATE`; the down refuses while a `not_charged` row exists; the migration is versioned after 1-0c1's.
- **Link to the "Não cobrar" (DBA H3).** `finance.commission_reversals` gains a nullable `offset_id` with a composite FK `(offset_id, company_id)` → `offsets (id, company_id)` and `CHECK ((reason_code = 'not_charged') = (offset_id IS NOT NULL))` (a new column with a CHECK naming it; every existing row has another reason and `NULL`), added in N1d's migration. Test: a later part end or sale cancel finds the commission already reversed by a "Não cobrar" and skips it (no second reversal, no error).
- **No free text in the commission reversal (Security L-1).** `commission_reversals.reason` stores a **system text** ("Não cobrado na conta {número}", approved by the user 2026-12-17); the user's free text lives only on the offset (`offsets.reason`), with A12.3's audience. Test: the commission reversal row and its audit carry no user text.
- **N1d as built (2026-12-29).** The titles have no number, so the system text is "Não cobrado" and `offset_id` tells which "Não cobrar" it was. The locks are the unit of work's (optimistic version of the bill and of the broker's payable at the commit) instead of `FOR UPDATE`: a change in between answers 409. The question is asked in step 2, where the preview already knows whether there is a commission.
- **Channel from the Actor only (Security L-2).** `channel` and `assistant_connection_id` are read only from the authenticated `Actor`, never from body, query or header; the bodies stay `deny_unknown_fields`. Test: a body or query with `channel` or `assistant_connection_id` → 400/422 `invalid`, and a forged header changes nothing.
- **W-12 (pending the user):** reversing a "Não cobrar" never restores a reversed commission stays the recommendation (A12.2).

## A13. Revision 4 (2026-12-15 night): Q-4 (não cobrar) and NC-19 (wins over every earlier section)

Source: the user's answer through the Maestro, 2026-12-15 night ("aceito as recomendações", Lauro), recorded with ADR 0048 Revision 6 (`docs/adr/0048-encontro-de-contas.md` on `agent/arch-offset`, D9.1 and D9.2).

### A13.1 "Não cobrar" reasons on a partner's data-deletion request (Q-4 (não cobrar) = yes)

- When `party` publishes `PartnerPurged` for a partner of company C, the `reason` and, when set, the `reversal_reason` of every `not_charged` and `creditor_forgave` offset of company C whose title carries that partner become the fixed text **"Removido a pedido do titular"** (28 characters: passes `offsets_not_charged_reason_check`'s minimum of 10 after trim and the 200 maximum). Amounts, dates, `created_by`, `reversed_by` and `deleted_at` are kept (legal retention). Reversed offsets and removed titles are included; a NULL `reversal_reason` stays NULL. `intercompany_not_charged` has no partner and is untouched. A reversal of a "Não cobrar" whose partner is purged stores the fixed text in `reversal_reason` and in the audit `after`, never the typed text (as ADR 0048 D3.1).
- **Mechanism: ADR 0048 D9.1, reused, nothing parallel.** The transaction-local bypass `finance.anonymizing_partner = '<company_id>:<partner_id>:<txid>'`, set only by `finance.authorize_partner_anonymization(p_company_id uuid, p_partner_id uuid)` (built by ADR 0048 E8, `REVOKE EXECUTE FROM PUBLIC`); the same subscriber (its `UPDATE` widened to `purpose IN ('encontro','not_charged','creditor_forgave')`, the skip-done clause and the `FOR UPDATE` lock kept); the audit record `finance.partner_purged` (counts per purpose, no text); the grep tests.
- **Guard.** The "Não cobrar" rows have no write-once guard today. N1e adds `finance.guard_not_charged_offset()` on `finance.offsets` `BEFORE UPDATE OR DELETE … WHEN (OLD.purpose IN ('not_charged','creditor_forgave') OR NEW.purpose IN ('not_charged','creditor_forgave'))`:
  - no purpose change;
  - an `UPDATE` either sets `deleted_at`, `reversed_by`, `reversal_reason` together once from NULL (exactly what A2.4's reverse writes), or is the anonymization (only `reason`/`reversal_reason`, only to the fixed text, only with the bypass value matching `OLD.company_id` and a partner one of the row's titles carries, looked up ignoring `deleted_at`);
  - `DELETE` only under `purge_authorized`;
  - on settlements of these offsets, only `deleted_at` NULL → set.
- **Slice: N1e** (finance lane, `Owns: finance`, ½ day, top tier), the #140 lane's own slice, **run after ADR 0048 E8 and E3b** (it needs E8's authorization function and subscriber, and E3b's origin and purge paths; E8 touches only `encontro` rows; A13.4 SEC-I1). Reviews: Database Architect and QA [Security] (bypass, guard), Code Reviewer, backend-qa.
- **Tests (NC-20):**
  - both purposes replaced, reversed rows and removed titles included, NULL `reversal_reason` kept;
  - another partner, another company and `intercompany_not_charged` untouched;
  - the guard refuses the `UPDATE` without the setting, with a session-level `SET` holding another txid, with another transaction's value, with another company's or partner's id, with any other text, or touching any other column;
  - `DELETE` outside the company purge refused;
  - A2.4's reverse works under the guard;
  - a second run changes nothing;
  - the audit record has counts and no text.
- `crates/finance/docs/integration.md` ("Personal data on a partner's purge") gains the exception for the encontro and "Não cobrar" reasons (the PO's doc change, with ADR 0048 E8's).

### A13.2 NC-19: the origin text

The refusal when an origin operation is undone under a live "Não cobrar" (A2.5 D2.7, A11.2) is **"Estorne o Não cobrado antes."** (user, 2026-12-15 night, the voice rule "antes"), replacing the proposed "Estorne o Não cobrado antes."; changed in place in A2.5 and A11.2.

### A13.3 Shared key

`offsets_id_company_key` (`UNIQUE (id, company_id)` on `finance.offsets`), which N1d's `commission_reversals` composite FK (A12.7, DBA H3) needs, was approved by the user as Q-24 (encontro) (2026-12-15 night). One owner across ADR 0047's ledger FK, ADR 0048 E3d and N1d: whichever slice lands first adds it, guarded by content; the others check it and add nothing.

### A13.4 Round 4 notes (DBA and QA [Security] APPROVED on `fe9c3776`; text only, wins over A13.1–A13.3)

- **SEC-L1, N1e changes N1b1's use cases.**
  - The register (`POST /titles/{id}/not-charged` and its preview) refuses a title whose partner is purged, with the same check as ADR 0048 D2.2 step 7a (`PartnerDirectory::exists(company_id, partner_id)` false): 422 `not_charged_partner_purged`, "Os dados deste parceiro foram excluídos a pedido do titular; não é possível deixar de cobrar esta conta." (proposed).
  - The reverse (`POST /offsets/{id}/reverse`) of a "Não cobrar" whose partner is purged validates the typed reason, then stores **"Removido a pedido do titular"** in `reversal_reason` and in the audit record's `after`, never the typed text.
  - Both are NC-20 tests.
- **SEC-L2 and DBA-L3, the settlements-side guard.**
  - N1e does **not** add a second settlements trigger. It extends ADR 0048 E2a's single settlements guard function to the two purposes: one offset lookup, one place.
  - It compares by value, `to_jsonb(NEW) - 'deleted_at' = to_jsonb(OLD) - 'deleted_at'`, never with `UPDATE OF` columns, because N1b1's unit of work rewrites unchanged columns (`unit_of_work.rs:638`).
  - On `DELETE` it checks `purge_authorized(OLD.company_id)` first, and it returns at once when the offset row is gone (purge order).
- **SEC-L3 / K-13, the audit copy.**
  - The reasons stay in `personal_fields` (`/reason`, `/reversal_reason`) with `read_permission = title:read` (A12.3 unchanged).
  - The audit copy is anonymized on `PartnerPurged` by the `audit` module (already built for N1b1's records, whose `subject_ids` carry the partner).
  - N1e's row replacement and the audit anonymization are two independent effects of the same event.
  - NC-20 adds a test: after `PartnerPurged`, the `finance.title.not_charged` and `_reverse` records of that partner show no typed reason.
- **SEC-I1, ordering.** N1e runs **after ADR 0048 E3b**, not just after E8 (A13.1 changed in place). That way no path reaches the new guard before E3b's origin and purge refusals exist, and the 500 the guard would raise in between is never possible.
- **DBA-L1:** N1d's down leaves `offsets_id_company_key` in place (other foreign keys use it).
- **DBA-L2, N1d's storage.**
  - Index `commission_reversals (offset_id, company_id) WHERE offset_id IS NOT NULL`.
  - `PURGE_ORDER` deletes `commission_reversals` before `offsets` (test).
  - N1d's `CHECK ((reason_code = 'not_charged') = (offset_id IS NOT NULL))` is added `NOT VALID`, then a `DO` proof, then `VALIDATE` in its own migration.
- **DBA-L4:** when N1e is built, the developer greps every `UPDATE` on `finance.offsets` and `finance.settlements` once more, and lists each one with the guard branch that allows it (PR body).
- **Single-title purge gap (DBA).** `title_has_offset_history` (ADR 0048 D3.4: a title with any non-barter offset settlement, live or reversed, can't be purged alone) is being fixed in **N1b1** now. ADR 0048 E3b **reuses** it, only adding the encontro's text and tests; it does not build it again.

## A14. Revision 5 (2026-12-16): the expense report's `forgiven` block (additive)

A2.6, A11.3 and A12.1 put a block `forgiven` ("Perdoado pelo credor") in the expense report in N1, apart from `paid`/`offset_paid`, with comparisons; its shape was not written. N1c (`agent/n1b2` @ `68d0521e`) already leaves `creditor_forgave` and `not_charged` out of `paid` and `offset_paid`. This section is the shape; it follows the report's existing structure (`crates/finance/docs/expense-report.md`, ADR 0020) and changes none of its figures.

### A14.1 What it counts

- **Purpose `creditor_forgave` only.** `not_charged` is receivable-only (A2.1), and the report reads payables only, so it can never appear. **`intercompany_not_charged` is out:** its titles are in the inter-company categories, which the report leaves out entirely with every settlement (ADR 0020 D1-6, ADR 0025; A3.3: the pair changes no report). The query names the purpose with `=`, never by exclusion, so a future purpose never falls in by accident.
- **Rows:** the same as `paid`'s settlements statement: live settlements (`deleted_at IS NULL`) of live payables of the company in an `expense` category, whose offset is live with `purpose = 'creditor_forgave'`. A reversed "Não cobrar" (A2.4) disappears from every period, as a removed payment disappears from `paid`.
- **Amount:** `amount + interest − discount`, the same expression as `paid` (offsets carry no interest or discount, so it is the forgiven amount).
- **Date:** the settlement's `settled_on` (the date the owner gave in A2.2), against the same ranges as `paid`.
- **Fixed order (ADR 0020 D1-6), unchanged:** payroll first, then the outside categories by `system_key`, then the inter-company categories out, then the visible categories. Each forgiven amount lands in the same bucket its payable's `paid` would.

### A14.2 Periods and comparisons

- `period`, `previous`, `year_before` and `compared_until` are the report's own (`ExpensePeriods`, one set for the whole answer): no second period computation. When the period includes today, each comparison is cut to `compared_until` the same way.
- Comparisons exist for `forgiven` as for `paid`: `previous_forgiven` and `year_before_forgiven`. There is **no `due`** in the block: `due` counts installments by `due_on` paid or not, so a forgiven installment is already in `due` and stays there (D-8: the expense itself doesn't change).

### A14.3 How it is read (no new scan)

- The settlements statement keeps one scan per range (D3-3). The purpose filter moves from `WHERE` into the sums: `paid` and `offset_paid` get `FILTER (WHERE o.purpose IS DISTINCT FROM 'creditor_forgave' AND o.purpose IS DISTINCT FROM 'not_charged')` (`offset_paid` keeps `s.kind = 'offset'` too), and a new column `forgiven` = `COALESCE(SUM(s.amount + s.interest − s.discount) FILTER (WHERE o.purpose = 'creditor_forgave'), 0)`. `ExpenseLine` gains `forgiven: i64`; the fake repository likewise.
- **No other figure changes.** A line that has only `forgiven` has `paid = 0`: `ExpenseAmounts::is_zero` keeps ignoring `forgiven`, so it adds no row to `categories`, `outside`, or `suppliers` (whose `paid > 0` filter and `previous_paid` sums are unchanged). The identities `total = Σ categories + personnel` and `Σ top + none + others = total − personnel` stay exact. The category ids of forgiven lines join the one `find_many` already made.

### A14.4 The shape

A new field of `data`, **after `outside`, before `suppliers`**, `#[schema(required = true)]`:

```text
forgiven: {
  total:      ForgivenAmounts,                // Σ categories + personnel when not null; never outside
  categories: [ForgivenCategory],             // visible categories with any non-zero figure
  personnel:  ForgivenAmounts | null,         // same gate as the report's personnel
  outside: {
    grain_purchase: ForgivenAmounts | null,   // null at zero; never in total
    withheld_taxes: ForgivenAmounts | null
  }
} | null

ForgivenAmounts  = { forgiven: i64, previous_forgiven: i64, year_before_forgiven: i64 }   // cents
ForgivenCategory = { category_id: Uuid, category_name: String, removed: bool,
                     forgiven: i64, previous_forgiven: i64, year_before_forgiven: i64 }
```

- **`null`** when every figure the actor may see (visible categories, `personnel` when allowed, both outside lines) is zero in the period and both comparisons. So a company that never used "Perdoado pelo credor" gets `null`, and the screen shows nothing.
- **`categories`:** one row per visible expense category with any non-zero `forgiven`, `previous_forgiven` or `year_before_forgiven`, removed ones included (`removed: true`), by `forgiven` descending, then name, then id (the report's own order on its own figure).
- **`personnel`:** only when `actor.has(PAYROLL_SUMMARY_READ) || actor.has(PAYROLL_READ)`, as the report's `personnel` (no forgiven payroll amount in any other field otherwise, and not in `total`). Zero amounts give `{0,0,0}` when allowed, as the report's `personnel` does.
- **`outside`:** the same two lines as the report's `outside`, each `null` at zero, never in `total`.
- **No suppliers** in the block (no per-payee ranking of forgiven amounts); suppliers stay `paid` only.
- **Gate and audit:** the report's own (owner or `finance_report:read`; reads, no audit). No reason or free text is in the block (amounts only), so A12.3 doesn't apply. The assistant reads it through `finance_expense_report_get` (class `read`) with the rest of the answer.

### A14.5 pt-BR labels (proposed, except the block's name)

- Block title: **"Perdoado pelo credor"** (A1, K-2: the approved name of `creditor_forgave`).
- The columns reuse the report's existing labels for the period and the two comparisons; the block's help line, proposed: "Contas a pagar que o credor perdoou. Não entram em Pago nem no total." The UX designer fixes the screen placement and texts (frontend `expense-report` spec), the user approves them.

### A14.6 Tests (NC-11 extended)

- A payable partly paid and partly forgiven: `paid` has the payment only; `forgiven` has the forgiven part in its category; `total.paid` and `suppliers` unchanged by the forgiven part.
- A payable only forgiven: no row in `categories`, no supplier, one row in `forgiven.categories`.
- Comparison: a forgiveness dated in the previous range and one dated a year before land in `previous_forgiven` and `year_before_forgiven`; with the period including today, one after the cut day is not counted.
- Reversed "Não cobrar" → absent from every figure.
- Payroll forgiven: in `forgiven.personnel` with the permission; without it, `forgiven.personnel` is `null`, the amount is in no field, and `forgiven` is `null` when it was the only one.
- Grain purchase forgiven: in `forgiven.outside.grain_purchase`, not in `forgiven.total`.
- Inter-company pair "Não cobrar": no figure anywhere in the report.
- Nothing forgiven → `forgiven: null`.

### A14.7 Slice

**N1c-F** (finance lane, `Owns: finance`, ½ day, fast tier: follows the report's pattern): A14.3 to A14.6 on top of N1c, plus `expense-report.md` (the `forgiven` block in the Usecase section) and `openapi.json` regenerated by the integration task. Frontend: the block in the expense report screen after the designer's spec.

### A14.8 The export label "Estorno" (`reversal`)

"Estorno" for `baixas.csv` and `compensacoes.csv` (purpose `reversal`) comes from ADR 0042 D2.R item 7 (`agent/adr0042r`), an Architect's text: **it is not an approved label.** No user or PO approval of it is recorded (`docs/delivery/decisions.md`, the specs), unlike "Não cobrado", "Perdoado pelo credor" and "Não cobrado entre companhias" (A1, K-2). It is a **placeholder**, like `ledger`'s "Conta corrente de sócios", and today it is unreachable: no `reversal` row can exist until R2's 1-0a widens `offsets_purpose_check`. The user kept it provisional until R2 (2026-12-17). The R2 PO confirms it (or the user picks another) before R2's release; `titles-and-settlements.md` and `integration.md` should then say "(placeholder until R2)" in the meantime — a doc change for the PO, no code change (the exhaustive match stays).

## A15. N1-I integration questions (2026-12-16, on `agent/int-n1` @ `3ca09f8c`)

### A15.1 The assistant's preview is not reachable in N1 (option (a))

- **Finding.** The MCP server offers as tools only `GET` reads from the embedded `openapi.json`; a `full_read` that is a `POST` runs only through an enricher (`mcp/src/enrichers.rs` `PREVIEW_ONLY`). A12.7 removed the enricher, so `finance_title_not_charged_preview` is classed `full_read` but no tool reaches it.
- **Decision: (a).** In N1 the assistant does **not** get the "Não cobrar" preview. N1-I keeps what it built: `assistant-operations.txt` line `full_read`, label "Prévia de não cobrar", the id in `PREVIEW_ONLY` (as `finance_service_statement_preview` and the others), and every API-side rule of A12.4 (owner check on the actor, `preview_token: null` on an assistant connection, 403 on a register with `assistant_connection_id`, privacy filter). Those API tests stay: they guard the route whatever client calls it. No MCP code changes in N1.
- **Why not (b) now.** Offering `POST` reads as tools is a change to the MCP catalog for every connection (scope checks, body validation, the generic catalog test "the catalog equals the file", the enricher rule). It deserves its own design and security review, and N1 is the urgent path. The user's rule (Z-4: the assistant may build the preview, never apply) is unchanged; only its delivery moves.
- **Follow-up slice N1-M** (½ day, `Owns: mcp` (`backend/mcp/`), backend-dev top tier: assistant scope; reviews: QA [Security], Code Reviewer):
  - a fixed allow-list `POST_READ_TOOLS` in `mcp/src/catalog.rs`, holding `finance_title_not_charged_preview` only; each entry must be class `full_read`, method `POST`, JSON body, and not in `PREVIEW_ONLY` (the id leaves `PREVIEW_ONLY`);
  - offered through the existing `read` tool (and `list_read_operations`) only for a company consented `full`, never `read`; `company_id` required; the body validated against the OpenAPI schema before the call; the answer through the privacy filter;
  - the catalog test widens to: offered = (`GET` reads by class) ∪ `POST_READ_TOOLS`; a test that a `read`-scoped company never sees it, that an `apply_confirmed`/`preview_write` can't name it, and that the answer's `preview_token` is `null` end to end;
  - no other `POST` `full_read` joins the list without its own decision.
- **The user is told** (by the Maestro) that the assistant's "Prévia de não cobrar" arrives with N1-M, after N1; the screen flow is unaffected.

### A15.2 The token key: `AUTH_CODE_SECRET`, confirmed

- **Confirmed.** "The app's existing signing secret" (A11.5) is `AUTH_CODE_SECRET` (`app/src/config.rs`; base64 of ≥ 32 random bytes, checked at startup). The key is `HKDF-SHA256(ikm = AUTH_CODE_SECRET bytes, salt = none, info = "not-charged-preview")`, 32 bytes, exactly as N1-I built it. It is the app's general HMAC secret; `MCP_INTROSPECTION_SECRET` and the `MEDIA_*` secrets belong to other boundaries and are not to be reused.
- The distinct HKDF label separates the preview token from the access codes: neither can be forged from the other. A new use of this secret takes its own label.
- **Rotation:** rotating `AUTH_CODE_SECRET` also invalidates open previews (15 minutes; the owner re-opens the preview, 409 `preview_stale`). Accepted; the ops runbook entry for the secret says so (DevOps, one line).
- The derived key is never logged or exposed in `Debug` (a test on `NotChargedPreviewKey`'s `Debug`, if not already there).
- A11.5's sentence is changed in place to name the secret.

## A16. K-15 and D-34: the withheld-taxes category (2026-12-16; spec `waive-charges.md` §9 on `agent/po-waive` @ `8c517b32`, AC-38 to AC-44)

### A16.1 K-15: no "Não cobrar" in the withheld-taxes category

- The user's rule (2026-12-16, `decisions.md`): "Não cobrar" and "Perdoado pelo credor" are refused on **any** title whose category has system key `withheld_tax`, whatever its origin (a `monthly_withholding` payable was already out by origin; a **manual** payable in that category is now out too). Answer 422 `not_charged_origin_excluded`, the same code and text as the origin exclusions; `can_not_charge` is `false`. Changed in place in A2.1.
- Built on `agent/n1b2` @ `8f05bce9` (`not_charged/mod.rs` `excluded`: category `is_payroll` or `system_key == WithheldTax`). The check reads the category **at the moment of the register and the preview**, under the title's lock, so a title moved into the category after its preview gets the refusal on register (the token's title version already changes; test).
- The reverse (A2.4) is never blocked by the category (AC-39).
- The pair (A3) is not affected: inter-company titles are in the inter-company categories, never in `withheld_tax`.

### A16.2 D-34: the move is allowed and answered with a warning (AC-38, AC-42)

- `PATCH /titles/{id}` (`finance_title_update`) **never refuses** a category change because of a live "Perdoado pelo credor", and takes **no** acknowledgement field (the body stays `deny_unknown_fields`, unchanged). The "Perdoado pelo credor" stays live; status, open amount and every figure are unchanged. Audit unchanged.
- **Chosen shape: a warning entry in the answer**, not a field on the title. A title field would be state read by every `GET`, while the warning is about one change; and it follows the existing pattern of `{ code, …, message }` warnings (`competence_warnings` on purchases, `warnings` on documents). The 200 answer's `data` gains:

```text
data.warnings: [TitleUpdateWarning]          // always present on the update's answer, [] when none

TitleUpdateWarning = {
  code:          "forgiven_moved_to_withheld_tax",
  amount:        i64,      // cents: the live creditor_forgave sum on the title after the update (= its not_charged_amount)
  category_id:   Uuid,     // the new category
  category_name: String,   // its current name
  message:       String    // pt-BR, AC-41's post-save text, proposed:
                           // "Categoria alterada. O valor perdoado pelo credor continua registrado."
}
```

- **Only on the update's answer.** `GET /titles/{id}` and the list keep `TitleDetailData` as today; the update answers a `TitleUpdateData` = `TitleDetailData` + `warnings` (one OpenAPI schema, `allOf`/flatten or a copied struct, the developer's choice; `TitleBody` for the other routes unchanged).
- **When it is emitted** (all true; decided in `UpdateTitleUseCase` from the old and new category, with the live forgiven amount **read right after the commit**, outside the transaction and the title lock: under a concurrent change the figure may be slightly stale; it is informational and nothing is ever refused because of it): the title is a payable; the body changes `category_id`; the old category's system key is **not** `withheld_tax` and the new one's **is**; the title's live `creditor_forgave` amount is above 0 after the update (a fully reversed one gives no warning). An update that keeps the category, a move out (AC-44) or a move between two other categories gives `[]`.
- **M-3 fits without a new shape.** If the user answers M-3 (a), the same list takes a second code, `forgiven_moved_to_payroll` (into a category with `is_payroll` from one without), with the same fields; nothing else changes. The owner's payroll toggle on a category in use (M-3's other path) would need its own warning on the category update's answer, designed then. Under M-3 (b) nothing is added; under (c) it becomes a refusal, a new design.
- **M-1 fits.** The API has no confirmation step under either answer; (a) (recommended) needs nothing more. Under (b) the extra dialog is screen-only (the screen already knows from `not_charged_amount` and `category_system_key`, AC-40), so the contract is the same.
- **M-2 (a) fits (the assistant warns after the change).** The assistant's `finance_title_update` (`write_pt`) runs through `preview_write` / `apply_confirmed`; the warning reaches it only in the update's answer. N1c-W checks that the `apply_confirmed` result shown to the model carries the item's `data.warnings` (code and message). If the generic apply drops the answer's data, the change in `backend/mcp/` (pass `warnings` through, with a test) goes under **Shared changes needed** of N1c-W's report; no other assistant change. M-2 (b) (warning in the preview before confirming) would be an enricher on `finance_title_update` in `mcp`, its own slice with QA [Security], not designed here.

### A16.3 The report mark needs no new field (AC-43)

- **Confirmed.** With K-15 in force, a payable in the `withheld_tax` category never gets a new "Perdoado pelo credor", so every amount in `forgiven.outside.withheld_taxes` (A14.4) comes from a payable forgiven elsewhere and moved later (or the theoretical adoption of a same-named category, which the spec covers). The screen draws the mark and the note **whenever that line is not `null`** (period or a comparison). A14.4's shape is unchanged; no flag is added.
- Rows forgiven **before** K-15 was built in that category cannot exist: N1 has not shipped (no `creditor_forgave` row exists in production), so K-15 is in force from the first row. A test proves the register refuses a manual payable in the category, so the identity holds.
- A move out (AC-44) moves the amount to the new category's bucket by construction (the report reads the category of the moment).
- If M-3 (a) is chosen, the same reasoning does **not** hold for `forgiven.personnel`: a payroll category may hold titles forgiven before the owner toggled it to payroll, and the mark would then mean "forgiven and later in a payroll category", which is still true. So `personnel` also needs no field; the screen marks it whenever it is not `null` and not zero. Decided only if the user answers (a).

### A16.4 Slice N1c-W

**N1c-W** (finance lane, `Owns: finance`, ½ day backend, fast tier: follows existing patterns), **after N1c-F** (A14.7): A16.2 in `UpdateTitleUseCase` and `http/title.rs` (`TitleUpdateData`, `TitleUpdateWarning`), the A16.1 refusal test for a manual payable in the category (K-15, already built: test only if missing), `titles-and-settlements.md` (the warning), `openapi.json` and `schema.ts` regenerated by the integration task, the apply check of A16.2 (M-2). Tests: the move in emits one warning with the live amount; a fully reversed forgiveness, a move out, a move between other categories, an update without category change → `[]`; a receivable never gets it; the update is never refused; audit unchanged. Frontend (½ day, after the designer's texts): AC-40 warning under Categoria, AC-41 post-save text, AC-43 mark and note on screen and print. Reviews: backend-qa, frontend-qa, Code Reviewer.

### A16.5 The user's answers M-1 to M-3 = (a) (2026-12-16, D-35 to D-37; spec on `agent/po-waive` @ `645bba72`, AC-40 to AC-47)

- **M-1 (a), D-35: no confirmation step.** Neither route has an acknowledgement field or a second call; the screen's warning before saving and its "Salvar" (or the toggle's own save) are the confirmation. The API contract of A16.2 is unchanged.
- **M-2 (a), D-36: the assistant warns only after the change.** Checked on `agent/n1b2` @ `8f05bce9`: `apply_confirmed` (`mcp/src/writes.rs`, the generic apply) answers each successful item as `{ index, status: "done", data }`, where `data` is the API answer's `data` after the privacy filter, so `data.warnings` already reaches the model, for `finance_title_update` and `finance_category_update` alike (the legacy `finance_preview_titles` path, `writes.rs:550`, also passes `data`). N1c-W needs **no mcp code**; one **Shared change needed** for the `mcp` owner: `apply_confirmed`'s description gains "Se um item trouxer data.warnings, repita cada message ao membro." with a test that a `done` item carries `data.warnings`. No warning in the preview (M-2 (b) not chosen).
- **M-3 (a), D-37: payroll follows D-34** (A16.6 to A16.8). The note in A16.2's "M-3 fits" bullet is replaced by A16.6 and A16.7.

### A16.6 AC-45: a forgiven payable moved into a payroll category

- `PATCH /titles/{id}` adds a second code to `data.warnings` (A16.2's list, the same fields): **`forgiven_moved_to_payroll`**, emitted when the title is a payable, the body changes `category_id`, the old category has `is_payroll = false` and the new one `is_payroll = true`, and the title's live `creditor_forgave` amount after the update is above 0. `category_id`/`category_name` are the new category's; `message` is the designer's after-save text (AC-41's pattern, proposed).
- A move into a category that is both `withheld_tax` and payroll is impossible today (`withheld_tax` is a system category; the toggle is for expense categories, and the system category's toggle is the owner's like any other). If it happened, both codes are emitted, each once. Never refused; audit unchanged.
- **Confirmed for the screen:** `CategoryData` (list and detail) already carries `is_payroll` and `system_key`, so the screen decides AC-40/AC-45's warning before saving from the title's `not_charged_amount` and the chosen category, with no new read.

### A16.7 AC-46: the owner turns a category with forgiven payables into payroll

- **Before saving: a field on the category detail, not a preview.** `GET /categories/{id}` (`finance_category_get`) gains:

```text
data.forgiven_payables: { count: i64, amount: i64 } | null
```

  - `count`: the category's live payables with a live `creditor_forgave` amount above 0; `amount`: the sum of those live forgiven amounts (cents). Both `0` when there are none.
  - **`null` unless the actor is an owner of the active company** (the toggle is owner-only, `actor.require_owner()` in `category/update.rs`); this keeps forgiven sums from readers with only `category:read`. On an assistant connection the actor is the member (A12.4's rule), so a non-owner's assistant reads `null`.
  - **Only on the detail.** `GET /categories` (list) and the register/update answers keep `CategoryData` without it (no per-row aggregate on the list). The screen's toggle reads the detail when the edit opens (the designer's spec says so).
  - One aggregate query by `(company_id, category_id)` over live settlements of live payables joined to live offsets with `purpose = 'creditor_forgave'`; it reads, never locks.
  - Why not a preview route: a preview is a `POST`, adds a route, an assistant class line and its own tests, and A15.1 showed `POST` reads don't reach the assistant; the toggle is a single owner action whose pre-save figures are a plain read.
- **After saving: a warning on the update's answer.** `PATCH /categories/{id}` (`finance_category_update`) answers `CategoryUpdateData` = `CategoryData` + `warnings: [CategoryUpdateWarning]` (always present, `[]` when none; `GET`, list and register keep `CategoryData`):

```text
CategoryUpdateWarning = {
  code:    "forgiven_category_made_payroll",
  count:   i64,      // as forgiven_payables.count, after the update
  amount:  i64,      // as forgiven_payables.amount, after the update (cents)
  message: String    // pt-BR, the designer's after-save text (proposed)
}
```

  Emitted only when `is_payroll` goes `false` → `true` and `count > 0`, with `count` and `amount` **read right after the commit**, outside the transaction: under a concurrent change (a forgiveness registered or reversed, a title moved) they may be slightly stale; they are informational and nothing is ever refused because of them. Turning it off, a rename, or `count = 0` → `[]`. Never refused; the update's audit is unchanged.
- The assistant: `finance_category_update` is class `write`; an owner's assistant that toggles gets the warning in `data.warnings` through `apply_confirmed` (A16.5), and repeats it (D-36).

### A16.8 AC-47: the "Pessoal" mark needs no new field (confirmed)

- The report's payroll bucket is `origin = 'employee_payment' OR category.is_payroll` (ADR 0020 D1-6). A2.1 refuses "Não cobrar" on both (by origin, and a category with `is_payroll`, `excluded` in `not_charged/mod.rs`), checked at register under the title's lock. So every amount in `forgiven.personnel` comes from a payable forgiven outside payroll and later moved into a payroll category (AC-45) or whose category was later turned payroll (AC-46). The screen draws the mark and the note whenever `forgiven.personnel` is not `null` and any of its three figures is above 0 (it is `{0,0,0}`, not `null`, when allowed and empty: A14.4). Without the payroll permission `personnel` is `null`: no row, no mark, no note. A14.4's shape is unchanged.
- **Withdrawn:** A16.3's last bullet (its reasoning about titles "forgiven before the toggle" is exactly the AC-46 case, covered above).
- A move out of payroll or a toggle turned off takes the amount out of "Pessoal" by construction (AC-44's rule: the report reads the category of the moment).

### A16.9 K-16 and K-15

- **K-16, the category update.** `PATCH /categories/{id}` changes the **name**, and, **owner only, `is_payroll`** on an expense category (`UpdateCategoryBody.is_payroll`, `actor.require_owner()` when it changes; the route's OpenAPI text already says so; `documents.md` describes the toggle). `categories-and-report.md`'s usecase table ("update | owner or `category:update` | only the name") is out of date. Every text in this amendment that says a category update "changes only the name" reads as this rule (spec §9's sentence already does). **Doc fix for the PO** (finance docs owner, one change): `categories-and-report.md`'s `update` row becomes "the name; `is_payroll` (owner only, expense categories) — AC-46's warning on the answer and `forgiven_payables` on the detail (ADR 0042 amendment #140 A16.7)", and `documents.md` links there instead of restating the rule.
- **K-15 confirmed:** A2.1 carries it (changed in place by `b674e940`): any title in the `withheld_tax` category, manual titles included, is refused with 422 `not_charged_origin_excluded`; A16.1 has the details.

### A16.10 N1c-W, updated scope

N1c-W (after N1c-F; `Owns: finance`; backend ½–1 day, fast tier) builds A16.2, A16.6 and A16.7: the two title warning codes, `forgiven_payables` on the category detail (owner only) and `forgiven_category_made_payroll` on the category update, `titles-and-settlements.md` and `categories-and-report.md` (with K-16's row, if the PO hasn't fixed it yet), and lists the `mcp` description line (A16.5) under **Shared changes needed**. Added tests: a move into payroll warns with the live amount; payroll → payroll or out → `[]`; `forgiven_payables` is `null` for a non-owner and `{0,0}` with none; the toggle on with forgiven payables warns with count and sum; off, rename, or none → `[]`; neither route ever refuses; a `done` item of `apply_confirmed` carries `data.warnings` (mcp, in the shared change). Frontend (½–1 day, after the designer): AC-45's and AC-46's pre-save warnings, AC-47's mark and note, print.
