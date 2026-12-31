# Fields (talhões): what each field cost, when each application was made, and what it yielded

**Status:** built (slices 1 to 4) · **Modules:** new `farming` (`Farm` only); `inventory` (the safra's type; an application's exits and their undo); `finance` (slice 3: a plantio on a manual payable or lançamento); `shared_kernel` (the application's events); `data_export` (the `lavoura/` folder); `app` (wiring, ports) · **Company kinds:** `Farm`

Rules: [farming](../../../backend/crates/farming/CLAUDE.md) ([fields and plantings](../../../backend/crates/farming/docs/fields-and-plantings.md), [applications](../../../backend/crates/farming/docs/applications.md), [harvest records](../../../backend/crates/farming/docs/harvest-records.md), [costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md), [integration](../../../backend/crates/farming/docs/integration.md)); [inventory, Harvest](../../../backend/crates/inventory/docs/products-and-harvests.md#harvest) (the type) and [Field applications](../../../backend/crates/inventory/docs/tickets-and-purchases.md#field-applications); [finance, the expenses of a talhão](../../../backend/crates/finance/docs/planting-expenses.md); [shared_kernel, Catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog); [production data](../../../backend/docs/production-data.md).

## Problem

The user (relayed in English):

> "We need to add fields (talhões) on the farm; a super important piece of information is how much was spent on each field, when it was applied, etc."

Who has it: the farm's owner and manager. The system knew what each safra consumed from the stock (`used_in_harvest_id`), but not which talhão; so they couldn't tell which talhão costs more, which yields more, or what a saca cost on each.

Evidence:

| Source | What it shows |
|---|---|
| Their field-efficiency sheet | per talhão (Talhão A): "Q/bomba 10", start and end dates, and per product the dose per alqueire and per bomba: Disperse 100 ml / 1 L, Paxeo 130 g / 1,3 kg, Xeque Mate HT 5 L / 50 L, Cletodim 2,5 L / 25 L, Aureo 800 ml / 8 L (each dose per bomba is 10 times the dose per alqueire: one bomba covers 10 alqueires) |
| The scale procedure at the cerealista | the producer may note the talhão on the ticket ("PARAUNA, TALHÃO A") |
| The owners' files | the harvest tickets are filed per talhão |

## Decisions

| Topic | Decision | Where |
|---|---|---|
| Talhões and what matters | the farm registers its talhões; what each spent, and when each application was made | farming |
| Area | kept in hectares (as m²), shown also in alqueire paulista (2,42 ha) and alqueire mineiro (4,84 ha) | [Area](../../../backend/crates/farming/docs/fields-and-plantings.md#area) |
| Module (F1) | a new module `farming`, `Farm` only; an application asks `inventory` for its exits by event | [farming](../../../backend/crates/farming/CLAUDE.md) |
| Shortage (F2) | the balances are checked before saving (422 at once); a stock changed meanwhile ends "Recusada", and it can be sent again | [The stock](../../../backend/crates/farming/docs/applications.md#the-stock) |
| Bombas and doses (F3, the recommendation) | "alqueires por bomba" optional; the dose per area in ha, alq. paulista (first), or alq. mineiro; the dose per bomba and the number of bombas computed | [ApplicationItem](../../../backend/crates/farming/docs/applications.md#applicationitem) |
| Propriedades (F4) | "a farm can have more than one property": an optional propriedade on each talhão | [Property](../../../backend/crates/farming/docs/fields-and-plantings.md#property) |
| Plantios and corn types (F5) | one crop per talhão per safra; planted area at most the talhão's; planting date and cultivar optional. "Corn has several types": a safra gets a type (1ª safra/verão, 2ª safra/safrinha, 3ª safra), and safras of the same crop and different types may overlap | [Planting](../../../backend/crates/farming/docs/fields-and-plantings.md#planting), [inventory, Harvest](../../../backend/crates/inventory/docs/products-and-harvests.md#harvest) |
| What is typed (F6) | the dose per area and the area applied; the total suggested and editable; an optional operation and notes | [ApplicationItem](../../../backend/crates/farming/docs/applications.md#applicationitem) |
| Fixing (F7) | cancel (the products return at the cost they left with) and register again | [The stock](../../../backend/crates/farming/docs/applications.md#the-stock) |
| Expenses (F8) | manual payables and outgoing lançamentos, one plantio each, at their total less the discounts and what wasn't charged (user, 2026-12-30), whatever the due date | [finance, Linking](../../../backend/crates/finance/docs/planting-expenses.md#linking) |
| Colheita (F9) | typed in the farm, one record per load (or a total) | [HarvestRecord](../../../backend/crates/farming/docs/harvest-records.md#harvestrecord) |
| Productivity weight (F10) | peso final, after the discounts; peso líquido shown beside | [costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md#the-figures) |
| Cost per saca (F11) | the talhão's own costs, plus **salaries shared among talhões through the payroll allocation** (user, 2026-11-05): a talhão's share goes to the planting of the season covering the month ([payroll](payroll.md) AC-47); no other shared cost is added | [costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md) |
| Colheita and the stock (F12) | no stock movement | [harvest records](../../../backend/crates/farming/docs/harvest-records.md) |
| Area inputs | open in alqueire paulista, switchable to ha or alqueire mineiro; storage stays in hectares | [Area](../../../backend/crates/farming/docs/fields-and-plantings.md#area) |
| The comparison's costs per area (decided A) | per ha, per alq. paulista, and per alq. mineiro, in each row and in the totals | [costs and yield, Usecases](../../../backend/crates/farming/docs/costs-and-yield.md#usecases) |
| Data in production | additive only | Notes for the team |

## Slices

| Slice | Delivers | Modules |
|---|---|---|
| 1 | Propriedades, talhões (area in ha and both alqueires), plantios per safra, and the safra's type | `farming`; `inventory` (the type); `data_export`, `app`; frontend shared |
| 2 | Aplicações: products leave the farm's own stock at their average cost; each plantio's cost, with the dates | `farming`, `inventory`, `shared_kernel`, `app` |
| 3 | Despesas do talhão: a manual payable or outgoing lançamento names a plantio, counted in its cost | `finance`, `farming`, `app` |
| 4 | Colheita por talhão: productivity, cost per saca, and the safra's comparison between talhões | `farming` |

Each slice is usable on its own: slice 2 already answers "how much was spent on each talhão, and when".

## User stories

- As a farm manager, I want to register the farm's propriedades and talhões with their area in hectares and alqueires, so that every record refers to the same plots.
- As a farm manager, I want to say what each talhão has in each safra (soja, milho verão, milho safrinha), so that its costs and harvest go to the right crop.
- As a farm manager, I want to record an application (talhão, dates, products, doses) and have the products leave the stock, so that I type it once and the stock stays right.
- As a farm owner, I want each talhão's cost per safra, with the date of every application, so that I know where the money went.
- As a farm owner, I want to tie a service or an expense (aerial spraying, hired harvesting) to a talhão, so that its cost is complete.
- As a farm owner, I want each talhão's harvest, productivity, and cost per saca, so that I compare talhões and plan the next safra.

## Acceptance criteria

Texts in quotes are pt-BR; the designer may adjust the screens' wording, not the API's messages.

### Slice 1: propriedades, talhões, plantios, the safra's type

- **AC-1** Given a farm, when the manager registers "Talhão A" in the propriedade "Paraúna" typing 100 alqueires paulistas, then it is kept as 2.420.000 m², and the screens show "242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro"; typing 242 ha or 50 alqueires mineiros keeps the same area. Every area input opens in alqueire paulista and can be switched to ha or alqueire mineiro; storage stays in hectares (m²) ([Area](../../../backend/crates/farming/docs/fields-and-plantings.md#area)).
- **AC-2** Given an area of zero or below, then 422 `invalid` on `area_m2` ("A área deve ser maior que zero."); an empty area reads "Informe a área do talhão."; a name empty, with a control character, or past 200 characters is 422 `invalid` (past 200: "O nome deve ter no máximo 200 caracteres.") ([Errors](../../../backend/crates/farming/docs/fields-and-plantings.md#errors)).
- **AC-3** Given "Talhão A" in Paraúna, when another talhão of Paraúna gets that name, then 409 `field_name_in_use`; a "Talhão A" in another propriedade, or without one, is accepted ([Field](../../../backend/crates/farming/docs/fields-and-plantings.md#field)).
- **AC-4** Given a grain merchant company, then the menu has no Lavoura, and `farming`'s routes answer 404 ([Company kinds](../../../backend/crates/farming/CLAUDE.md#company-kinds)).
- **AC-5** Given the farm's safras "Milho verão 2025/26" (1ª safra, 01/09/2025 to 31/07/2026) and "Milho safrinha 2026" (2ª safra, 01/01/2026 to 31/08/2026), then both are kept although their periods cross; another corn safra of the 2ª safra crossing "Milho safrinha 2026" answers 422 `harvest_overlap` ("O período se sobrepõe ao da safra Milho safrinha 2026, da mesma cultura e do mesmo tipo."); safras without a type keep the old rule among themselves ([inventory, Harvest](../../../backend/crates/inventory/docs/products-and-harvests.md#harvest)).
- **AC-6** Given Talhão A and the safras "Soja 2025/26" and "Milho safrinha 2026", when the manager adds both plantios, then Talhão A shows both, each with its crop and type (from the safra) and a planted area that starts as the talhão's and may be lower; a higher one answers 422 `invalid` ("A área plantada não pode passar da área do talhão.") ([Planting](../../../backend/crates/farming/docs/fields-and-plantings.md#planting)).
- **AC-7** Given Talhão A already in "Soja 2025/26", when another plantio of it in that safra is added, then 409 `planting_exists` ("O talhão já tem plantio nesta safra.").
- **AC-8** Given a plantio, when the talhão's area changes, then the plantio keeps its planted area, and so do its figures ([Planting](../../../backend/crates/farming/docs/fields-and-plantings.md#planting)).
- **AC-9** Given a talhão with plantios, when it is removed, then it leaves the lists, its history stays, and its plantios take no new application or colheita (422 `field_removed`); a plantio with applications, colheitas, or `finance` expenses can't be removed (422 `planting_in_use`) ([Usecases](../../../backend/crates/farming/docs/fields-and-plantings.md#usecases)).
- **AC-9a** (#39, decided 2026-10-26) Given plantio "Talhão A · Soja 2025/26" whose only expense, a payable of R$ 1.500,00, was removed in `finance`, when the owner purges the plantio, then it answers as a purge, the plantio leaves the lists and `GET /plantings/{id}` answers 404, but the plantio is kept as a soft delete, the removed payable still shows "Talhão A · Soja 2025/26" as its plantio, and the audit records `farming.planting.purge` with the plantio before it; a member who isn't the owner gets 403; a plantio with an expense not removed still answers 422 `planting_in_use` ([Usecases](../../../backend/crates/farming/docs/fields-and-plantings.md#usecases)).

### Slice 2: aplicações and the talhão's cost

- **AC-10** Given the farm's own stock with 30 L of Disperse worth R$ 1.500,00 and the plantio Talhão A · Soja 2025/26 (100,00 alq. paulista), when the manager registers an application from 10/11/2025 to 11/11/2025, 10 alqueires por bomba, with Disperse at 100 ml per alqueire paulista, then the form suggests 10 L, 1 L por bomba, and 10,00 bombas; once saved, it is "Requested", then "Posted": 10 L leave the farm's own stock at R$ 500,00 on 10/11/2025, used in Soja 2025/26, and 20 L worth R$ 1.000,00 remain ([ApplicationItem](../../../backend/crates/farming/docs/applications.md#applicationitem), [Field applications](../../../backend/crates/inventory/docs/tickets-and-purchases.md#field-applications)).
- **AC-11** Given the sheet's five products in one application, then all of them leave the stock together, or none does.
- **AC-12** Given the suggested 10 L, when the manager types 9,5 L, then 9,5 L leave the stock, and the dose stays as typed.
- **AC-13** Given only 5 L of Disperse in stock, when the application is saved, then 422 `insufficient_stock` ("Saldo insuficiente de Disperse no estoque.") and nothing is written; given a balance taken between the check and the exits, then the application ends "Rejected" with that message, and "Lançar de novo" (`resend`) works once the stock has it ([The stock](../../../backend/crates/farming/docs/applications.md#the-stock)).
- **AC-14** Given a `Grain` product, then 422 `invalid` ("Escolha um insumo do estoque da fazenda."); a product twice, "Este produto já está na aplicação."; seeds, fertilizers, agrochemicals, biologicals, and fuel are accepted ([Errors](../../../backend/crates/farming/docs/applications.md#errors)).
- **AC-15** Given a start date in the future, or an end before the start, then 422 `invalid`; the products leave the stock at the start of the start date (Brasília).
- **AC-16** Given a posted application, when the manager cancels it, then it becomes "ReversalRequested", then "Canceled": its products are back in the stock with the cost they left with, and it stays listed with its items; canceling it again answers 422 `application_canceled`; canceling one still waiting for the stock answers 422 `application_awaiting_stock`; a rejected one is canceled at once. Given the stock refuses the cancellation, then the application is back in "Posted" and the page says why: `movement_not_found` "O estoque não encontrou as saídas desta aplicação. O cancelamento não foi feito.", `invalid` "O estoque não conseguiu devolver os produtos desta aplicação. O cancelamento não foi feito.", any other code "O estoque recusou o cancelamento. Código: {código}"; the cancel can be tried again ([The stock](../../../backend/crates/farming/docs/applications.md#the-stock), [Errors](../../../backend/crates/farming/docs/applications.md#errors)).
- **AC-17** Given an application's exit, then `POST /movements/{id}/reverse` answers 422 `movement_not_reversible`: it is undone only by canceling the application ([Field applications](../../../backend/crates/inventory/docs/tickets-and-purchases.md#field-applications)).
- **AC-18** Given posted applications on Talhão A in Soja 2025/26, then its costs list each one with its dates, operation, products, doses, quantities, and costs, newest first, with the total and the cost per ha and per alqueire; canceled ones don't count; `GET /harvests/{id}/costs` includes the same exits ([costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md#usecases)).
- **AC-19** Given a product registered in the stock at R$ 0,00, then its application costs R$ 0,00, and the cost screen marks it "Sem custo no estoque".

### Slice 3: despesas do talhão

- **AC-20** Given a farm's manual payable "Pulverização aérea" of R$ 12.000,00 with the plantio Talhão A · Soja 2025/26, then Talhão A's costs in that safra show it under "Despesas" at R$ 12.000,00, less its discounts and what the supplier didn't charge (user, 2026-12-30), paid or not, dated by its first due date ([finance, Linking](../../../backend/crates/finance/docs/planting-expenses.md#linking), [costs and yield](../../../backend/crates/farming/docs/costs-and-yield.md)).
- **AC-21** Given a manual outgoing lançamento with a plantio, then it counts the same way, dated by its date.
- **AC-22** Given a receivable, an incoming lançamento, or a generated title, when it names a plantio, then 422 `invalid` on `planting_id` ("Só contas a pagar e saídas lançadas à mão podem ser de um talhão."); a plantio that doesn't exist in the company answers 404.
- **AC-23** Given the payable's plantio changed or cleared, or the payable removed, then the talhão's costs follow at once; a title and a lançamento carry `planting_name` ("Talhão A · Soja 2025/26"), and their lists filter by `planting_id`.

### Slice 4: colheita, produtividade, custo por saca

- **AC-24** Given the plantio Talhão A · Soja 2025/26 with 242,00 ha planted, when the manager records its loads (date, the cerealista's ticket code, peso líquido and peso final, the destination) totalling 871.200 kg of peso final, then Talhão A shows 14.520,00 sacas, 60,00 sc/ha, 145,20 sc/alq. paulista, and 290,40 sc/alq. mineiro ([The figures](../../../backend/crates/farming/docs/costs-and-yield.md#the-figures)).
- **AC-25** Given that colheita and Talhão A's cost of R$ 653.400,00, then the cost per saca is R$ 45,00 and the cost per ha R$ 2.700,00.
- **AC-26** Given a peso final above the peso líquido, a weight of zero or below, or a date in the future, then 422 `invalid` ([HarvestRecord](../../../backend/crates/farming/docs/harvest-records.md#harvestrecord)). Given a peso líquido above 100 t (100.000 kg), then 422 `invalid` on the weight ("O peso não pode passar de 100 toneladas.").
- **AC-26a** Given a peso líquido of 60.000 kg to 100.000 kg, typed or changed, then the system asks to confirm it, and saves only when confirmed; 59.999 kg doesn't ask, and editing something else of a heavy colheita doesn't either. Given a ticket code already in another colheita of the company, ignoring case, then it asks too, showing that one's date, talhão, and weight; removed colheitas, an empty code, and the one being edited don't count ([Confirmations](../../../backend/crates/farming/docs/harvest-records.md#confirmations)).
- **AC-27** Given a colheita recorded, then the stock doesn't change.
- **AC-28** Given the safra Soja 2025/26, then the comparison lists every plantio with its area, cost, cost per ha, per alq. paulista, and per alq. mineiro, sacas, sc/ha, sc/alq., and cost per saca, ordered by propriedade and talhão, with the safra's totals; the safra's totals' cost per saca divides only the cost of the plantios with a colheita by the total peso final, while its cost per area keeps every plantio; a plantio without colheita shows its cost and "—" for the rest ([costs and yield, Usecases](../../../backend/crates/farming/docs/costs-and-yield.md#usecases)).

### Every slice

- **AC-29** Permissions: `field:*` (propriedades, talhões, plantios), `field_application:create` (register, resend), `:read`, `:delete` (cancel), `field_harvest:*`, and `field_cost:read` (costs and the comparison); a member without them gets 403 ([permissions](../../../backend/crates/farming/CLAUDE.md#this-modules-permissions)).
- **AC-30** Every change is audited; applications' and colheitas' notes are personal fields; a colheita's destination is its subject ([Audit](../../../backend/crates/farming/docs/integration.md#audit)).
- **AC-31** The data export adds `lavoura/` (`propriedades.csv`, `talhoes.csv`, `plantios.csv`, `aplicacoes.csv`, `itens_das_aplicacoes.csv`, `colheitas.csv`, `maquinas.csv`); `estoque/safras.csv` gains the type, `financeiro/titulos.csv` and `lancamentos.csv` the plantio; the company purge deletes `farming`'s data ([Public queries](../../../backend/crates/farming/docs/integration.md#public-queries)).
- **AC-32** Given production data at release, then nothing existing changes: the existing safras have no type and keep their rule, movements keep no application, and payables and lançamentos no plantio ([production data](../../../backend/docs/production-data.md)).

## Out of scope

- Adding one plantio to several talhões at once (pick the safra, tick the talhões): the next step after v1, a backlog item of its own. In v1 each plantio is added on its talhão.
- Maps, the talhão's outline (GPS), CAR, and matrícula.
- Soil analyses, rainfall, machines and their hours, the operator, sprayer, and weather of an application.
- The agronomist's prescription (receituário) and the pre-harvest interval (carência).
- Land rent (arrendamento) per talhão.
- One expense split among several talhões; a share of the farm's general expenses in the cost per saca (backlog ideas).
- The colheita read from the cerealista's tickets: built later (backlog #50; [harvest records](../../../backend/crates/farming/docs/harvest-records.md)).
- The farm's grain at the cerealista, and the farm's sales (backlog #41).
- A budget per talhão.

## Open questions

None (the plantio purge is a soft delete, decided by the user 2026-10-26).

## Notes for the team

- **Shared changes, in order:**
  1. `shared_kernel`: the six application events (`FieldApplicationStockRequested`, `...Posted`, `...Rejected`, `FieldApplicationReversalRequested`, `FieldApplicationStockReversed`, `FieldApplicationReversalRejected`), in `events/farming.rs` and `events/inventory.rs`.
  2. `Cargo.toml`: the `farming` crate.
  3. `app`: `farming`'s router (`COMPANY_KINDS = [Farm]`), migrations, permissions, the subscribers on both sides, the data export source, and the adapters of `farming`'s ports (`inventory::find_products`, `find_harvests`, `find_balances`; `party::find_partners`; `finance::find_planting_expenses`) and of `finance`'s `PlantingDirectory` (`farming::find_plantings`).
  4. `data_export`: the `lavoura/` folder's description in `LEIA-ME.txt`.
  5. `backend/docs/authorization.md` (Company kinds table) and `backend/CLAUDE.md` (the workspace's module list).
  6. Frontend shared: `lib/units.ts` (area in ha, alq. paulista, alq. mineiro; doses; sacas per area), `lib/navigation.ts` ("Lavoura", farms only), `lib/permissions.ts`, and `schema.ts`.
- **`inventory`** (its owner's task): the safra's type (slice 1, before `farming` uses it) and the application's exits (slice 2).
- **`finance`** (its owner's task, slice 3): `planting_id` on titles and transactions, the `PlantingDirectory` port, `find_planting_expenses`. `finance` already ignores the application's `MovementRegistered`.
- **Additive only:** new tables; nullable columns (`inventory.harvests.season`, `finance.titles.planting_id`, `finance.transactions.planting_id`); a value added to the movements' origin `CHECK`. The safra type's migration replaces the harvests' exclusion constraint with a weaker one in the same migration: every existing row meets it, nothing is narrowed (see Tables in [inventory, products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md#tables)).
- **A derived rule** (for the user to confirm): when safras of different types of the same crop contain an inbound ticket's date (a cerealista with overlapping corn safras), the ticket goes to the one that started last, the same "most recent" as an outbound ticket; the user can choose another on the ticket ([inventory, Harvests](../../../backend/crates/inventory/docs/products-and-harvests.md#harvests)).
