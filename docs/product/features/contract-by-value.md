# Contracts by value, without a quantity of sacas (backlog #149)

**Status:** slices 1, 2a (release R1: the migration, and the code that reads contracts by value), 2b (register and update), 2c (figures in reais), 2d (sale at the lousa), 3 (prints), 4 (totals), 5 (assistant) and 6 (export and integration, second contracts release) in code; the screens of 7, 8 and 9 in code for the third, which goes out with the switch on (`CONTRACTS_BY_VALUE_OPEN` in the server, `CONTRACTS_BY_VALUE_OFFERED` on the screens); the harvest closing's lines in reais (AC-8) in code, shown once `GET /harvest-closings/preview` sends `to_deliver_by_value` and `to_receive_by_value`; decided by the user (2026-12-27), empty `quantity` in the database approved: the print warning of slice 3 in code; slice 10 (the charge) waits for #148 · **Track:** Full (money, migration) · **Modules:** `finance`, `printable_forms`, `app` (adapters), `dashboard` (reads), `mcp`, frontend; `fiscal`, `inventory` and `weighing` don't change · **Company kinds:** both (a farm has sale contracts only) · **Rules:** [finance, Contract](../../../backend/crates/finance/docs/contracts.md#contract), [By value](../../../backend/crates/finance/docs/contracts.md#by-value), [Pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#pricing) · Related: [contract-short-close-charge](contract-short-close-charge.md) (#148)

## Problem

Every contract must say how many sacas. The user wants contracts agreed in reais: "quero que eu consiga criar contratos que não tenham uma quantidade de sacas de grãos, mas apenas um valor definido" (2026-12-27). Today people would invent a quantity, which then shows as grain to deliver that nobody agreed.

## Decided by the user (2026-12-27)

Asked whether each load goes at the day's price until the value is reached, or at one closed price: "Pode ser escolhido ou lousa do dia ou um preço fixo". So the value is an amount completed by loads, and whoever registers the contract chooses, **per contract**, the price of the loads:

| Choice (pt-BR) | Price per saca of each load |
|---|---|
| "Lousa do dia" | the company's lousa in effect when that load is bought or sold |
| "Preço fixo" | one price, typed in the contract |

Also decided by the user the same day:

- `quantity` may be empty in the database, explicitly approved. Existing contracts don't change.
- The first version has no troca and no links between purchase and sale contracts.
- A sale contract at "Lousa do dia" has an optional "Adicional por saca", starting at R$ 0,00, as purchase contracts have.
- A contract by value with "Preço fixo" closed before it is complete **may** have the difference charged, with an amount that can be changed (see Charging the difference).

What follows from rules that already exist:

| Situation | Result | Rule |
|---|---|---|
| Which lousa | purchase: the entry in effect on the purchase's date (at its moment, once #96 is built); sale: the entry in effect at the exit's `occurred_at`. The price used is copied and never changes later | [Pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#pricing) |
| No lousa registered that day | the latest entry before it is still in effect; nothing is missing | [BoardPrice](../../../backend/crates/finance/docs/board-price-and-settings.md) |
| No lousa in effect at all | purchase: refused as today (`board_price_missing`), or registered without a price; sale: waits `Pending` and is priced when a lousa in effect at its moment is registered, as a sale to a producer does. Meanwhile it takes nothing off the value | the same |
| A load passes the value | accepted whole, nothing cut or split: "Acima do contrato" | `over_delivered` (ADR 0041 A2) |
| Closed with value left | closes as today; what is left stays visible; nothing is charged unless the person marks it, and only with "Preço fixo" | `close`; #148 |
| Changing the mode, the fixed price or "sacas ou valor" | free until the first purchase, sale or fixação; then `contract_in_use`. The value itself may change later, never below what was delivered | contract `update` |
| When the money is owed (was Q2) | each load makes its own account, by the contract's payment modality; the contract makes none | [Titles](../../../backend/crates/finance/docs/stock-and-pricing.md) |
| Margin | comes only from links, which this contract doesn't have. `effective_price` is the fixed price, or the average of the priced loads. The loads count in the harvest's result as any other | ContractLink; [harvest position](../../../backend/crates/finance/docs/harvest-position.md) |
| Receiving capacity | what is left in reais, directly, in both modes; no lousa needed | [The capacity](../../../backend/crates/finance/docs/receiving-capacity.md) |
| Farm | has no lousa, so its form offers only "Preço fixo" | [company kinds](../../../backend/crates/finance/docs/company-kinds.md) |

**What is new, not a reuse:** a purchase contract at the lousa is today's "a fixar" (lousa plus adicional). A **sale** contract never uses the lousa today: its "a fixar" takes the prices the buyer fixes, typed. "Lousa do dia" in a sale contract is a new way of pricing (slice 2d).

### Charging the difference

The rules of [#148](contract-short-close-charge.md) (an option at the closing, never automatic, unmarked; who owes whom; due date; permission; cancelling; one charge only), with the missing sacas taken from the value:

| Mode | Suggested amount |
|---|---|
| "Preço fixo" | missing sacas = value left ÷ fixed price; amount = missing sacas × (lousa of the closing day − fixed price). The person may change it, above 0. When the lousa isn't above the price, or there is none (a farm never has one), the field starts empty and is typed |
| "Lousa do dia" | **nothing to charge, and the option doesn't appear:** the missing sacas would be priced at the very lousa they would be compared with, so the difference is always zero. The API refuses a charge |

Example: 005/2026 at R$ 118,00 fixed, closed with R$ 64.000,00 left and the lousa at R$ 125,00: 64.000 ÷ 118 = 542,37 sc; × R$ 7,00 = R$ 3.796,61.

## What the code assumes today: the quantity always exists

Paths under `backend/crates/finance/src/` unless said. Slice 1 handled the reads.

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
- As a grain buyer, I want to choose in each contract between the lousa of the day and one fixed price, so that each load is worth what we agreed.
- As the owner, I want to see how much of the value was already delivered and how much is left, so that I know when it is done.

## Acceptance criteria

Example: purchase contract 005/2026, João, Soja 2025/26, R$ 100.000,00.

- **AC-1** The form asks "O contrato é por": "Quantidade de sacas" (preselected, as today) or "Valor em reais". By value, "Valor do contrato" is required, above 0, and there is no quantity. The API accepts exactly one of the two, 422 `invalid` otherwise.
- **AC-2** Given the existing contracts, then none changes: same figures, screens, exports, prints.
- **AC-3** **Price of the loads:** by value, "Preço de cada carga" is required, with neither choice preselected: "Lousa do dia" or "Preço fixo". "Preço fixo" requires "Preço por saca", above 0; "Lousa do dia" has no price, and the API refuses one (422 `invalid`). In a farm only "Preço fixo" is offered.
- **AC-3a** **Lousa do dia:** given the lousa at R$ 120,00 on the 10th and R$ 125,00 on the 12th, when João's loads of 300 sc are bought on the 10th and on the 12th, then they are worth R$ 36.000,00 and R$ 37.500,00. A load of the 11th takes R$ 120,00. A new lousa never changes a load already priced. "Adicional por saca" is optional, starts at R$ 0,00, isn't negative, and is added to the lousa, in purchase and sale contracts: with R$ 2,00, the load of the 10th takes R$ 122,00.
- **AC-3b** **Preço fixo:** given R$ 118,00 in the contract, then every load takes R$ 118,00, whatever the lousa.
- **AC-3c** **No lousa in effect:** a purchase is refused or registered without a price, as today; a sale waits without a price and is priced by itself when a lousa in effect at its moment is registered.
- **AC-4** **Delivered:** given the load of R$ 36.000,00, then "Entregue R$ 36.000,00 (300,00 sc)" and "Falta entregar R$ 64.000,00". Never an estimate in sacas. It sums the loads' gross value, before withheld taxes. A load reversed gives its value back and counts in neither figure, sacas or reais; a contract by quantity keeps today's rule.
- **AC-5** **A load without a price** shows as "150,00 sc sem preço" and takes nothing off until it is priced.
- **AC-6** **Complete:** when the delivered value reaches the contract's; above it, "Acima do contrato: R$ 2.000,00". The last load may pass the value, as sacas may today; nothing is refused or cut. The contract stays open until someone closes it.
- **AC-7** **Fixações:** a contract by value has none in either mode (`fixation_not_allowed`), so "Por fixação" isn't offered as payment in a sale contract by value.
- **AC-7a** **Changes:** given a purchase, sale or fixação in the contract, when someone changes "sacas ou valor", the mode, the fixed price or the adicional, then 422 `contract_in_use`; before, it is free. The value may be changed at any time while open, never below what was delivered (`contract_quantity_below_used`, with the text "O valor não pode ficar abaixo do que já foi entregue.").
- **AC-8** **Totals in sacas** (contracts' totals, dashboard, harvest position, "Faltam … para cobrir as vendas"): what was **delivered** counts in sacas as always; what is **left** counts in no saca figure, in both modes, and appears apart: "Mais R$ 64.000,00 em 1 contrato por valor"; a dashboard card says "Sem contar contratos por valor.". The farm's position: "Vendido em contrato" counts every contract and what was delivered on the ones by value; what is left of them appears apart, with "A vender desconta só o que já foi entregue nos contratos por valor."
- **AC-9** **Receiving capacity:** a sale contract by value adds what is left of its value, directly, never below 0. Loads delivered without a price add nothing until priced. A purchase contract adds nothing, as today.
- **AC-10** **Coverage bar, links and margin:** a contract by value can't be linked (`contracts_not_linkable`) and shows no coverage bar nor "Margem bruta".
- **AC-11** **Barter:** refused in a contract by value, "A troca precisa de contrato por quantidade."
- **AC-12** **Commission:** per saca and percentage work as today; a fixed amount is owed whole, and "por saca" shows "—".
- **AC-13** **Payment:** each load creates its account by the contract's modality, as today; the contract creates none.
- **AC-14** **Fiscal note:** no change: a note comes from the load's sale, with its real quantity and price.
- **AC-15** **Exports:** the contracts' CSV gains "Contrato por", "Valor do contrato" and "Preço de cada carga"; "Quantidade (kg)" is empty, never 0.
- **AC-16** **Printed templates:** "Quantidade (sacas)" and "Quantidade (kg)" print "—"; "Valor total" prints the contract's value; the price prints "Lousa do dia" or the fixed price; a new variable "Quantidade ou valor". Before issuing a template that uses a quantity, the screen warns. Issued documents never change.
- **AC-17** **Close:** given R$ 64.000,00 left, when the contract is closed, then it closes as today, the dialog and the contract show "Faltaram R$ 64.000,00", and no account is created unless the person marks the charge.
- **AC-17a** **Charge, "Preço fixo"** (slice 10): given the example above, then the dialog offers "Cobrar a diferença" unmarked and, once marked, shows "542,37 sc que faltaram × (R$ 125,00 da lousa − R$ 118,00 do contrato)" and R$ 3.796,61, which can be changed. In this purchase contract, João owes: one conta a receber from him, in the same transaction as the closing. #148's AC-3 to AC-12, AC-14 to AC-16, AC-18 (in a sale contract, whoever closes chooses who owes) and AC-19 to AC-23 hold.
- **AC-17b** **No suggestion:** given the lousa at R$ 118,00 or below, or no lousa, then the amount starts empty and is required, above 0, once the charge is marked.
- **AC-17c** **"Lousa do dia", complete or over:** the option doesn't appear, and the API refuses a charge with 422 `invalid`, "O contrato não tem diferença a cobrar.".
- **AC-18** Assistant and keys: same permissions; the preview says "Contrato por valor: R$ 100.000,00, sem quantidade de sacas." and "Preço de cada carga: lousa do dia." (with an adicional, "lousa do dia mais R$ 2,00 por saca.") or "Preço fixo: R$ 118,00 por saca." The assistant never picks the mode by itself: without it, the preview says "Preço de cada carga: falta informar." and it asks.
- **AC-19** **Several buyers** on a sale contract by value: only with "Preço fixo", as today's rule of fixed price.

## Data model (for the Architect)

| Change | Kind | Needs the user? |
|---|---|---|
| `agreed_value BIGINT`, nullable, `> 0` | new column | no |
| `quantity` stops being `NOT NULL`, with a `CHECK` that exactly one of `quantity` and `agreed_value` is set | **loosens** a rule of a production column; no row written, nothing lost | **approved explicitly by the user, 2026-12-27** |
| The price mode. "Preço fixo" is today's `pricing = fixed` with `price_per_sack`. "Lousa do dia" in a purchase contract is today's `to_be_fixed` with `premium`. In a sale contract it needs a value of its own (in `pricing` or in a new column): `to_be_fixed` there means the buyer's fixações, and reading one as the other would price wrong | new data; a wider `CHECK` on `pricing` | no |
| `premium` in a sale contract at the lousa: `contracts_premium_pricing_check` ties it to purchases today | a wider `CHECK` | no |

- Every existing contract keeps its quantity and pricing. Never a fake quantity (0 or 1). The migration proves first, with a `DO` block, that every row satisfies the new `CHECK`s (`backend/docs/production-data.md`).
- **Going back:** once one contract by value exists, the previous version fails to read the contracts, for the empty quantity and for the new mode alike. An older `api` also refuses to start on a database with a migration it doesn't know. So the whole migration, and the code that reads it, go out one release before anything can write.

## Compatibility

Old screen, new API: shows a contract by value with 0 or an empty quantity, so creating is released only after the screens. New screen, old API: the register is refused for lack of quantity; nothing is saved.

## Slices

In the order they can be released. Four releases: **R1** reads, **R2** does everything with creation switched off, **R3** switches it on, **R4** charges. "Switched off" means the API refuses to register or update a contract by value.

**R1: read before writing**

- **1. Empty quantity (in code).** Backend: reads a contract without a quantity everywhere above. Screen: nothing. Live before: nothing.
- **2a. Migration and reading (in code).** Backend: the whole migration (Data model) and the code that reads the value, the new mode and the adicional of a sale; nothing writes them. Screen: nothing. Live before: nothing; it goes out with 1. The new mode is a new value in a closed list, so this release only reads it.

**R2: everything, creation switched off** (needs R1 live)

- **2b. Register and update.** Backend: "sacas ou valor", the mode, the adicional, and the refusals of troca, links and fixação (AC-1 to AC-3, AC-7, AC-7a, AC-10, AC-11, AC-19), behind the switch. Screen: nothing. Live before: R1.
- **2c. Figures in reais.** Backend: delivered, left, complete, over, close, one account per load, for "Preço fixo" and for purchases at the lousa (AC-3a to AC-6, AC-13, AC-17). Screen: nothing. Built after 2b.
- **2d. Sale at the lousa.** Backend: prices the load with the lousa of the exit's moment plus the adicional; without a lousa, it waits and is priced when one is registered (AC-3a, AC-3c). Screen: nothing. Built after 2c.
- **3. Prints (in code).** Backend: the templates' variables (AC-16). Screen: the warning before issuing a template that uses a quantity.
- **4. Totals.** Backend: contracts' totals, dashboard, harvest position, capacity, commission (AC-8, AC-9, AC-12). Screen: in 8. Built after 2c.
- **5. Assistant (in code).** Backend: the preview's sentences (AC-18). Screen: nothing. Built after 2b, beside 4.
- **6. Export and integration.** Backend: the CSV (AC-15), `openapi.json`, `schema.ts`. Screen: nothing. Built after 2d, 4 and 5.
- **7. Contract screens.** Backend: nothing. Screen: the list, the page, the selects, fixação and link show reais when there is no quantity. Built after 6 and the designer.
- **8. Totals screens.** Backend: nothing. Screen: the totals panel and the farm's position. Built after 6 and #114, beside 7.

**R3: switched on** (needs R2 live, so that no screen left open shows 0 sacas)

- **9. The form (in code).** Backend: the switch is on. Screen: "O contrato é por" and "Preço de cada carga" (AC-1, AC-3). From here the system never goes back past R1.

**R4: the charge** (needs R3 and #148 live on contracts by quantity)

- **10. Charging the difference.** Backend: `close` accepts the charge for "Preço fixo", with #148's title origin, amount suggested from the value (AC-17a to AC-17c), and the assistant's preview. Screen: the option in the closing dialog. Live before: #148's slices 1, 3 and 5 for purchase contracts, and 4 for sale contracts; no migration of its own. Until then, closing works without the charge.

## Out of scope

Turning an existing contract into one by value; an estimate in sacas by the lousa; the sócios' and service contracts; "Lousa do dia" in a sale contract by quantity; typed fixações in a contract by value.

## Open questions

None. Q1, Q3, Q4 and the approval were answered by the user (2026-12-27); Q2 follows the existing rule of the accounts.

Who owes in a sale contract closed short (slice 10) was answered too, the same day: whoever closes chooses each time, with neither preselected ([#148](contract-short-close-charge.md), AC-18).
