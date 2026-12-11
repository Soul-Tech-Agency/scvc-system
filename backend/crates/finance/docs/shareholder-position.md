# Sócio's position ("Posição do sócio", #128 S0)

Design: `docs/adr/0042-shared-no-bank-settlement-and-waiver.md` (at the repository root), D8; contract `0042-shared-no-bank-settlement-and-waiver.openapi.yaml` next to it. Spec: `docs/product/features/partner-current-account.md`, AC-25 to AC-29, E-1 to E-13. A read-only view: it posts nothing ("Posição para conferência: nada foi lançado.", AC-28). Only the reference prices and the bill marks are stored; no title, settlement, category, transaction, stock or report changes (E-10, C-12).

## Entities

### ShareholderReferencePrice

The price per saca a grain debt is valued at, typed by the owner (E-1, AC-25a). Append-only: a new price is a new row, the latest by `(created_at, id)` of `(company, partner, product)` is current, older rows are the history. Never seeded in code.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | |
| company_id, partner_id, product_id | `Uuid` | the partner a current sócio, the product a `Grain` product of the company |
| price_per_sack | `i64` | cents, above 0 and capped (`invalid` on `price_per_sack`) |
| created_by, created_at | `Uuid`, `DateTime<Utc>` | who set it, when |

### ShareholderBillMark

"Pago em nome do sócio" (E-10, AC-26a): an existing company payable, already paid, marked as paid on the sócio's behalf. The title itself never changes.

| Field | Type | Rules |
|---|---|---|
| id, company_id, title_id, partner_id | `Uuid` | one live mark per title |
| marked_by, marked_at | `Uuid`, `DateTime<Utc>` | |
| unmarking | `Option<Unmarking { by, at, reason }>` | set once by `unmark`; the reason trimmed, 1 to 200 characters, no control character (`invalid` on `reason`, "Informe o motivo para desmarcar."); the row stays as history |

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| position `list` (`GET /shareholder-positions`) | owner or `shareholder_account:read` | one row per current sócio (Settings `shareholder_ids` whose partner is not removed), by name: `company_owes_total`, `shareholder_owes_total`, `net`, `grain_value_missing`. No pagination: at most the settings' sócios |
| position `get` (`GET /shareholder-positions/{partner_id}`) | owner or `shareholder_account:read` | 404 `not_found` unless the partner is a current sócio of the active company (a removed partner, a former sócio, another company's partner alike) |
| reference price `set` (`POST /shareholder-reference-prices`) | owner only | in order: 403 → price (`invalid`) → current sócio (422 `not_a_shareholder`) → product (404) → `Grain` (422 `product_not_grain`) |
| bill mark `register` (`POST /shareholder-bill-marks`) | owner, or `shareholder_account:read` + `shareholder_account:post` + `title:read` together | in order: 403 → current sócio (422 `not_a_shareholder`) → title of the company, not removed (404) → a payable (422 `shareholder_bill_not_payable`) → not origin `employee_payment` (422 `shareholder_bill_salary`) → not origin `monthly_withholding` or `intercompany_payable` (422 `shareholder_bill_not_payable`) → not a payable to the sócio himself (422 `shareholder_bill_own_payable`) → at least one live settlement of kind `payment` or `intercompany` (422 `shareholder_bill_unpaid`; the `encontro` offsets join with ADR 0042 M1) → no live mark on the title (409 `shareholder_bill_already_marked`, also from the unique index under a race, the sócio's name re-read) |
| bill mark `unmark` (`POST /shareholder-bill-marks/{id}/unmark`) | as `register` | in order: 403 → a live mark of the company (404) → reason (`invalid`) → the row updated only while live (otherwise 404) |

`GET /titles/{id}` carries `shareholder_mark` (`{ id, partner_id, partner_name, marked_at }`, the live mark), only for an owner or a caller with `shareholder_account:read`; `null` otherwise.

## What the position reads

All computed at the request, from one read-only `REPEATABLE READ` read of `finance` (the sócios, titles, settlements, purchases and their withholdings, marks, prices), then the ports: `StockDirectory::negative_grain_balances`, `PartnerDirectory.names`, `ProductCatalog`, `HarvestCatalog`, `MemberDirectory.names`. The stock read is a separate snapshot. Amounts in cents, quantities in grams.

- **"A Cerealista deve ao sócio"** (`company_owes`): his payables not removed with something open, except origin `employee_payment` (salaries, E-6); each line with `amount`, `settled_amount`, `open_amount`, `next_due_on`, the category name, and for origin `purchase` the purchase's `occurred_on` (`purchased_on`), `gross_value` (its items' values), `withheld` (its withholdings `withheld`) and `net_value` (AC-29). `ledger_balance` is `null` until #128 S1. Total: Σ `open_amount`.
- **"O sócio deve à Cerealista"** (`shareholder_owes`):
  - `paid_bills`: his live marks whose title is not removed; `paid_amount` = Σ `amount + interest − discount` of the title's live settlements of kinds `payment` and `intercompany` (a reversed settlement lowers it, a barter offset never counts); `last_settled_on`; the payee's name (`null` = "Sem favorecido"); who marked it.
  - `open_receivables`: his receivables not removed with something open, except origins `withdrawal`, `service_statement` and `waiver_shortfall_charge` (sócios pay no drying, cleaning or storage, E-5, E-9); a manual receivable (a quirera charge) counts.
  - `grain_debts`: each negative balance of his of a `Grain` product (product × harvest, sem safra included), `quantity_grams` = −balance as is (E-11), valued at the current reference price as `quantity_grams × price_per_sack / 60_000`, half up to the cent; `null` without a price.
  - Total: Σ `paid_amount` + Σ `open_amount` + Σ non-null `reference_value`.
- **`net`** = company owes − sócio owes (> 0 "A favor de {sócio}", < 0 "A favor da empresa", 0 "Zerado"; AC-27), and `grain_value_missing` when a grain line has no price ("Saldo sem o valor do grão").
- **`not_charged`**: empty until the waiver slices (ADR 0042 M1, #127) ship; never in a sum.
- **Size and arithmetic:** each list answers at most 500 lines (titles by `next_due_on`, paid bills by `last_settled_on`, grain debts by product and harvest name; the id last) with its `truncated` flag; the totals and `net` always cover every line (SQL sums for `finance`'s lists, the port's whole answer for the grain). Sums run in `i128` with checked additions; a result above the largest `BIGINT` answers 422 `invalid` on `position`.

## Routes

`shareholder_router`, mounted by `app` behind the company-kind gate with `SHAREHOLDER_COMPANY_KINDS` (`GrainMerchant` only, #128 Q-8 default): a farm gets 404 `not_found`. Bodies `deny_unknown_fields` (an unknown field answers 400 `bad_request`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `not_a_shareholder` | 422 | Só um sócio cadastrado nas configurações tem conta corrente. | price `set`, mark `register`: the partner is not a current sócio |
| `product_not_grain` | 422 | O preço de referência é só para produtos da categoria Grão. (proposed) | price `set` |
| `shareholder_bill_not_payable` | 422 | Só uma conta a pagar pode ser marcada como paga em nome do sócio. (proposed) | mark `register`: a receivable, or a payable of origin `monthly_withholding` or `intercompany_payable` |
| `shareholder_bill_salary` | 422 | Salários não entram no acerto do sócio. | mark `register`: origin `employee_payment` |
| `shareholder_bill_own_payable` | 422 | Esta conta é a pagar ao próprio sócio: ela já entra na posição. (proposed) | mark `register` |
| `shareholder_bill_unpaid` | 422 | Esta conta ainda não foi paga. (proposed) | mark `register` |
| `shareholder_bill_already_marked` | 409 | Esta conta já está marcada para {sócio}. | mark `register` |
| `invalid` on `position` | 422 | Os valores da posição passam do limite de cálculo. | a position whose sums overflow |

## Audit

`finance.shareholder_reference_price.set` (before: the previous current price or `null`; after: the new one), `finance.shareholder_bill_mark.create` (after; `/title_description` personal), `finance.shareholder_bill_mark.unmark` (before and after; `/title_description` and `/unmark_reason` personal). Subjects: the sócio (and, on `create`, the title's payee). `read_permission` `shareholder_account:read` on every record. Reads write none.

## Tables

| Table | Description |
|---|---|
| `finance.shareholder_reference_prices` | `price_per_sack > 0`; index `(company_id, partner_id, product_id, created_at DESC, id DESC)`; a `BEFORE UPDATE` trigger (`finance.refuse_reference_price_update`) refuses every update with `restrict_violation`; no delete trigger (the company purge deletes by `company_id`) |
| `finance.shareholder_bill_marks` | composite FK `(title_id, company_id)` → `finance.titles (id, company_id)`; unique live mark per title (`shareholder_bill_marks_live_title_key`, `WHERE unmarked_at IS NULL`); the three unmark columns all null or all set; `unmark_reason` 1 to 200 characters; index `(company_id, partner_id) WHERE unmarked_at IS NULL`. A title with a mark (live or not) can't be purged on its own (the FK answers 409) |

## Export and purge

`export_company` adds `socios_precos_de_referencia.csv` (every price, the history included) and `socios_contas_pagas_em_nome.csv` (every mark, the unmarked ones with who, when and the reason). The company purge deletes both by `company_id`, the marks before `finance.titles`; `CompanyFinanceCounts` carries `shareholder_reference_prices` and `shareholder_bill_marks`.
