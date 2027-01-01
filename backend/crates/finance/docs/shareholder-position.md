# Sócio's position ("Posição do sócio", #128 S0)

Design: `docs/adr/0042-shared-no-bank-settlement-and-waiver.md` (at the repository root), D8; contract `0042-shared-no-bank-settlement-and-waiver.openapi.yaml` next to it. Spec: `docs/product/features/partner-current-account.md`, AC-25 to AC-29, E-1 to E-13. A read-only view: it posts nothing ("Posição para conferência: nada foi lançado.", AC-28). Only the reference prices, the bill marks and the sócio chosen for each farm are stored; no title, settlement, category, transaction, stock or report changes (E-10, C-12).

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

**No new marks (SOC-12, SOC-14):** `POST /shareholder-bill-marks` answers 422 `shareholder_bill_mark_closed`, "Contas não são mais marcadas como pagas em nome do sócio. Registre o pagamento feito pelo sócio e abata o valor da dívida dele.". The assistant never offered it (`closed` in `backend/assistant-operations.txt`). Old marks count as before and "Desmarcar" works; no row changes. What follows describes the marks that exist.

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
| position `get` (`GET /shareholder-positions/{partner_id}`) | owner or `shareholder_account:read`; the sócio's farm also needs `title:read` in the farm's company | 404 `not_found` unless the partner is a current sócio of the active company (a removed partner, a former sócio, another company's partner alike) |
| farm `list` (`GET /shareholder-farms`) | an owner, on the screen (no key, no assistant) | every farm not removed where he has `title:read` now (`OwnerDirectory::companies_open_to`), by name, without pagination: whose it is by the CPF (`by_cpf`, or `by_cpf_reason`), and the stored `choice` with who chose it, when, and `in_force` |
| farm `set` (`PUT /shareholder-farms`) | as `list` | `farm_company_id`, `partner_id` (`null` goes back to the CPF) and `current_partner_id` (the choice the screen showed), all three required. In order: 403 `forbidden` (also a farm where he has no `title:read`, one of others, a removed one, and an id that doesn't exist, all alike) → a farm (404) → current sócio (422 `not_a_shareholder`) → the choice already stored answers 200 and writes nothing, whatever `current_partner_id` is → the stored choice is `current_partner_id` (409 `conflict`). The write only fits the choice its author saw, so of two owners at once the second gets the 409. The farm's id is in the body because the request record keeps the path |
| reference price `set` (`POST /shareholder-reference-prices`) | owner only | in order: 403 → price (`invalid`) → current sócio (422 `not_a_shareholder`) → product (404) → `Grain` (422 `product_not_grain`); with an `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes), the same request again answers the price it saved, even after a newer one |
| bill mark `register` (`POST /shareholder-bill-marks`) | owner, or `shareholder_account:read` + `shareholder_account:post` + `title:read` together | in order: 403 → current sócio (422 `not_a_shareholder`) → title of the company, not removed (404) → a payable (422 `shareholder_bill_not_payable`) → not origin `employee_payment` (422 `shareholder_bill_salary`) → not origin `monthly_withholding` or `intercompany_payable` (422 `shareholder_bill_not_payable`) → not a payable to the sócio himself (422 `shareholder_bill_own_payable`) → at least one live settlement of kind `payment` or `intercompany` (422 `shareholder_bill_unpaid`; the `encontro` offsets join with ADR 0042 M1) → no live mark on the title (409 `shareholder_bill_already_marked`, also from the unique index under a race, the sócio's name re-read) |
| bill mark `unmark` (`POST /shareholder-bill-marks/{id}/unmark`) | as `register` | in order: 403 → a live mark of the company (404) → reason (`invalid`) → the row updated only while live (otherwise 404) |

`GET /titles/{id}` carries `shareholder_mark` (`{ id, partner_id, partner_name, marked_at }`, the live mark), only for an owner or a caller with `shareholder_account:read`; `null` otherwise.

## What the position reads

All computed at the request, from one read-only `REPEATABLE READ` read of `finance` (the sócios, titles, settlements, purchases and their withholdings, marks, contracts' advances, prices), then the ports: `StockDirectory::negative_grain_balances`, `PartnerDirectory.names`, `ProductCatalog`, `HarvestCatalog`, `MemberDirectory.names`. The stock read is a separate snapshot. Amounts in cents, quantities in grams.

- **"A Cerealista deve ao sócio"** (`company_owes`): his payables not removed with something open, and the installments he paid and is to be paid back for, on other partners' titles (`docs/paid-by-other.md`; the same rule takes out of his own titles what is owed to someone else), except origin `employee_payment` (salaries, E-6); each line with `amount`, `settled_amount` (without what a reversal took back), `reversed_amount`, `open_amount`, `next_due_on`, the category name, and for origin `purchase` the purchase's `occurred_on` (`purchased_on`), `gross_value` (its items' values), `withheld` (its withholdings `withheld`) and `net_value` (AC-29). `ledger_balance` is `null` until #128 S1. Total: Σ `open_amount`.
- **"O sócio deve à Cerealista"** (`shareholder_owes`):
  - `paid_bills`: his live marks whose title is not removed; `paid_amount` = Σ `amount + interest − discount` of the title's live settlements of kinds `payment` and `intercompany` (a reversed settlement lowers it, a barter offset never counts); `last_settled_on`; the payee's name (`null` for a payable without payee, and also when the payee was removed in `party`, since `PartnerDirectory.names` reads live partners only; the screen shows "Sem favorecido" for both); who marked it.
  - `open_receivables`: his receivables not removed with something open, except origins `withdrawal`, `service_statement` and `waiver_shortfall_charge` (sócios pay no drying, cleaning or storage, E-5, E-9); a manual receivable (a quirera charge) counts, and so does the charge of a contract closed short (origin `contract_shortfall`, #148; user, 2026-12-27). The sócios are the Settings' of the moment of the read: a partner added later brings his open receivables, older ones included, and one taken out has no position while his receivables stay as they are. A "Débito do corretor" (origin `broker_debit`) of a broker who is also a sócio counts too, like any other receivable he owes (user, 2026-12-28).
  - `advances`: what is left of the live advances of his purchase contracts, one line per contract, open or closed, a linked entry's too (`docs/contracts.md`, Advances; user, 2026-12-30): `status` (`open` or `closed`), `balance`, and only with `contract:read` and `title:read` its `contract_id` and `contract_number`. The oldest contract first. It doesn't depend on `CONTRACT_ADVANCE_ACTIVE`: without advances it is empty. An advance received on a sale contract is not here.
  - `grain_debts`: each negative balance of his of a `Grain` product (product × harvest, sem safra included), `quantity_grams` = −balance as is (E-11), valued at the current reference price as `quantity_grams × price_per_sack / 60_000`, half up to the cent; `null` without a price. Ordered by product name, then sem safra after the harvests, then harvest name; an unknown product or harvest name comes last.
  - Total: Σ `paid_amount` + Σ `open_amount` + Σ `balance` + Σ non-null `reference_value`.
- **Money to be returned (`to_return`, on both sides; off with `UNDONE_LEFT_ZERO_ACTIVE`).** Of a bill of his whose operation was undone after a payment, nothing is open any more, and what was paid comes back: `company_owes.to_return` has what he paid, `shareholder_owes.to_return` what he was paid. One line per bill: Σ `amount + interest − discount` of its live settlements of kinds `payment` and `intercompany`, less the card refunds, plus what an advance paid of it (`contract_advance`: its balance only has it back when the deduction is undone), with the date of the last one, the oldest first; it leaves when they are reversed. A barter, an encontro or a credit is no money to return. A withdrawal's charge stays out, as above. In each side's total and in `net`; absent when there is none.
- **Payroll lines.** Without `payroll:read` (the assistant never has it), a line whose title is a payroll one (`finance.payroll_titles`, by its category of now) says "Pagamento de pessoal", with `category_name` or `payee_name` `null`. The amounts and the totals don't change.
- **`net`** = company owes − sócio owes (> 0 "A favor de {sócio}", < 0 "A favor da empresa", 0 "Zerado"; AC-27), and `grain_value_missing` when a grain line has no price ("Saldo sem o valor do grão").
- **`not_charged`**: empty until the waiver slices (ADR 0042 M1, #127) ship; never in a sum.
- **The sócio's farm** (`farm_debts`, `farms_not_linked`; SOC-P7; user, 2026-12-30: the sócio the owner links in Configurações and, without a choice, the CPF; only bills count, on a separate line). What the farm owes this company, never in a total nor in `net`, in no list of `GET /shareholder-positions`, computed at the read; only the owner's choice is stored:
  - Counted: what is open of this company's receivables of origins `intercompany_receivable` (a payment made for the farm) and `intercompany_refund_receivable` (a refund the farm kept), not removed, of a payment not deleted or a refund not reversed, whose other company still exists. No grain, and not what this company owes the farm. A bill under the sócio's own record is already in the position and is not repeated.
  - Whose farm it is, in one function (`farm_owners`), for the position and for `GET /shareholder-farms`: the owner's choice (`finance.shareholder_farms`) while its sócio is on the list of sócios and his record exists. Off the list, or with the record removed, it counts for nothing and the CPF decides; back on the list, it counts again. Nothing is deleted for that. The choice also links a farm with a CNPJ, and one the CPF leaves out for any of the three reasons below. It changes only this line, the old bills included: not the withdrawal fee, the encontro, the contracts of sócios or a harvest. A farm of two sócios shows only under the chosen one (recommendation (a), 2026-12-30, until the user answers).
  - Without a choice in force, by the CPF: the other company is a `Farm` and its document is a CPF equal to the main document of one of the current sócios (`OwnerDirectory::farms_by_cpf`). Never by name, by a CNPJ or by part of a document. And the farm's own finance Settings name no sócio, or only one, with that same CPF. No farm can fill in that list on a screen, so it is empty in practice (coordinator, 2026-12-30, waiting for the user's confirmation): a farm that has several sócios and an empty list shows whole to the one whose CPF it has. Otherwise it is not linked and is listed in `farms_not_linked`, by name and `reason`, without the amount: `other_cpf` (no sócio with that CPF, or two), `several_partners` (more than one sócio in its Settings, a former one still listed there included), `other_partner` (one there, with another CPF or none).
  - Who sees it: only a user who may read titles (`title:read`, or owner) in both companies, this one and the farm's, read live; without it here both lists are empty, and a farm the user can't read there is not mentioned at all. `farms_not_linked` is for the screen only: another person's farm is never on the paper or in the CSV made for this sócio. An integration key and an assistant connection get both lists empty.
  - The CPF never leaves `app`'s adapter: it is in no answer, log, CSV or print.
- **Size and arithmetic:** each list answers at most 500 lines (titles by `next_due_on`, paid bills by `last_settled_on`, advances by the contract's creation, grain debts by product and harvest name; the id last) with its `truncated` flag; the totals and `net` always cover every line (SQL sums for `finance`'s lists, the port's whole answer for the grain). Every money expression in the SQL (each title's sums, each settlement's `amount + interest − discount`, a purchase's gross and withheld) runs in `numeric`, and the Rust sums in `i128` with checked additions; any figure answered (a line's amounts, a purchase's net = gross − withheld, a total, `net`) above the largest `BIGINT` answers 422 `invalid` on `position`, never a 500.

## Routes

`shareholder_router`, mounted by `app` behind the company-kind gate with `SHAREHOLDER_COMPANY_KINDS` (`GrainMerchant` only, #128 Q-8 default): a farm gets 404 `not_found`. Bodies `deny_unknown_fields` (an unknown field answers 400 `bad_request`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `not_a_shareholder` | 422 | Só sócios cadastrados nas configurações têm conta corrente. | price `set`, mark `register`: the partner is not a current sócio. On farm `set` the message is "Escolha alguém que está na lista de sócios." |
| `product_not_grain` | 422 | O preço de referência é só para produtos da categoria Grão. (proposed) | price `set` |
| `shareholder_bill_not_payable` | 422 | Só contas a pagar podem ser marcadas como pagas em nome do sócio. | mark `register`: a receivable, or a payable of origin `monthly_withholding` or `intercompany_payable` |
| `shareholder_bill_salary` | 422 | Salários não entram no acerto do sócio. | mark `register`: origin `employee_payment` |
| `shareholder_bill_own_payable` | 422 | Esta conta é a pagar ao próprio sócio: ela já entra na posição. (proposed) | mark `register` |
| `shareholder_bill_unpaid` | 422 | Esta conta ainda não foi paga. (proposed) | mark `register` |
| `shareholder_bill_already_marked` | 409 | Esta conta já está marcada para {sócio}. | mark `register` |
| `title_has_shareholder_mark` | 422 | Esta conta está marcada como paga em nome de um sócio. Desmarque antes de excluir definitivamente. (proposed) | title `purge`, fixation `remove`: the title has a live mark |
| `invalid` on `position` | 422 | Os valores da posição passam do limite de cálculo. | a position whose sums overflow |

## Audit

`finance.shareholder_reference_price.set` (before: the previous current price or `null`; after: the new one; `/price_per_sack` and `/partner_id` personal), `finance.shareholder_bill_mark.create` (after), `.unmark` (before and after) and `.purge` (before; one per unmarked mark deleted with a title), each with `/partner_id`, `/description` (the title's) and `/unmark_reason` personal, so a reader with only `change_record:read` sees neither amounts nor who the sócio is. Subjects: the sócio (and, on `create`, the title's payee). `read_permission` `shareholder_account:read` on every record. Reads write none.

`finance.settings.set_farm`, on the entity `settings`, only in the company that chose: `farm_name` and `partner_id` before and after (`null` = by the CPF), both personal, since a farm is often named after a person; both sócios as subjects, the same `read_permission`. An integration key and the assistant never read `farm_name`, whatever their permissions (`audit`, For people only), and the purge of one of the two sócios anonymizes the farm's name too in the records that name him. The farm's id is never in it, and the farm gets no copy, which would tell its members who the sócios are.

## Tables

| Table | Description |
|---|---|
| `finance.shareholder_reference_prices` | `price_per_sack > 0`; index `(company_id, partner_id, product_id, created_at DESC, id DESC)`; a `BEFORE UPDATE` trigger (`finance.refuse_reference_price_update`) refuses every update with `restrict_violation`; no delete trigger (the company purge deletes by `company_id`) |
| `finance.shareholder_bill_marks` | composite FK `(title_id, company_id)` → `finance.titles (id, company_id)`; unique live mark per title (`shareholder_bill_marks_live_title_key`, `WHERE unmarked_at IS NULL`); the three unmark columns all null or all set; `unmark_reason` 1 to 200 characters; index `(company_id, partner_id) WHERE unmarked_at IS NULL`. A title purged on its own (`purge_title`: the owner's title purge and a fixation's removal): a live mark refuses it before any write with 422 `title_has_shareholder_mark` (also when the mark became live after the use case's check: the commit locks the title row and checks again). On the title purge route `title_has_settlements` is checked first, so a marked title (which has its baixa) answers `title_has_settlements`, and `title_has_shareholder_mark` is reached only after the settlement is reversed; unmarked marks are deleted with the title, each audited as `finance.shareholder_bill_mark.purge`. `unmark` works on a live mark whatever its title's state, removed included |
| `finance.shareholder_farms` | the sócio an owner chose for a farm (`company_id`, `farm_company_id`, `partner_id`, `linked_by`, `linked_at`); primary key `(company_id, farm_company_id)`; no foreign key, since the other ids are `party`'s. Going back to the CPF deletes the row |

## Export and purge

`export_company` adds `socios_precos_de_referencia.csv` (every price, the history included) and `socios_contas_pagas_em_nome.csv` (every mark, the unmarked ones with who, when and the reason). The company purge deletes both by `company_id`, the marks before `finance.titles`; `CompanyFinanceCounts` carries `shareholder_reference_prices` and `shareholder_bill_marks`.

`export_sharing` adds `socios_fazendas.csv` (the chosen sócio's id, the farm's name, who chose and when; a removed farm is left out, and the farm's id is never there). The company purge deletes the choices where the company is either side, and `shareholder_farms` counts both, so a farm with no other finance row is purged of them too. The purge of a partner leaves the row, with an id that has no name and counts for nothing.
