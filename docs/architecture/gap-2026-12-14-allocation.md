# Gap analysis: the request of 2026-12-14 (allocation without duplicated money, ticket split by the assistant, one partner with several CNPJs)

**Author:** Software Architect (read-only analysis, no implementation). **Date:** 2026-12-14 (America/Sao_Paulo).
**Purpose:** let the Product Owner and the Maestro plan the ADR and the slices without rebuilding what exists or is already designed.
**Input:** the user's request of 2026-12-14, pasted to the Maestro ("Spec — Contract allocation without duplicated money, ticket split via assistant, multi-CNPJ partners"). Its parts and items are cited as P1.1 to P1.4, P2, P3, D6.

## Revisions compared

| Ref | Revision | What it holds |
|---|---|---|
| `main` | `3c31c945` | production after today's redeploy: ADR 0037 B1 (`finance.sale_allocations`, backfill, dual write); no split, no per-allocation titles |
| ADR 0037 R2 amendment | `origin/agent/adr0037r2` `6e7bf7ec` | option (S) satellite links, item 9 (reversal instead of removal), commissions, broker debit; accepted 2026-12-12, nothing built |
| I-0 | `origin/agent/i0-shared` `88658f0d` | shared kernel: lock keys `sale_notes`/`purchase_notes`/`purchase_ticket_notes`, error keys `title_id`/`contract_id`/`over_contract`, `FiscalNoteChanged` basis fields |
| B2 | `origin/agent/b2-finance` `6e9a6dd3` | every contract figure reads the active allocations; `complete`, `over_delivered`; offsets FK |
| B3 | `origin/agent/b3-finance` `0b661315` | receivable and commission per allocation (`TitleOrigin`/`CommissionOrigin::SaleAllocation`), origin checks widened |
| B4 | `origin/agent/b4-finance` `a8d5c0bb` + QA `origin/agent/b4qa` `013d6a42` | `PUT /sales/{id}/allocations`, `GET /sales/{id}/allocation-suggestion`, PATCH shortcut on the same engine, `unallocated` filter, legacy-money resolver |
| FE | `origin/agent/fe-split` `656382b0` | sale split editor, purchase split dialog, fixação of a part, note per part, ticket panel (built against MSW) |
| FX1 | `origin/agent/fx1-fiscal` `0461380d` | note basis `ticket`/`sacas` and part on issue/preview/retry; `sale_notes` lock |
| W-1/W-2 | `origin/agent/w2-weighing` `eb22c2a5` | `find_purchase_tickets`, `find_producer_purchase_tickets` |
| IN-1 | `origin/agent/in1-inventory` `d8ea0635` | `find_movement_harvests` |
| ADR 0041 | `origin/agent/adr0041` `6e7dc169` | purchase split (#130), note basis per part (A3), locks per part (A4), slice plan |
| ADR 0042 | `main` (proposed) + `origin/agent/adr0042r` | the no-bank settlement (`offset` kind with a `purpose`); M1 not built anywhere |
| ADR 0040 | `origin/agent/arch124` `8dda683d` | partner establishments, merge plan (proposed 2026-12-02) |
| #124 spec | `origin/agent/po124` `08818d36` | `docs/product/features/partner-establishments.md` |

All the #121 branches above are based on `13ec207d`, 64 commits behind `main`; each needs a merge of `main` before integration.

Legend: **main** = exists on `main`; **branch** = built on a branch, not integrated; **designed** = in an ADR only; **missing** = neither.

---

## Part 1: allocating past sales and purchases without duplicated money

| Item | Status | Where | What changes |
|---|---|---|---|
| P1.1 `generate_title` | **main** (one receivable per sale, origin `sale`); **branch** B3/B4 (one receivable per `Fixed` allocation, origin `sale_allocation`) | `finance/src/application/usecases/sale/update.rs`, `commercial.rs` (`sale_title`); B4 `sale/reallocation.rs`, `set_allocations.rs` | becomes one of three money options, per part |
| P1.1 `use_existing_title` | **missing**. Closest design: R2 option (S) `finance.sale_allocation_legacy_links (allocation_id, sale_id, title_id \| commission_id)`, insert-only by trigger, one read path `allocation_money(X)` (R2 §8.1) | `docs/adr/0037-sale-allocations-r2-append-only.md` on `adr0037r2` | (S) links only the sale's own legacy `sale` titles (a `DO` block requires `t.origin_id = l.sale_id`). The request needs the same link for **manual or imported** titles of the same partner, one or more per part, with a visible reconciliation difference. A generalized insert-only link table (allocation ↔ title) fits the R2 pattern; the uniqueness (may one title cover parts of several sales?) is a question for the user |
| P1.1 `use_existing_transactions` | **missing** (no code, no ADR converts a manual transaction into a settlement) | see (c) | needs a new settlement shape; the current model cannot do it without rewriting money rows |
| P1.1 one transaction ↔ several titles, one title ↔ several transactions, "valor não alocado" | **missing** | `finance.transactions` (`origin`, `origin_id` single) | a link table with Σ ≤ transaction amount |
| P1.1 for purchases | **missing**. A purchase is priced only at register or by `PATCH /purchases/{id}` while `Pending`; its payable carries the Funrural withholdings and feeds the month's withholding payable and competence (`docs/withholdings.md`) | `purchase/update.rs`, `withholdings.md` | an existing payable reused for a purchase must say what happens to the withholdings (net vs gross, month payable): a question for the user/accountant |
| P1.2 unallocate/reallocate a **priced** sale | **missing**. `main`: `sale_not_pending`. B4: PUT and PATCH still refuse a non-`Pending` sale (a temporary guard until B5a's note locks) | B4 `set_allocations.rs`; design ADR 0037 D7.f, Delta 7 §7.4, ADR 0041 A4 | B5a (locks per note, `correction: { note }`) lifts the guard; not built |
| P1.2 retire the generated title when it has no settlement | **branch** B4 for `Pending` sales: the ended part's receivable is soft-deleted (`deleted_at`), its commission `Canceled` (refused when the brokerage payable is paid). **Designed** differently in R2 §9.1/§9.3: a `reversal` no-bank settlement, title shown "Estornado", never removed (user decision 2026-12-12) | B4 `reallocation.rs`; R2 §9 | **conflict**: the request says "soft-delete with audit"; the 12-12 decision says "reversal, append-only, never removed". The user must choose. B4 as built matches the request's wording |
| P1.2 block when settled | **branch** B4: `title_has_settlements` / `sale_split_locked` with `title_id` and `contract_id`, re-read at commit under `FOR UPDATE` | B4 `update.rs`, `reallocation.rs` | text "offer reallocating the settlements first" is **missing**: no route moves a settlement to another title (ADR 0022 corrects account/amount/date only; R2 §11 settlement reversals is proposed only) |
| P1.2 unlink existing titles/transactions | **missing** (depends on P1.1) | — | an end row in the link table (insert-only), never a delete |
| P1.2 for purchases | **missing**. A priced purchase never changes its contract; the only undo is reversing the purchase's stock transfer (ADR 0041 PS3) | `docs/purchases-sales-withdrawals.md`, ADR 0041 PS3 | a new rule; the stock transfer must not be reversed just to change money |
| P1.3 fix ticket 658 and its duplicate title | **missing**; needs P1.1 and P1.2, then the user's "pode aplicar" | — | under the 12-12 rule the duplicate would stay as "Estornado" (a reversal row in the month of the event), not disappear: the user decides with P1.2 |
| P1.4 balances never change | holds by construction for titles (no settlement, no transaction is created by an allocation); **missing** tests for any re-point | — | new invariant tests per (c) |
| P1.4 Σ allocations of a transaction ≤ its amount | **missing** | — | DB guard (trigger or locked check) on the new link table |
| P1.4 `delivered`, `fixed`, received/paid derived | `delivered`/`complete`/`over_delivered` from allocations: **branch** B2. `fixed` from fixations: **main**. Received/paid per contract: **missing** | B2 `contract/figures.rs`, `contracts_totals.rs` | note: `finance.sales.contract_id` stays as a stored **mirror** of a whole allocation until R3 drops it (ADR 0037 D5; R3 needs the user's approval) |
| P1.4 audit before/after | **branch** B4: `finance.sale.allocations.set` with before/after and `confirm_end_allocations` | B4 `set_allocations.rs` | extend to the money choice and to links |

## Part 2: ticket split across contracts, through the assistant

| Item | Status | Where | What changes |
|---|---|---|---|
| Fill contracts in sequence | **branch** B4: `enterprise/services/fill_in_order.rs`; `GET /sales/{id}/allocation-suggestion` answers `candidates` (open sale contracts of the sale's buyer, product and harvest, ordered by `delivery_from`, `created_at`, `id`, with `remaining`, `complete`, `over_delivered`) and `lines` | B4 `sale/suggestion.rs` | the request asks for "a ticket **and an ordered list of contracts**": the route takes only the sale id and its own order. A `contract_ids[]` query parameter (order given by the caller) is missing |
| NF per part | **designed** ADR 0041 A3 (basis `ticket`/`sacas`, part keyed by contract; each part answers `{ invoice_id, number, basis }` or "Sem nota"; approved 2026-12-11). Fiscal side **branch** FX1. Finance side (allocations' `note` and `locked`, `FiscalNoteReader.sale_notes`, `missing_invoice` per part) is B5a: **missing**. Index swap FX3 (approved): **missing**. Screens: **branch** fe-split (MSW) | ADR 0041 A3/A4; FX1 `fiscal/src/application/usecases/invoice/*` | gap: A3 covers notes **issued by the system** (`fiscal.issued_invoices`). Notes issued elsewhere and kept in `fiscal` link 1:1 to one operation (`invoice_operations`) with no part. The Cerealista's past NFs (e.g. "NF-e 47", "NF-e 72" in transaction descriptions) are probably not in `fiscal` at all. Per-part cover for kept outbound notes is not designed |
| Sales and purchases | sales: **branch** B4. Purchases: **designed** ADR 0041 Part B (`POST`/`GET /purchase-splits`, one purchase per part, `finance.purchases.ticket_id`); backend P1a/P1b/P2/P3-fin, FX2, P4 **missing**; W-1/W-2/IN-1 **branch**; purchase screens **branch** fe-split (MSW only) | ADR 0041 PS0–PS6 | the request's "register, update and remove allocation parts" on a purchase conflicts with PS0/PS3 (a part is a purchase; a priced purchase's contract never changes) |
| Part 1 options per part | **missing** | — | the PUT line gains a money source (`generate_title` / existing titles / existing transactions) |
| Different prices per part | **branch** B4 (each part priced by its contract) | — | none |
| MCP read: parts, contract, price, NF, title/transactions, remainder | partly **branch** B2/B4: the sale answers `allocations[]` (contract, quantity, `contract_price_per_sack`, `value`, `title_*`, `commission`) and `unallocated_quantity`. NF per part: B5a (**missing**). Linked transactions: **missing**. Purchases: `GET /purchase-splits/{ticket_id}` (**missing**) | B2 `infra/http/sale.rs` | — |
| MCP write via preview → apply | the generic preview/apply exists on **main** (`backend/mcp/src/generic.rs`, classes in `backend/assistant-operations.txt`). `finance_sale_allocations_set` is **designed** (ADR 0037 D12, B6: class `write`, enricher showing parts, receivables created/removed, commissions; `write_s` for a correction) and **missing**: B4 left `openapi.json` at `main`'s and added nothing to `assistant-operations.txt`. `finance_purchase_split`/`finance_purchase_fix` **designed** (ADR 0041 PS6), missing | `backend/mcp/src/enrichers.rs`, `assistant-operations.txt` | the API replaces the whole list (PUT); "register / update / remove a part" can be the same PUT with the enricher showing the difference, or separate routes: a contract choice for the ADR |
| Suggest endpoint as a read | **branch** B4 (read), not classified for the assistant yet | — | add `contract_ids[]`; classify `read` |
| Validation: Σ parts = net or explicit remainder | **branch** B4: `allocation_exceeds_sale`; the rest is `unallocated_quantity`; `remainder_price_per_sack` prices it | — | none |
| Product/harvest/partner match | **branch** B4: `contract_mismatch`, harvest check | — | partner rule changes with P3 (documents) |
| Over-delivery allowed but flagged | **branch** B4: `allocation_over_contract` with `over_contract`, saved with `confirm_over_contract: true`; `over_contract` per part in the answer | — | none |
| `finance_sale_update {contract_id}` stays the one-part shortcut | **branch** B4 (PATCH runs the same engine; ends a split only with `confirm_end_allocations`) | B4 `sale/update.rs` | none |
| Acceptance tickets 832, 876, 1006, 1014 | 832 and 876 are ADR 0037 §5.c cases; B4 has use-case tests for 832 (`set_allocations.rs`), 876 is referenced once; 1006 and 1014 **missing** | — | add 1006 and 1014 (1014: R$ 62,50 and R$ 64,00 parts) |

**(a) Does B4's PUT plus suggestion cover Part 2 except MCP exposure and NF per part?** For the sale side and for sales still `Pending`, mostly yes: sequential fill, over-delivery flag, remainder, contract match, the PATCH shortcut and per-part prices are built. Not covered besides MCP and NF: (1) a sale already `Priced` (B4 keeps `sale_not_pending` until B5a), which is likely the case for many past Cerealista sales priced with a typed price: the dry run must count them; (2) the caller's ordered list of contracts in the suggestion; (3) the whole purchase side backend; (4) Part 1's money options per part; (5) B4 retires an unsettled title by soft delete, while the 12-12 rule asks for a reversal (R2 §9.3, B4-item9 slices, not built); (6) tests for tickets 1006 and 1014.

## (b) R2 against P1.1 and P1.2

- **Partly implements P1.1's idea, not its scope.** Option (S) is an insert-only link between an allocation and money rows that were not created for it (the sale's legacy `sale` receivable and commission). `use_existing_title` is the same shape for manual or imported titles. Generalizing (S) (any title of the same partner and company, an amount, an end row for unlink) is cheaper than a second link mechanism. R2 does nothing for manual transactions.
- **Conflicts with P1.2's wording.** R2 §9.1/§9.3 retire an unsettled generated receivable by a `reversal` no-bank settlement ("Estornado") and reverse commissions (`finance.commission_reversals`, broker debit), because the user decided on 2026-12-12 that money rows are append-only. P1.2 says "soft-delete with audit". One must win; the user decides. If the request wins for unsettled generated titles, B4's soft delete stands and R2's B4-item9 slices shrink to commissions and the (S) links.
- **Agrees on the block.** R2 keeps Q-2 (a): a settled part is refused; it adds a worklist "Vendas estornadas com recebimento" (§9.4) and buyer credit/refund for settled parts of reversed tickets. P1.2's "offer reallocating the settlements first" has no design in R2; §11 (settlement reversals append-only) is only proposed.
- **Dependency.** R2's reversal needs ADR 0042 M1 (`offsets.purpose`, `sale_id` nullable), built nowhere. P1.1's new settlement shape (see (c)) should be designed together with M1 so there is one no-bank/linked settlement model.
- **Silent on commissions.** P1 does not say what a part linked to an existing title does to the broker's commission (R2 rule (a): a commission follows its part's receivable). A question for the user.

## (c) Re-pointing a manual transaction into a settlement, today

Not possible in the current model without rewriting money rows. Facts on `main`:

- A `Payment` settlement creates exactly one transaction, `origin = 'settlement'`, `origin_id = settlement.id` (`commercial.rs:88`); the lookup is `of_settlement` by `origin_id` (`transaction_repository.rs:282`). `transactions_origin_category_check` forces `category_id IS NULL` for every non-manual row (`20261015200000_create_finance_tables.up.sql:51`).
- Settlement `remove` (estorno) soft-deletes its transaction; settlement `update` (ADR 0022) rewrites its transaction's account, amount and date; transaction `update`/`remove` refuse a settlement's row (`transaction_from_settlement`).
- The category report's `done` = settlements on titles of the category + manual transactions of the category in the period (`docs/categories-and-report.md`).

An `UPDATE transactions SET origin='settlement', origin_id=<new settlement>, category_id=NULL` keeps `account_id`, `amount`, `occurred_on`, so the account balance is unchanged, but it breaks:

1. **The append-only rule** the user set on 2026-12-12 for money rows (an existing row's identity changes, as in R2 step 3a, which was rejected).
2. **The manual category is lost** (the CHECK): the amount moves in the category report from the manual category to the title's category, in the original month, which may be a closed period.
3. **1:1 settlement ↔ transaction:** an aggregated transaction (Cevamix, R$ 100.973,55 over several loads) cannot be the transaction of several settlements (`origin_id` is single); a leftover ("valor não alocado") has no place, since the settlement's net must equal the transaction's amount.
4. **Estorno deletes the bank movement:** removing the settlement would soft-delete the original manual transaction and change the balance; a new "unlink" path is needed.
5. **ADR 0022 correction** of such a settlement would move or change the bank movement; it must be refused.
6. `settled_on` must equal `occurred_on`, and the date checks against the account's opening apply.

Partial payments (several transactions → one title) fit as several settlements, but each still needs its own transaction. An append-only alternative for the ADR: a settlement kind that **references** an existing manual transaction (no new transaction, the account read from it) plus an insert-only `transaction ↔ settlement` link with amounts, Σ ≤ the transaction's amount enforced under a lock or trigger, unlink by an end/reversal row; the manual transaction keeps its origin and category, and the reports count the money once (a rule to decide: the category report counts either the manual row or the linked settlement, never both). This should share ADR 0042 M1's settlement-kind work.

## (d) Where "principal", primary, main or default buyer/document logic lives

| Module | Where | What |
|---|---|---|
| finance | `finance.contracts.partner_id` (NOT NULL) | documented as "the **principal buyer**, never moves" (`docs/contracts.md`, Several buyers). There is **no `principal` column**: the API's `principal: true` is derived from `partner_id` |
| finance | `finance.contract_buyers (contract_id, partner_id, company_id, added_at)` (`20261103230000_add_contract_buyers`) | the additional buyers (partners, not documents) |
| finance | `enterprise/entities/contract.rs` (`additional_buyer_ids`, `BUYERS_FIELD`, `set_additional_buyers`, `buyer_ids`, `is_buyer`, lines ~141–577) | at most 9 "além do principal", "O comprador principal já está no contrato.", only `Fixed`, never with barter |
| finance | `infra/http/contract.rs:234,279` | `buyers[]` with `principal`, principal first; `additional_buyers_count`; `additional_buyer_ids` on register/update |
| finance | `commercial.rs` `check_sale_contract`; contract list/totals `partner_id` filter; `contract_buyer_in_use`; `find_sales.contract_buyer_ids` | "principal or additional buyer" |
| finance | `application/ports/partner_directory.rs:65` `primary_payment_accounts`, used by `title/get.rs:80` | a payable shows the partner's **primary payment account** |
| party | `party.partners.document` (single, unique per company), `state_registration`, `partner_addresses` (1:1) | each CNPJ is its own partner today (ADR 0012/0040 context) |
| party | `party.partner_payment_accounts.is_primary` + partial unique index; `payment_account/*` ("Esta é a conta principal...") | primary payment account |
| party | `PartnerPhones` (`is_main`, "Escolha qual telefone é o principal.") | main phone |
| fiscal | `usecases/invoice/issuing.rs` (~211–244) | the NF-e recipient is always `SaleInfo.buyer_id` with that partner's single document: an implicit default. ADR 0012 slice 2 (recipient among the contract's buyers) not built |
| fiscal | `PartnerTaxProfile` per `partner_id`; derived profile from the partner's document and IE (`docs/tax-rules.md`) | partner level |
| MCP | `backend/mcp/src/privacy.rs:220` | keeps `name`, `document`, `principal` of `buyers[]` |
| frontend | `features/finance/lib/contracts.ts:293`, `components/contract-page.tsx:246`, `contract-form.tsx`, `contract-buyers-editor.tsx` (`rootDiffers`, "Raiz do CNPJ diferente do comprador principal."), `schemas/contract-schema.ts:137` | principal badge, additional buyers editor |
| designs not built | ADR 0040 (`is_default` establishment named "Principal", fallback to the default), #124 spec AC-1/AC-7 ("exactly one marked default", decided by the user 2026-12-02) | would **add** a default; contradicts P3 |

Questions for the user: whether "no principal anywhere" covers payment accounts and phones (they are not documents); and whether a contract's partner (`contracts.partner_id`) stays (P3 says "a contract has a partner", so the column stays, only its "principal buyer" meaning and the additional-partner list change).

## (e) ADR 0040 against Part 3

| Subject | ADR 0040 | Part 3 | Verdict |
|---|---|---|---|
| Partner 1–N fiscal registrations | `party.partner_establishments` (+ addresses), same CNPJ root, CPF + IE | `partner_tax_document`, 1–N | **matches** (naming differs) |
| Default | exactly one `is_default`, label "Principal"; `NULL` references mean "the default"; NF-e falls back to the default; partner's fields mirror the default | no primary flag, no implicit default; ask which CNPJ | **contradicts**; reverses the user's 2026-12-02 decision in the #124 spec |
| Zero documents | a partner without a document has exactly one establishment without document | zero documents allowed | **contradicts** |
| Contracts | keep principal + additional buyers (partners); refuse an additional buyer of the principal's root | contract at partner level, optional allowed documents, all equal; replace `additional_buyer_ids` by `buyer_document_ids` | **contradicts** (ADR 0040 keeps principal) |
| NF-e | recipient = chosen establishment, else sale's, else default; tax profile establishment → partner → derived | document required, user/assistant must ask | **partly**: drop the fallbacks |
| Settlements, fixations | not covered (Q-8: only sales, NF-e, aliases) | optional/selectable document | **missing** in ADR 0040 |
| Sales | `sales.buyer_establishment_id` (NULL = default), from the ticket's alias through the events | not explicit (only NF-e, settlements, fixations) | to align |
| Aliases | `participant_aliases.establishment_id` optional | same | **matches** |
| Imported NF-e | match by full document → establishment; root match offers "add as establishment" | match to the document | **matches** |
| Tax profile | `fiscal.establishment_tax_profiles` beside the partner's | document level where it depends on the establishment | **matches** |
| Merge | owner only, preview, `PartnersMerged` handlers per module, merge log for undo, sources soft-deleted with `merged_into_partner_id`; same CNPJ root required; stock balances summed and source rows deleted; **not** exposed to the assistant (Q-9) | owner only, preview → apply, reversible from the audit, stamp NF-e/settlements with the document used | **mostly matches**; differences: P3 stamps settlements (ADR 0040 stamps sales, movements, aliases only), the request's "every new write available to the assistant" vs ADR 0040's merge not exposed (question), ADR 0040's stock-balance row deletion is a drop (approval) |
| Economic group, IE check per UF, Phase D unique root | designed | not asked | out of P3's scope unless the user wants them |

ADR 0040 is reusable for the inventory of readers (its section 1), the merge mechanics (3.3, 3.4) and the dry run (3.0). Its default-establishment model must be redesigned.

## (f) Integration order of the pending #121 branches

All are approved by their gates and based on `13ec207d`. Recommendation:

1. **Integrate as is, now:** I-0 (shared kernel, additive), IN-1 and W-1/W-2 (read queries with no consumer yet), FX1 (additive `basis`/`part_contract_id` columns, default `ticket` = today's behaviour; Part 3 will later change the recipient, not the basis), B2 (reads switch; implements P1.4's "delivered derived from allocations"; FK already approved 12-13). These are independent of every open question.
2. **Then B3** (per-allocation receivables and commissions, checks widened by content, no stored row changed). Part 1 adds money sources beside `generate_title`, it does not undo B3. H1 waits for R2 as before.
3. **B4 (+ b4qa):** safe to integrate for `Pending` sales (the guard stays). Its only collision with this request is the retire path (soft delete vs reversal), which is exactly what P1.2 asks for in its own words; hold any B4-item9 rework until the user settles (b). Fold B4's two security infos at integration, regenerate `openapi.json`/`schema.ts` there.
4. **Hold:** fe-split. Its sale editor will gain the money-source choice and the caller's contract order (P2, P1.1), and its purchase screens call routes that do not exist (P1a, P1b, P3-fin): integrating it would ship screens answering 404. Integrate the sale part after B4 only if the Maestro wants the split visible before P1; otherwise after the P1 dialog design.
5. **Hold:** R2 links and item 9 slices, B5a, B6/MCP. They depend on the decisions in (b) and (c) and should be re-planned inside the new ADR (one link model for legacy titles, existing titles and existing transactions; one no-bank/linked settlement model with ADR 0042 M1).

No pending branch needs to be thrown away because of this request.

---

## Part 3: status per item

| Item | Status | Notes |
|---|---|---|
| `partner` 1–N `partner_tax_document`, no primary | **designed** (ADR 0040, with a default: must change); **missing** in code | `party.partners.document` single, unique per company |
| NF-e requires the document | **missing** (recipient = sale's buyer partner) | ADR 0040 2.7, minus the fallbacks |
| Settlement/payment document | **missing**, not in ADR 0040 | new nullable column on settlements (additive) |
| Fixation document | **missing**, not in ADR 0040 | new nullable column on fixations (additive) |
| Contract at partner level, allowed documents | **missing**; today principal + `contract_buyers` (partners) | see (d) |
| Remove principal (API, UI, DB) | **missing** | see (d) and the drops below |
| UI/assistant must ask the CNPJ | **missing** | MCP enrichers (`note_lines`, `name_of`) need the document |
| Imported NF-e matched to the document | **designed** (ADR 0040, #124 AC-22) | — |
| Scale aliases → optional document | **designed** (ADR 0040) | — |
| Merge partners | **designed** (ADR 0040 3.3/3.4), **missing** | stamp settlements too; assistant exposure to decide |
| Fiscal profile per document | **designed** (ADR 0040 2.5) | — |

## Deliverable 6: the dry run

**Missing.** Reusable pieces: `docs/ops/checks/r2-dry-run.sql` on `origin/agent/prodchecks` (read-only, per company, lists legacy sale receivables and commissions per sale, DR-0 to DR-16) and ADR 0040 3.0 (designed). The request's report also needs the spreadsheet tabs (CONTRATOS VENDA/COMPRA, SAÍDA, TRANSFERÊNCIA, FIXAÇÕES) as files the script can read (CSV loaded into a temporary table inside a read-only transaction, or a small offline tool), and a matching rule to find "existing titles/transactions to reuse" (partner, amount, date window, ticket/NF number in the description). That rule is new and must be shown to the user, since the descriptions are free text. It should also count the Cerealista's sales by status (`Pending` vs `Priced`) because B4's guard blocks the priced ones.

## Database drops and narrowings the request implies (each needs the user's explicit approval)

1. **Part 3, contract buyers:** retiring `finance.contract_buyers` (partners) for a list of documents, and the "principal" meaning of `contracts.partner_id`. Drop = approval; the request itself says "record the principal in the audit trail before dropping". Keeping the table read-only beside a new one is the non-destructive path.
2. **Part 3, partner document:** `party.partners.document`, `state_registration`, `partner_addresses` and the unique `partners_company_document_key`. With no default, the partner's single document has no meaning for a multi-document partner; dropping, nulling or changing the unique key is a narrowing/data change. `staff`/`payroll` (employees' CPF) and exports read it.
3. **Part 3, merge:** rewrites `partner_id` on existing money rows (titles, sales, purchases, contracts, settlements' titles) and soft-deletes partners; ADR 0040's handler **deletes** `inventory.stock_balances` rows after summing them. A data change on production rows, against the 12-12 append-only spirit: explicit approval per group, as ADR 0040 3.6 lists.
4. **Part 3, "no primary anywhere"** if it covers payment accounts: drop `partner_payment_accounts.is_primary` and its unique index.
5. **P1.1 `use_existing_transactions`** done as a re-point: `UPDATE` of `finance.transactions.origin/origin_id` and nulling `category_id` on existing rows (see (c)). Avoidable with a link table.
6. **P1.2 / P1.3** soft-deleting a generated title (and the duplicate of ticket 658): not a schema narrowing, but it reverses the 12-12 decision (reversal, never removal).
7. **P1.4 "nothing stored redundantly":** dropping `finance.sales.contract_id` is ADR 0037 R3, already planned, approval pending.
8. Already approved, for the record: FX3 index swap `issued_invoices_active_sale_key` → `issued_invoices_active_part_key` (2026-12-11); B2's offsets FK (2026-12-13).
9. Possibly: `titles_origin_key` loosened (R2 Q-19e) if re-issued titles keep their origin.

## Questions for the user (through the Maestro), raised by this analysis

1. P1.2 and P1.3: soft-delete an unsettled generated title (request) or reverse it, append-only, shown "Estornado" (decision of 2026-12-12)?
2. P1.1: may one existing title be linked to parts of several sales? What happens to the broker's commission of a part paid by an existing title?
3. P1.1 for purchases: when an existing payable is reused, what happens to the Funrural withholdings (net payable, month payable, competence)?
4. P1.1 `use_existing_transactions`: re-point the manual row (changes its category in the report, in a possibly closed month) or link it, keeping it as is?
5. P2 purchases: may a priced purchase's part change contract (today it never does; the undo is a stock reversal)?
6. P2: NF per part for notes issued **outside** the system (kept notes): needed now?
7. P3: is a "default" ever allowed (reverses the 2026-12-02 decision in the #124 spec)? Do payment accounts and phones keep their "principal"? Is the merge exposed to the assistant (ADR 0040 Q-9 said no)? May partners with different CNPJ roots be merged?
