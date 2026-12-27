# Contracts by value, without a quantity of sacas (backlog #149)

**Status:** slice 1 (the code reads an empty quantity) in code; the rest waits for Q1 to Q3 and for the approval to let `quantity` be empty · **Track:** Full (money, migration) · **Modules:** `finance`, `printable_forms`, `app` (adapters), `dashboard` (reads), `mcp`, frontend; `fiscal`, `inventory` and `weighing` don't change · **Company kinds:** both (a farm has sale contracts only) · **Rules:** [finance, Contract](../../../backend/crates/finance/docs/contracts.md#contract) · Related: [contract-short-close-charge](contract-short-close-charge.md) (#148)

## Problem

Every contract must say how many sacas. The user wants contracts agreed in reais: "quero que eu consiga criar contratos que não tenham uma quantidade de sacas de grãos, mas apenas um valor definido" (2026-12-27). Today people would invent a quantity, which then shows as grain to deliver that nobody agreed.

## What the words leave open

"Valor definido" can mean two different contracts (**Q1**):

- **(a) A value to complete with grain:** R$ 100.000,00 of soja; each load has a price per saca and takes its value off, until the R$ 100.000,00 are reached.
- **(b) A closed price for the whole lot:** R$ 100.000,00 for whatever comes, with no price per saca.

The criteria below are for (a), the recommendation. With (b), the price per saca exists only at the end, and AC-3 to AC-9 are written again.

## What the code assumes today: the quantity always exists

Paths under `backend/crates/finance/src/` unless said.

| Place | With no quantity |
|---|---|
| Table `finance.contracts.quantity`: `migrations/20261015200000_create_finance_tables.up.sql:135` | `NOT NULL`, `> 0` |
| Entity: `enterprise/entities/contract.rs:132` (`i64`), `:188` (`check_quantity`, also when reading a row), `:586` (barter) | refuses it |
| Reading a row: `infra/database/contract_repository.rs:226`; `infra/database/contract_print.rs:125`; `infra/database/export/mod.rs:835` | **one `NULL` breaks the whole list, picker, and export** |
| `complete` filter: `infra/database/contract_repository.rs:69` | `>= NULL`: the contract vanishes from both "completos" and "não completos" |
| Totals: `contract_repository.rs:121` · dashboard: `infra/database/dashboard_queries.rs:167`, `:169`, `:217` | `GREATEST(NULL, 0)` is 0: "nothing left to deliver", **silently wrong** |
| Figures: `usecases/contract/figures.rs:184`, `:185`, `:188`, `:214`, `:231`, `:238` · `usecases/contract/register.rs:95`, `:103` | complete, over-delivered, uncovered, commission per saca |
| Over-delivered on sales and purchases: `usecases/mod.rs:591` | the same |
| Limits: `usecases/contract/update.rs:204` · `usecases/fixation/register.rs:122` · `usecases/contract_link/mod.rs:118` | fixação, link, and lower-quantity limits |
| Receiving capacity: `usecases/receiving_capacity.rs:454` | left × price |
| Commission of a fixed amount: `enterprise/value_objects/commission_rate.rs:132`, `:152` | shared by the contract's quantity |
| API: `infra/http/contract.rs:311`, `:337`, `:396` · `infra/http/contract_link.rs:75` · `infra/http/common.rs:136` | `quantity` is required in the answer |
| Print: `infra/database/contract_print.rs:64`, `:81` · `app/src/adapters/finance_contract_print_source.rs:102`, `finance_contract_picker.rs:98` · `printable_forms/src/enterprise/services/document_snapshot.rs:173`, `application/usecases/issue/contracts.rs:76` | variables "Quantidade (sacas)" and "(kg)" |
| Screens (`frontend/src/features/finance/`): `components/contract-form.tsx:339`, `:1421`; `contract-page.tsx:154`, `:315`, `:346`, `:471` to `:490`, `:696`; `contracts-page.tsx:335`, `:775`, `:788`; `contract-parts.tsx:123`; `contract-select.tsx:50`, `:56`; `contract-link-dialog.tsx:483`; `fixation-dialog.tsx:108`, `:377`; `farm-harvest-position-page.tsx:107`, `:126`, `:148`; `lib/contracts.ts:290`; `lib/farm-position.ts:18`, `:23` | show or subtract the quantity |

Other test-only uses and the sócios' contracts (`partner_contracts`, their own table) aren't listed.

## User stories

- As a grain buyer, I want to register a contract of R$ 100.000,00 in soja without typing sacas, so that the system says what was agreed.
- As the owner, I want to see how much of the value was already delivered and how much is left, so that I know when it is done.

## Acceptance criteria (on the recommended answers)

Example: purchase contract 005/2026, João, Soja 2025/26, R$ 100.000,00.

- **AC-1** The form asks "O contrato é por": "Quantidade de sacas" (preselected, as today) or "Valor em reais". By value, "Valor do contrato" is required, above 0, and there is no quantity. The API accepts exactly one of the two, 422 `invalid` otherwise. The choice doesn't change after the first delivery or fixação.
- **AC-2** Given the existing contracts, then none changes: same figures, screens, exports, prints.
- **AC-3** **Price per saca:** as today, fixed in the contract or a fixar; the value only replaces the quantity as the limit.
- **AC-4** **Delivered:** given a load of 300 sc at R$ 120,00, then "Entregue R$ 36.000,00 (300,00 sc)" and "Falta entregar R$ 64.000,00". Never an estimate in sacas.
- **AC-5** **A load without a price** shows as "150,00 sc sem preço" and takes nothing off until it is priced.
- **AC-6** **Complete:** when the delivered value reaches the contract's; above it, "Acima do contrato: R$ 2.000,00". The last load may pass the value, as sacas may today; nothing is refused or cut. The contract stays open until someone closes it.
- **AC-7** **Fixações** of a sale contract: the sum of their values can't pass the contract's value (`fixation_exceeds_contract`).
- **AC-8** **Totals in sacas** (contracts' totals, dashboard, harvest position, "Faltam … para cobrir as vendas"): what was **delivered** counts in sacas as always; what is **left** counts in no saca figure and appears apart: "Mais R$ 64.000,00 em 1 contrato por valor". The farm's position: apart from "Vendido em contrato", with "A vender não desconta contratos por valor."
- **AC-9** **Receiving capacity:** a sale contract by value adds what is left of its value, directly.
- **AC-10** **Coverage bar and links:** a contract by value can't be linked (`contracts_not_linkable`) and shows no coverage bar (Q3).
- **AC-11** **Barter:** refused in a contract by value, "A troca precisa de contrato por quantidade." (Q3).
- **AC-12** **Commission:** per saca and percentage work as today; a fixed amount is owed whole, and "por saca" shows "—".
- **AC-13** **Payment** (Q2, a): each load creates its account by the contract's modality, as today; the contract creates none.
- **AC-14** **Fiscal note:** no change: a note comes from the load's sale, with its real quantity and price.
- **AC-15** **Exports:** the contracts' CSV gains "Contrato por" and "Valor do contrato"; "Quantidade (kg)" is empty, never 0.
- **AC-16** **Printed templates:** "Quantidade (sacas)" and "Quantidade (kg)" print "—"; "Valor total" prints the contract's value; a new variable "Quantidade ou valor". Before issuing a template that uses a quantity, the screen warns. Issued documents never change.
- **AC-17** **Close:** as today; what is left in reais stays visible. Charging it (#148) comes later.
- **AC-18** Assistant and keys: same permissions; the preview says "Contrato por valor: R$ 100.000,00, sem quantidade de sacas."

## Data model (for the Architect)

- A new nullable `agreed_value BIGINT` (`> 0`) and `quantity` allowed to be empty, with a `CHECK` that exactly one is set. No row is written; every existing contract keeps its quantity. Never a fake quantity (0 or 1).
- Making `quantity` nullable adds no column: it **loosens** a rule and loses nothing, so it isn't a drop or a narrowing; state it in the task anyway. A separate table is the strictly additive alternative, at the cost of joining it in every place above.
- **Going back:** once one contract by value exists, the previous version fails to read the contracts. So slice 1 (reading) goes out and stays before any can be created. An older `api` also refuses to start on a database with a migration it doesn't know: so the migration of slice 2 goes out in a release of its own, or with slice 1, before the release that switches creation on. Alone, slice 1 changes nothing a user sees and protects nothing yet.

## Compatibility

Old screen, new API: shows a contract by value with 0 or an empty quantity, so creating is released only after the screens. New screen, old API: the register is refused for lack of quantity; nothing is saved.

## Slices

| # | What | Needs | Can run beside |
|---|---|---|---|
| 1 | The code tolerates an empty quantity everywhere above, behaving the same for today's contracts: an optional quantity in the entity, SQL reads. The enum "quantity or value" comes with the value's column, in slice 2; until slice 3 such a contract isn't offered for printing | the Architect; **no answer needed** (true for Q1 a and b) | the designer; #114 |
| 2 | Migration, register and update, `complete`, figures (AC-1 to AC-7, AC-10, AC-11), creation still switched off | 1, Q1 to Q3 | 3 |
| 3 | Prints (AC-16): `printable_forms`, the two adapters | 1 | 2 |
| 4 | Totals, dashboard, harvest position, capacity, commission (AC-8, AC-9, AC-12) | 2 | 5 |
| 5 | Preview (AC-18), in `mcp` | 2 | 4 |
| 6 | Export (AC-15); integration: `openapi.json`, `schema.ts` | 4, 5 | — |
| 7 | Screens: list, page, selects, fixação, link | 6, the designer | 8 |
| 8 | Screens: farm's position, totals panel | 6, #114 | 7 |
| 9 | The form, and creation switched on (AC-1) | 7, 8 | — |

## Out of scope

Turning an existing contract into one by value; an estimate in sacas by the lousa; the sócios' and service contracts.

## Open questions

1. **Q1. What does "valor definido" mean?** (a, **recommended**) an amount to complete with grain, each load at its price. (b) one closed price for the whole lot, whatever the quantity.
2. **Q2. When is the money owed?** (a, **recommended**) at each load, as today. (b) the whole value becomes one account when the contract is registered and the loads take it off: shows the full commitment at once, but looks like a debt before any grain arrives, and needs a new way of taking off the loads.
3. **Q3. In the first version, may it go without troca and without linking purchase and sale contracts?** (a, **recommended**) yes: both are counted in sacas; ships sooner. (b) no: a rule to convert reais into sacas has to be decided first.
