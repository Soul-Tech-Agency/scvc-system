# ADR 0012: Sale contract with several buyers (CNPJs): buyers on the contract, recipient chosen at issue, receivable following the note

**Status:** proposed (Software Architect, 2026-11-03), not built · **Spec:** [sale-contract-several-buyers](../product/features/sale-contract-several-buyers.md) (#71, AC-1 to AC-29) · **User decisions:** [decisions](../delivery/decisions.md), 2026-11-03 22:45 to 23:05 (CNPJs added over time; any partner, a group later; the CNPJ chosen only at the NF-e; payment follows the invoiced CNPJ on the contract's terms; sale only; the contract total is the limit; a sale over the contract only with the buyer's knowledge) · **Amends:** [ADR 0004](0004-mcp-full-access.md) Amendment 2 (section 4 below, lands after it) · **Rules kept:** [events and queries](../../backend/docs/events-and-queries.md) (ports only read; a change in another module goes through an event), [production data](../../backend/docs/production-data.md), [contracts](../../backend/crates/finance/docs/contracts.md), [titles](../../backend/crates/finance/docs/titles-and-settlements.md), [issuing](../../backend/crates/fiscal/docs/issuing.md), [ADR 0003](0003-barter-offset.md), [ADR 0011](0011-contracts-totals.md)

## Context

A sale contract has one `partner_id`. A sale is allocated to "a sale contract of the buyer" (`contract_mismatch` otherwise, `commercial.rs`). Pricing the sale (`PATCH /sales/{id}` with `contract_id`, `Fixed` contract) creates its receivable, origin `Sale(id)`, debtor `sale.buyer_id`, in the same transaction. The NF-e is issued later by `fiscal` to `sale.buyer_id` and puts **the receivable's installments** in its payment group (`FinanceDirectory.sales(...).installments`). A `ToBeFixed` sale has no receivable of its own: a fixation's receivable grows with every sale it prices.

The user wants one contract (one number, price, quantity, terms) whose loads are invoiced to several CNPJs, the CNPJ chosen at the note, and the money owed by the CNPJ of the note, due by the contract's rule.

## Decision

### 1. Data model: `finance.contract_buyers` (slice 1)

The contract keeps `partner_id` as the **principal buyer** (never moved). The **additional buyers** are a child table of the contract aggregate:

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.contract_buyers (
  contract_id UUID NOT NULL REFERENCES finance.contracts (id),
  partner_id  UUID NOT NULL,
  company_id  UUID NOT NULL,
  added_at    TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (contract_id, partner_id)
);

CREATE INDEX contract_buyers_partner_idx ON finance.contract_buyers (company_id, partner_id);
```

- **Aggregate:** `Contract.additional_buyer_ids: Vec<Uuid>` (a set, at most 9), loaded and saved with the contract under its `version`; `save` replaces the rows by diff in the same transaction. `company_id` is written from the aggregate (the module's pattern; no composite FK). Removing a buyer deletes its row (the audit keeps the history); a removed contract keeps its rows.
- **Domain rules** (`Contract::set_additional_buyers`): only `kind = Sale`; only `Pricing::Fixed` (a fixation's receivable spans loads of several CNPJs, see 2.e); no barter part, in either order (ADR 0003 offsets one partner's receivable against the same partner's payables); no duplicate; never the principal; at most 9. Each id is checked through `PartnerDirectory.exists` before saving (`NotFound` otherwise: another company's partner is 404).
- **Removal guard:** a buyer is removed only when no sale of the contract (not `Canceled`) has it as `buyer_id` and no authorized, not canceled, note of a sale of the contract names it as recipient (read through `InvoiceDirectory`, 2.b). A note still `Processing` at that instant is not seen: accepted (the debtor then follows the note, which is the legal truth). In slice 1 every note still goes to the sale's buyer, so the sale check alone is complete; the note check joins in slice 2.
- **Who is a buyer of the contract** (one function, `Contract::is_buyer(partner_id)`): the principal or an additional buyer. It replaces the equality in the sale allocation (`contract_mismatch` stays the code), so a sale whose buyer (the ticket's counterparty, or the one set while `Pending`) is any buyer of the contract can be allocated to it.
- **Reads:** the list's `partner_id` filter matches the principal **or** an additional buyer (`filter_contracts!()`: `($3::uuid IS NULL OR partner_id = $3 OR EXISTS (SELECT 1 FROM finance.contract_buyers b WHERE b.contract_id = c.id AND b.partner_id = $3))`). The totals of ADR 0011 share that macro, so they follow with no change of their own: under a partner filter a contract counts **whole** (figures stay per contract, AC-14).
- **Export:** `financeiro/compradores_dos_contratos.csv` (contract id, partner id, added at). `CompanyPurged` purges them; `PartnerPurged` is not consumed (ids kept as history, as every finance record).
- **Audit:** the contract's `register`/`update` record carries `additional_buyer_ids` before/after; subjects add every added and removed partner; no partner data copied (AC-8).

**Migration plan.** One finance migration (`add_contract_buyers`), purely additive: a new empty table and an index on it. No backfill (existing contracts have no additional buyers, AC-9), no `CHECK`/`NOT NULL`/unique over existing rows, so no user approval for a narrowing change and no `CONCURRENTLY`. Down file drops the table. Expand/contract is not needed: nothing is renamed or moved.

Pre-deploy read-only checks (DevOps, on the production DB before the release; none writes):

```sql
SELECT version FROM finance._sqlx_migrations ORDER BY version DESC LIMIT 1;      -- equals the last finance migration in the release minus this one
SELECT to_regclass('finance.contract_buyers');                                     -- NULL
SELECT kind, count(*) FROM finance.contracts WHERE deleted_at IS NULL GROUP BY 1;  -- noted, re-run after: unchanged
SELECT indexrelid::regclass FROM pg_index WHERE NOT indisvalid;                    -- empty
-- slice 2 (fiscal column), also:
SELECT version FROM fiscal._sqlx_migrations ORDER BY version DESC LIMIT 1;
SELECT status, count(*) FROM fiscal.issued_invoices GROUP BY 1;                    -- noted; 'processing' rows are fine (their recipient is the sale's buyer)
```

Post-deploy: the same counts unchanged, `finance.contract_buyers` empty, no invalid index.

### 2. The receivable follows the note (slice 2)

**Options weighed.**

| Option | Verdict |
|---|---|
| (A) Create the receivable at pricing to the sale's buyer, **re-point its debtor when the note is authorized**, back when it is canceled | **chosen** |
| (B) Create the receivable only at issue | rejected: the NF-e's payment group is built from the receivable's installments (`fiscal` would have to compute dues, a `finance` rule); a delivered, unbilled sale would owe nothing in the statements, the cash forecast and the receivable list; the barter hook and the totals assume it; and `fiscal` cannot create a `finance` title (ports only read) |
| (C) Keep it at pricing and pick the CNPJ earlier (on the sale) | rejected: the user chose the CNPJ only at the note (decision 3) |

**a. The rule.** The receivable of a sale stays as today: created when the sale is priced, debtor `sale.buyer_id`, dues by the contract (AC-23 unchanged). Its debtor is then **derived**: the recipient of the sale's note that is `Authorized` and not canceled, if there is one; otherwise `sale.buyer_id`. Only the title's `partner_id` changes: amount, installments, dues, category, origin and settlements stay. One title per sale always, so nothing is owed or paid twice.

**b. Mechanism (events, per the module rules).**

- `fiscal` publishes **`SaleInvoiceChanged`** (`shared_kernel`, catalogued in `crates/shared_kernel/docs/events.md`) in the same transaction that saves a note `Authorized` (issue task, retry task, `CheckProcessingInvoicesUseCase`) or `Canceled` (cancel task). Payload: `company_id`, `invoice_id`, `sale_id`, `status` (`"authorized"` | `"canceled"`), `recipient_partner_id`, `occurred_at`. Not sensitive (ids only). Published for every sale note; a no-op in `finance` when the debtor does not change.
- `finance` subscribes (`infra/events/sale_invoice_changed.rs`) and calls **`FollowInvoiceRecipientUseCase`** (`System` actor, `InboxEntry`). The event is only a trigger; the **truth is read from `fiscal`** through a new read port `InvoiceDirectory.active_recipients(company_id, sale_ids) -> HashMap<sale_id, partner_id>` (the recipient of each sale's note `Authorized`; `app` implements it with a new `fiscal::find_sale_invoice_recipients`, which answers the stored `recipient_partner_id`, or the sale's buyer for a note issued before this ADR, column `NULL`). The usecase loads the sale and its own receivable (origin `Sale(id)`; none for a `ToBeFixed` or unpriced sale: no-op), computes the target debtor (a.), and when it differs calls `Title::change_debtor(partner_id)` (receivable of origin `Sale` only; `DomainError::Rule` otherwise) and saves with the title's `version`.
- **Order and duplicates:** at-least-once delivery and out-of-order arrival are absorbed because each run reads the current state and saves under the title's version: two concurrent runs conflict, the loser is retried by the outbox and re-reads. Every state change emits an event, so the last run reads the last state. Already-processed events are skipped by the inbox.
- **Audit:** `finance.title.debtor_change`, actor `System` (the event's `request_id`), subjects old and new debtor, before/after `partner_id`, plus `invoice_id`.
- **Window:** between the authorization and the subscriber (seconds), the title still shows the previous debtor. Accepted.

**c. Cases.**

| Case | Result |
|---|---|
| Settlements already made before the note | the debtor changes anyway; the settlements stay on the title and follow it (AC-12). Nothing is refused: refusing would block a mandatory fiscal document. Barter offsets cannot exist (barter refused with several buyers) |
| Note `Rejected` or `Denied` | no event, no change: the debtor is still `sale.buyer_id` |
| Note `Processing` | no change until it is authorized |
| Retry of a rejected note | may choose another buyer of the contract (section 3); the debtor changes only on its authorization |
| Note canceled | event `canceled`; the debtor goes back to `sale.buyer_id` (Q4: "the principal until the note", usually the same partner); a new note may then go to another buyer (AC-13) |
| Sale reverted after a note | as today (outside this ADR) |
| Sale without contract, or contract with the principal only | the recipient can only be the sale's buyer, so the debtor never changes |
| `ToBeFixed` contract ("a fixar") | **not supported in slices 1 to 3**: additional buyers are refused on it (AC-15). A fixation's single receivable prices loads of several notes; following the CNPJ needs one receivable per (fixation, debtor), which breaks the `(origin, origin_id)` uniqueness of generated titles. A later slice with its own amendment (a new origin `FixationPart` or a debtor column in the key) if the user needs it (Q5) |

**d. Before the note** (Q4), the debt shows against `sale.buyer_id`: the principal unless the sale names another buyer of the contract (the ticket's counterparty). This answers Q4 with "yes" by design; the PO only confirms the wording.

### 3. NF-e issue: choosing the recipient (slice 2, `fiscal`)

- `POST /invoices/issue` body gains optional `recipient_partner_id` (UUID). Absent: `sale.buyer_id` (today). `POST /invoices/{id}/retry` gains the same optional field (default: the note's stored recipient), allowed because a rejected note authorized nothing.
- `FinanceDirectory.sales` DTO gains `contract_buyer_ids: Vec<Uuid>` (principal first; empty without a contract), from `finance::find_sales`. Allowed recipients: `{sale.buyer_id} ∪ contract_buyer_ids`. Outside it (including any id of another company, without saying whether it exists): 422 `recipient_not_in_contract` "Este comprador não está no contrato.". Checked in step 1 right after the sale checks, before `recipient_incomplete`, which then runs **on the chosen partner** ("O cadastro do cliente está incompleto: …" names what is missing of that CNPJ).
- `fiscal.issued_invoices` gains `recipient_partner_id UUID` (nullable, additive: `NULL` = a note issued before this ADR, whose recipient was the sale's buyer; every new row sets it). The invoice's answer carries `recipient_partner_id` (the `recipient_document` already exists).
- The screen's issue dialog shows a "Destinatário da nota" select only when `contract_buyer_ids` has more than one id (from the issue preview's `recipient_options`, below, or the contract's `buyers`), principal by default (AC-10).

### 4. Amendment 3 to ADR 0004 Amendment 2 (lands after `build/mcp-nfe-issue`)

F8 (`build/mcp-nfe-issue` @ f01f263) **needs no change now** and merges first; this lands in slice 2 on top of it:

- Preview bodies (`deny_unknown_fields`) gain `recipient_partner_id?`; the preview runs the same `recipient_not_in_contract` check in the issue's order.
- Preview `data` gains `recipient_partner_id` (the chosen one) and `recipient_options: [{ partner_id, name, document, principal }]` (only when the sale's contract has more than one buyer; `[]` otherwise). `buyer_name` keeps its name and means the chosen recipient.
- `document_sha256` input becomes `{ company_id, operation, sale_id, invoice_id, tax_rule_id, recipient_partner_id, document }`. `document.recipient` already changes with the CNPJ; the id is added so the confirmation binds the partner whose receivable will move. Previews live 10 minutes, so a preview taken before the deploy answers 409 `invoice_preview_changed` once and is redone: no stored hash to migrate.
- Enricher lines: "Emitir nota fiscal da venda para {buyer_name}, {documento}"; when `recipient_options` has more than one: "Este contrato tem {n} compradores. A dívida desta venda passa para o CNPJ da nota quando ela for autorizada." The model chooses by re-previewing with another `recipient_partner_id`; the hash binds it.

### 5. "Acima do contrato" and the purchase warning (slice 5): a read model

Nothing about the excess is stored as a flag: the excess changes when the quantity is raised, a load is moved or a sale is canceled, and a stored flag would drift.

- **Sale mark:** computed in `ContractRepository` (one SQL with a window, next to `totals`): the contract's sales not `Canceled`, ordered by `(allocated_at NULLS FIRST, sold_on, created_at, id)`; each sale's excess = `clamp(cumulative_after − contract.quantity, 0, sale.quantity)`. The sale answers `over_contract_quantity` (grams, `0` when none), the contract `over_contract_quantity` (sum over its marked sales) for `get`/`list`. A tolerance (Q8) would be one parameter of that SQL.
- **Only sales allocated after the release** (AC-29): the one stored addition is `finance.sales.allocated_at TIMESTAMPTZ` (nullable, additive, `NULL` for every existing row; set by the usecase that sets `contract_id`). Sales with `NULL` count in the cumulative but are never marked.
- **Purchase warning:** no state. `POST`/`PATCH /purchases` answer `contract_over_quantity` (grams the allocation puts above the contract, `0` otherwise); the screen warns before submitting from the contract's `quantity` and `delivered` it already reads, with the same formula.

### 6. Effects on other features

- **#70 totals, #63 coverage, harvest position:** no change of definition (per contract). The partner filter of the list and the totals now finds a contract by any of its buyers (1.).
- **Barter:** refused with several buyers, both orders: 422 `barter_several_buyers` "A troca ainda não aceita mais de um comprador.".
- **Printed contract (#67, not built):** reads `buyers` of `GET /contracts/{id}` and each buyer's registry through the existing partner read, as it will for the principal. Signed copy (#68): unchanged, one per contract.
- **Per-CNPJ invoiced figure (AC-16, slice 3):** `finance` computes it at `GET /contracts/{id}` from the contract's sales and `InvoiceDirectory.active_recipients` (complete history, notes before this ADR included); "Sem nota" = `delivered` minus the invoiced sum.
- **Group (slice 4):** lives in `party`; it will need its own amendment (a buyer row pointing at a group). Not decided here.

## API contract (slice 1, `finance`)

- `POST /contracts` and `PATCH /contracts/{id}` take optional `additional_buyer_ids: [uuid]` (PATCH: replaces the set; absent leaves it; `[]` clears). Any time, also on a closed contract (it only widens who may receive notes of sales already allocated), with `contract:create` / `contract:update`.
- `GET /contracts/{id}` and `POST`/`PATCH` answers carry `buyers: [{ partner_id, name, document, principal }]`, principal first then by name (`PartnerDirectory` gains `summaries(company_id, ids)`: name and document). `GET /contracts` items carry `additional_buyers_count`. Existing fields unchanged.
- `GET /contracts?partner_id=` and `GET /finance/reports/contracts-totals?partner_id=`: principal or additional buyer.
- `PATCH /sales/{id}` with `contract_id`: the sale's buyer must be a buyer of the contract (`contract_mismatch`, message unchanged).
- `finance::find_sales` (for `fiscal`) gains `contract_buyer_ids` (slice 1, consumed in slice 2).

| Code | Status | Message | When |
|---|---|---|---|
| `invalid` (field `additional_buyer_ids`) | 422 | Só o contrato de venda aceita mais de um comprador. | a purchase contract |
| `invalid` (field `additional_buyer_ids`) | 422 | Contrato a fixar ainda não aceita mais de um comprador. | `ToBeFixed` pricing (also a pricing change to `to_be_fixed` with buyers: field `pricing`) |
| `invalid` (field `additional_buyer_ids`) | 422 | O contrato aceita no máximo 9 compradores além do principal. | more than 9 |
| `invalid` (field `additional_buyer_ids`) | 422 | O comprador principal já está no contrato. / Um comprador aparece mais de uma vez. | the principal, or a repeated id |
| `not_found` | 404 | (the existing message) | a partner of another company or removed |
| `barter_several_buyers` | 422 | A troca ainda não aceita mais de um comprador. | buyers with a barter part, or a barter part on a contract with buyers |
| `contract_buyer_in_use` | 422 | Este comprador já tem entregas neste contrato. | removing a buyer that a sale of the contract or an authorized note names |
| `recipient_not_in_contract` (slice 2, `fiscal`) | 422 | Este comprador não está no contrato. | issue, retry or preview with a recipient outside the allowed set |

## Consequences

- **Good:** the receivable keeps one creation point and its dues; the NF-e keeps reading its installments; the debtor is always the note's CNPJ once authorized and can never be paid twice; no `finance` table mirrors `fiscal`; history before the release needs no backfill.
- **Costs:** a new event and a new read port between `fiscal` and `finance` (no crate cycle: both are traits wired in `app`); a seconds-long window after authorization; a title's partner can now change, so screens that cache it re-read.
- **Known limits:** `ToBeFixed` contracts keep one buyer; a note `Processing` while its buyer is removed from the contract still moves the debtor when authorized.
