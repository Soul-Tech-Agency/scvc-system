# ADR 0038: A producer's own sale delivered from his balance (contracts 015 and 006): retiring the company contract, linking the withdrawals to the buyer, and the settlement with the cerealista

**Status:** **Proposed (2026-12-01, America/Sao_Paulo)**, options for the user, nothing decided, nothing built. Software Architect. Track **Full** (money, a change to production rows, migrations).

- **Source:** `docs/delivery/decisions.md`, entry "2026-12-01 17:40" (A, accountant list item 3); ADR 0037 section 6 (decided the same day: 015 and 006 are not option (a)); ADR 0019 (partner contracts); ADR 0034 D15 (withdrawal fee waiver).
- **Module docs read:** `backend/crates/finance/CLAUDE.md`, `docs/contracts.md`, `docs/contract-attachments.md`, `docs/partner-contracts.md`, `docs/purchases-sales-withdrawals.md`, `docs/stock-and-pricing.md`, `docs/titles-and-settlements.md`, `docs/harvest-position.md`, `docs/receiving-capacity.md`, `docs/board-price-and-settings.md`, `backend/crates/inventory/CLAUDE.md` (Pending 1), `backend/docs/production-data.md` rules as quoted in the root `CLAUDE.md`.
- **Production:** not read. No SCVC assistant (MCP) tool was available in this session, so contracts 015 and 006 and their withdrawals were **not** read. Every option below states what it needs to know about them (Q-6).

## Context

**The cases (user, 2026-12-01 17:40).**

| | Contract 015 | Contract 006 |
|---|---|---|
| Buyer | Hiperagro | Cevamix |
| Who sold | Marco (sócio), directly, in his name | Marco Filho, in his name (contract and invoice), **with the cerealista's money** (the company's name could not be used) |
| The grain | Marco's balance, stored at the cerealista | Marco Filho's balance |
| Fees | none charged, as a partner (storage, cleaning, drying, withdrawal) | not stated |
| The tickets | stay Marco's withdrawals, not converted | stay Marco Filho's withdrawals, not converted |
| Money | not the company's | the economic result is the cerealista's: a settlement between Marco Filho and the cerealista, recorded apart and traceably (e.g. a title linked to the withdrawals, note "venda Cevamix CTR2610"); its form waits for the accountant |

Both contracts are today **company sale contracts** in `finance.contracts`: they inflate the contracts totals (`contracted`, `to_move`), the coverage, the harvest position's `to_deliver` and `uncovered`, and the receiving capacity's contracts to deliver, while their loads, being withdrawals, never count as delivered.

**Facts from the code and docs that shape the options.**

1. **`contract remove` destroys history.** `ContractRemoveUseCase` (`backend/crates/finance/src/application/usecases/contract/remove.rs`, lines 73-110) sets `deleted_at`, but in the same transaction **hard-deletes the contract links** (`changes.deleted_links`), **removes the brokerages, commissions and their payables** (`remove_brokerages`), and marks every signed copy removed and **deletes its files from the bucket after the commit**, "no trash and no way back" (`docs/contract-attachments.md`, Removal). It is refused while the contract has allocations or fixations (`contract_in_use`). It records no reason.
2. **`contract close`** sets `closed_at` only. A closed contract leaves the harvest position's `to_deliver` and `uncovered` and the totals' `situation` (`docs/harvest-position.md` line 32), but still counts in the contracts totals' `closed.*.contracted`, the list, `contratos.csv` and the assistant as a company sale contract.
3. **Every company-contract read already filters `deleted_at IS NULL`** (`contract_repository.rs` lines 38, 265, 527; the totals' aggregate, the harvest position, the coverage). A removed contract is out of every company figure through one filter that exists today.
4. **Partner contracts are built** (ADR 0019): S1a (aggregate, routes), S1b (withdrawal link `PUT/DELETE /withdrawals/{id}/partner-contract`, reversal unlink, linkable read, harvest position section; commits `22cd1cf6`, `8f5d8270`) and S1c (attachments, `usecases/partner_contract/attachment/`). `docs/partner-contracts.md` still lists S1b and S1c under "Pending": **for the PO**, stale. A partner contract counts in no company figure, creates no title (test `partner_contract_writes_never_create_a_title`), and its `seller_id` must be a **current sócio** of the Settings at register (`partner_contract_seller_not_shareholder`).
5. **Manual titles already carry optional links** to other records: `purchase_request_id`, `fiscal_invoice_id`, `planting_id` (`docs/titles-and-settlements.md`, Title). A manual title may be a receivable or a payable, with a partner, category, installments and documents (ADR 0016).

### Are partner withdrawals fee-exempt today? **No.**

- **The drying and cleaning fee** (`drying_cleaning_fee_per_sack`, the only fee a withdrawal carries) is charged on **every** exit from a producer's balance, a sócio's included: `backend/crates/finance/src/application/usecases/movement/apply.rs` lines 209-253 build the `Withdrawal`, ask only `service_contracts.waiving(...)` (ADR 0034's waiver), and otherwise `charge_fee(settings.drying_cleaning_fee_per_sack)` and create the receivable. No line reads `settings_shareholders`. Docs: `docs/stock-and-pricing.md`, Applying a movement, step 4 ("An `Exit` whose change is on a producer's balance is a withdrawal: it creates the `Withdrawal` with `fee_per_sack` = `drying_cleaning_fee_per_sack`"); `docs/purchases-sales-withdrawals.md` lines 11 and 61; `docs/harvest-position.md` line 10 ("An exit from a producer's balance (also a sócio's …) is a `Withdrawal`"); ADR 0019 Context ("A sócio's load … becomes a `Withdrawal`, with the drying and cleaning fee as a receivable from him") and Decision 3, AC-8 (linking to a partner contract does not touch the fee).
- **What the sócio status changes today:** only figures, never fees: his grain is the "house's" in the receiving capacity (`docs/receiving-capacity.md` line 22) and in the harvest position's `owners` (`docs/harvest-position.md` line 29).
- **How a sócio ends up paying nothing today:** by hand, per withdrawal: `POST /withdrawals/{id}/cancel` (`Canceled`, receivable removed, refused with a settlement) or `PATCH /withdrawals/{id}` with `fee_per_sack` 0 (`docs/purchases-sales-withdrawals.md` lines 112-113), or no Settings fee at all (`Pending`). Or a service contract's waiver (ADR 0034 D15), which is not meant for sócios.
- **Storage fee (taxa de armazenagem):** not built for anyone (backlog #24; `backend/crates/inventory/CLAUDE.md`, Pending 1: "not charged for now"). **Cleaning and drying at receipt:** charged only to a service contract's client through statements (ADR 0034); a producer's inbound ticket creates no fee. **Withdrawal fee** as a separate charge: none; the drying and cleaning fee **is** the withdrawal fee.
- **So "no fees for a partner" is a practice, not a rule.** Whether 015's and 006's withdrawals carry a fee receivable today depends on what the office did with each one (Q-6 reads it). Making the exemption a rule is Q-5.

## 1. Retiring 015 and 006 as company sale contracts

Whatever is chosen, no production row is deleted, no number is reused by the system, the signed copies stay, and the audit tells what happened, when, by whom and why.

### R-a Close the contracts (no code)

`POST /contracts/{id}/close`. Out of the harvest position's `to_deliver`/`uncovered` and the totals' situation. **Still** a company sale contract in the totals' `closed` side, the list, the export and the assistant. Doesn't meet "must not stay a company sale contract". Useful only as an immediate stopgap.

### R-b The existing `remove`

Out of every figure through `deleted_at` (fact 3), but it **deletes** the links, brokerages, commissions and the signed-copy files, records no reason and leaves nothing pointing to where the sale went (fact 1). Deleting production data needs the user's explicit approval; **not recommended**.

### R-c A new status ("Venda do produtor") on the contract, kept in the lists

A `reclassified_at` column read by every company-contract query as a second filter. The same leak risk ADR 0019 Decision 1 rejected for `ContractKind::PartnerSale`: one forgotten filter and the contract is back in the company's figures. **Not recommended.**

### R-d (recommended) "Reclassificar como venda do produtor": a removal that keeps everything, with a reason and a pointer

A new usecase `ReclassifyContractUseCase`, `POST /contracts/{id}/reclassify` (owner or `contract:delete`, as `remove`), body `{ version, reason, partner_contract_id }`:

- **Out of every company figure through the existing filter:** it sets `deleted_at` (fact 3), so the totals, coverage, harvest position, receiving capacity, `contract:read` lists, the assistant and every future read leave it out with no new filter.
- **Keeps what `remove` deletes:** it does **not** delete links, brokerages, commissions or signed copies. It is **refused** instead while the contract has anything that would lose meaning: allocations of purchases or sales not `Canceled`, fixations, contract links, a brokerage with commissions, barter input purchases (422 `contract_reclassify_blocked`, "O contrato tem {entregas | fixações | ligações | comissões | troca}: resolva antes de reclassificar.", listing each). For 015 and 006 none is expected (their loads were withdrawals); Q-6 confirms it.
- **New nullable columns on `finance.contracts`** (additive, no backfill, existing rows untouched): `removal_kind TEXT` (`'removed'` written by `remove` from then on, `'reclassified'` by this usecase; `NULL` for older removals), `removal_reason TEXT` (1..500, personal in the audit), `removed_by UUID`, `reclassified_to_partner_contract_id UUID` with a composite FK `(…, company_id)` → `finance.partner_contracts (id, company_id)`. `CHECK`s: `removal_kind IS NULL OR deleted_at IS NOT NULL`; `removal_kind <> 'reclassified' OR (removal_reason IS NOT NULL AND reclassified_to_partner_contract_id IS NOT NULL)`.
- **Still readable as history:** `GET /contracts/{id}` of a reclassified contract answers 200 read-only (`status: "reclassified"`, `reclassified_to: { id, number, label }` only for a caller with `partner_contract:read`, `null` otherwise), with its signed copies viewable; every write answers 404 as for a removed contract. `GET /contracts?status=reclassified` lists them (not in the default list). `contratos.csv` gains `situação` and `motivo da remoção` columns (removed contracts are already history rows of the export, `docs/contracts.md` line 112).
- **The number** stays held: a removed contract's number is never suggested again (`docs/contracts.md`, Contract number); a typed number may repeat it, as today.
- **Harvest closings already stored** are snapshots and never change (`docs/harvest-position.md`, The closing). If a harvest was closed with 015/006 in `to_deliver`, the closing keeps the old figure until the owner reopens and closes again (Q-7).
- **Undo:** `POST /contracts/{id}/reclassify/undo` (owner only), while its number is still free among contracts not removed; clears `deleted_at` and the four columns; audited. So the change is reversible.
- **Audit:** `finance.contract.reclassify` / `.reclassify_undo`, before and after, the reason (personal) and the partner contract; `subject_ids` the buyer and the producer.
- **Production data:** the migration adds nullable columns only; the two contracts change only through this usecase, run by the user, one at a time, audited, reversible. Per `backend/docs/production-data.md` that change of production rows needs the user's explicit OK, asked in Q-1.

## 2. Linking the producer's withdrawals to the buyer

### L-a ADR 0019's partner contract, as built

For **015 it works today, with no code**: Marco is a sócio; register "Contrato de sócio" Marco → Hiperagro (product, harvest, quantity and price from contract 015, the number e.g. the buyer's), link his withdrawals (`PUT /withdrawals/{id}/partner-contract`), attach the sócio's note. Its `delivered` sums the loads, it appears in the harvest position's partner section, never in company figures, and carries no money.
For **006** it works only if Marco Filho is a current sócio in the Settings. Adding him only for this has side effects: his whole balance turns into the "house's" grain in the receiving capacity and the harvest position (fact 4, sócio rules).

### L-b (recommended) Widen the partner contract to "venda própria do produtor"

`finance.partner_contracts` gains `seller_kind TEXT NOT NULL DEFAULT 'shareholder'` (`'shareholder' | 'producer'`, `CHECK`; existing rows keep `shareholder`). With `producer`, the seller is any partner of the company (`PartnerDirectory.exists`) instead of a current sócio; everything else of ADR 0019 holds unchanged: own numbering, the link on the withdrawal, `delivered`, the reversal unlink, attachments, permissions `partner_contract:*`, no money, isolation from company figures, export, purge. The `label` follows the kind: "Contrato de sócio" / "Venda do produtor" (texts the PO's and the designer's); the harvest position's section is titled for both. Changes: the seller check in `register`, the label, the eligible-sellers read (`?kind=producer` lists partners), the section title, the export column. About 1 day of backend plus the screens.
015 uses the kind `shareholder` (today, L-a); 006 the kind `producer`.

### L-c A new "ProducerSale" aggregate

The same shape as the partner contract, its own tables and routes. Duplicates ADR 0019 for no gain. **Not recommended.**

### L-d A note on each withdrawal

A free-text field ("Venda Hiperagro, contrato 015"). Cheapest, but no `delivered`, no grouping, nothing a report can sum. **Not recommended** beyond a stopgap.

## 3. Marco Filho's settlement with the cerealista (006), recorded apart

Designed so the accountant's answer only fills in the form: direction, amount, dates, category and documents are all typed at registration; no rule fixes them.

### S-a (recommended) A manual title linked to the producer's sale

- **`finance.titles.partner_contract_id UUID NULL`** (composite FK to `partner_contracts`; `CHECK (partner_contract_id IS NULL OR origin = 'manual')`), the fourth optional link of a manual title (fact 5). Set and changed by title `register` and `update` (`title:create` / `title:update` **and** `partner_contract:update`), only on a manual title, only when the title's partner is the partner contract's seller (422 `invalid` on `partner_contract_id`, "A conta deve ser do vendedor desta venda.").
- **The form:** kind (a receber: Marco Filho owes the cerealista the proceeds; or a pagar: the cerealista owes him the grain's value; or both, one title each, if the accountant nets nothing), partner Marco Filho, category (the user's; a system category "Acerto de venda do produtor" only if the accountant asks for a fixed one), description ("venda Cevamix CTR2610"), installments and due dates, documents (the contract, the invoice, a receipt; ADR 0016). Several titles per partner contract are allowed.
- **Traceability:** title → partner contract → its linked withdrawals → tickets. The partner contract's `get` gains `settlement_titles: [{ id, kind, amount, open_amount, status }]` (only for a caller with `title:read`; `null` otherwise); the title shows "Venda do produtor {número}" (only with `partner_contract:read`). `GET /titles?partner_contract_id=`.
- **ADR 0019's "no money" invariant holds:** no partner-contract write creates or touches a title; the title is registered by the title usecase, by the user. The test `partner_contract_writes_never_create_a_title` stays as is.
- **The company's figures:** the title is an ordinary manual title in the cash flow, the reports by category and the receiving capacity's receivables/payables, as any money the company is owed or owes. Whether it should be left out of some figure is the accountant's (Q-4).
- **Audit:** `finance.title.register` / `.update` carry `partner_contract_id`.

### S-b A manual title without a link (works today, no code)

The same title, the link only in its description and attachments ("venda Cevamix CTR2610, retiradas dos tickets …"). Traceable by reading, not by query. A good stopgap until S-a; S-a can later set the link on it (the update route).

### S-c A charge on the withdrawals themselves

Changing the withdrawals' fee or value to carry the settlement. Rejected: it mixes the settlement with the drying fee and breaks "not converted".

## 4. Slices (each ≤ 1 day, Full track), after the user's answers

| # | Who | What |
|---|---|---|
| P0 | `product-owner` | spec of the answers: reclassify, the producer-sale kind, the title link; texts; doc fix of partner-contracts.md "Pending" |
| — | the user, no code | today: close 015/006 (R-a) if wanted at once; register Marco's partner contract and link the 015 withdrawals (L-a); a manual title for 006's settlement (S-b) |
| B1 | `backend-dev` (`Owns: finance`) | R-d: migration (nullable columns, FK, `CHECK`s), usecase and undo, refusals, read-only get and list filter, audit, export columns |
| B2 | `backend-dev` (`Owns: finance`) | L-b: `seller_kind`, seller check, label, eligible sellers, section title, export |
| B3 | `backend-dev` (`Owns: finance`) | S-a: `titles.partner_contract_id`, checks, reads and filter, audit |
| B4 | `backend-dev` (Integration) | `openapi.json`, `schema.ts`, `assistant-operations.txt` (reclassify `write_s`, alone in its batch) |
| F1-F2 | `frontend-dev` | the reclassify dialog and the read-only contract; the kind on the partner-contract form; the link on the title form |
| — | `backend-qa`, `frontend-qa`, `security-qa` (visibility of the pointer and the titles across `contract:*`, `partner_contract:*`, `title:*`) | |

## 5. Risks

- **R-1 A wrong reclassification.** Mitigated by the refusals, the reason, the audit and the owner-only undo.
- **R-2 Exports and readers of removed contracts.** `contratos.csv` and the audit screen must show the new kind; B1's QA greps every `deleted_at` reader.
- **R-3 Visibility crossing.** The pointer from a company contract to a partner contract, and from a title to it, are shown only with `partner_contract:read` (ADR 0019 AC-27, AC-31).
- **R-4 The accountant's answer.** S-a fixes no direction or category; if the accountant asks for a fiscal note (retorno de depósito, venda à ordem), that is `fiscal`'s pending work (`fiscal/docs/pending.md`), not this ADR.

## Questions for the user (each with the Architect's recommendation)

- **Q-1 Retiring 015 and 006.** (a) R-d "Reclassificar como venda do produtor": out of every company figure, nothing deleted, signed copies kept, reason and pointer recorded, reversible; (b) only close them (R-a); (c) the existing remove (R-b), which deletes links, brokerages and the signed-copy files. **Recommendation: (a)**, and your explicit OK to change these two production contracts through it once built (R-a meanwhile if you want them out of `to_deliver` at once).
- **Q-2 Is Marco Filho a sócio registered in the Settings?** And for the link: (a) L-b, the partner contract widened to "Venda do produtor" for any producer (015 as a sócio's, 006 as a producer's); (b) L-a only, registering Marco Filho as a sócio (his whole balance then counts as the house's grain). **Recommendation: (a)**; 015 can be done today with the partner contract as built.
- **Q-3 The settlement Marco Filho ↔ cerealista.** (a) S-a, a manual title linked to the producer's sale (direction, amount, category typed per the accountant); (b) S-b, a manual title with the reference only in its text. **Recommendation: (a)**, with (b) today as a stopgap that (a) can later link.
- **Q-4 For the accountant (with item 3 of the accountant list):** the direction of the settlement (Marco Filho owes the proceeds, the cerealista owes the grain, or both), its category, and whether it must stay out of any company report. **Recommendation:** nothing to decide now; S-a takes any answer.
- **Q-5 Fee exemption of sócios.** Today the drying and cleaning fee is charged on a sócio's withdrawal like anyone's, and "no fee for a partner" is done by hand (cancel or fee 0). (a) Keep it by hand; (b) make it a rule: a withdrawal of a current sócio gets fee 0, `Priced`, no title, recorded on the withdrawal (as the service-contract waiver does); (c) a rule only for withdrawals linked to a producer's sale. **Recommendation: (b)**, if the policy is that sócios never pay it (a separate slice, its own spec; Marco Filho pays unless he is a sócio).
- **Q-6 Reading production** (read-only, through the assistant or a query): contracts 015 and 006 (allocations, fixations, links, brokerage, signed copies) and their withdrawals (fee, receivable, settlements, status). **Recommendation: yes**, before B1, so the refusals of R-d and any fee to cancel by hand are known.
- **Q-7 A harvest already closed with 015/006 in `to_deliver`:** reopen and close it again after the reclassification? **Recommendation:** only if you want the stored closing corrected; nothing changes it by itself.
