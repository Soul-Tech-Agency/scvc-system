# Custo de secagem e limpeza per saca, and the drying log per shift

**Status:** ready · **Modules:** new `drying` (`GrainMerchant` only); `weighing` (the moisture mark, `find_inbound_totals`); `finance` (`find_categories`, `find_category_expenses`, `find_settings`); `inventory` and `party` (read through ports); `data_export` (the `secagem/` folder); `app` (wiring, ports); slice 3: `finance`'s employee payments (#37) · **Company kinds:** `GrainMerchant`

Rules: [drying](../../../backend/crates/drying/CLAUDE.md) ([drying cost](../../../backend/crates/drying/docs/drying-cost.md), [drying log](../../../backend/crates/drying/docs/drying-log.md), [integration](../../../backend/crates/drying/docs/integration.md)); [weighing, DiscountAlias](../../../backend/crates/weighing/docs/linking.md#discountalias) (the moisture mark) and [Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries); [finance, Public queries](../../../backend/crates/finance/docs/integration.md#public-queries), [Settings](../../../backend/crates/finance/docs/board-price-and-settings.md#settings), [Employee payments](../../../backend/crates/finance/docs/employee-payments.md#employee-payments); [production data](../../../backend/docs/production-data.md).

## Problem

The user (relayed in English):

> "I loved the idea, so I'd like the employees' pay included, to know how much drying costs based on the salaries we pay, the energy bill, the water bill, the firewood bill, etc."

Who has it: the cerealista's owners. They charge each producer the taxa de secagem e limpeza per saca when he takes his grain out, but didn't know what drying costs them per saca; so they couldn't tell whether the fee pays for it, nor set the next harvest's fee.

Evidence:

| Source | What it shows |
|---|---|
| Firewood | bought "em metro" (the metro estéreo, as is usual for firewood) at R$ 175 to R$ 180; about R$ 50 mil a harvest |
| The bills | energy, water, firewood; the dryer staff's pay (operator and helper) |
| Their drying log, per shift | day 07:00 to 19:00, night 19:00 to 07:00; every 30 minutes: umidade de entrada, umidade de saída, temperaturas 1, 2, and 3, silo; the operator and the helper |

## Decisions

| Topic | Decision | Where |
|---|---|---|
| The cost | drying cost per saca, from the dryer staff's pay, the energy, water, and firewood bills, and others | [drying cost](../../../backend/crates/drying/docs/drying-cost.md) |
| Module (D1) | a new module `drying`, `GrainMerchant` only (D9) | [drying](../../../backend/crates/drying/CLAUDE.md) |
| How a bill counts (D2) | by expense category, each with a percentage | [DryingCostItem](../../../backend/crates/drying/docs/drying-cost.md#dryingcostitem) |
| The period's bills (D3) | the installments due in the period ("previsto"), plus the manual outgoing lançamentos dated in it (bills paid on the spot) | [drying cost](../../../backend/crates/drying/docs/drying-cost.md), [finance, Public queries](../../../backend/crates/finance/docs/integration.md#public-queries) |
| Which sacas (D4) | both: per saca received and per saca that went through the dryer (a moisture discount above 0 kg, the moisture code marked once per scale) | [The figures](../../../backend/crates/drying/docs/drying-cost.md#the-figures) |
| Period and crops (D5) | any period (each safra's dates as a shortcut); one cost for all grains | [drying cost](../../../backend/crates/drying/docs/drying-cost.md) |
| Firewood (D6) | bought "em metro" (the metro estéreo); its bills in an expense category; kept in the stock stays an idea | [drying cost](../../../backend/crates/drying/docs/drying-cost.md) |
| The dryer staff's pay (D7) | through an expense category (e.g. "Salários da secagem"), in which `finance`'s employee payments can be recorded; each employee's share later | [Employee payments](../../../backend/crates/finance/docs/employee-payments.md#employee-payments) |
| Name (D8) | "Custo de secagem e limpeza", the scope of the fee it is compared with | [drying](../../../backend/crates/drying/CLAUDE.md) |
| The log (D10) | the operator fills it on his phone during the shift, as a member; the helper is a typed name; paper typed later with the same form | [drying log](../../../backend/crates/drying/docs/drying-log.md) |
| The log's details (D11, the recommendation) | dryers and silos as short lists of names; the temperature names per dryer, "Temperatura 1/2/3" by default; product and notes per shift, optional | [Dryer](../../../backend/crates/drying/docs/drying-log.md#dryer), [Shift](../../../backend/crates/drying/docs/drying-log.md#shift) |
| The readings' times (the designer's recommendation, from the paper sheet) | on the shift's half-hour grid only, one reading per slot, editable; the next slot may be taken early; no off-grid time (the user, 2026-10-25) | [Shifts](../../../backend/crates/drying/docs/drying-log.md#shifts) |
| Data in production | additive only | Notes for the team |

## Slices

| Slice | Delivers | Modules |
|---|---|---|
| 1 | The cost per saca: what counts and how much, the moisture mark, and the report for a period against the fee | `drying`; `weighing`, `finance` (public queries; the mark); `data_export`, `app` |
| 2 | The drying log per shift: dryers, silos, shifts, readings every 30 minutes, operator and helper, on the phone | `drying`, `app` |
| 3 | Each employee's share of pay, from `finance`'s employee payments (maybe by their shifts in the log) | `drying`, `finance` (a public query defined then) |

Slice 3 isn't specified: until then, the dryer staff's pay counts through its category.

## User stories

- As a cerealista owner, I want to choose which expenses count in the drying cost, and how much of each, so that the cost reflects our real bills.
- As a cerealista owner, I want the drying cost per saca for a period, so that I know whether the drying and cleaning fee pays for it.
- As a cerealista owner, I want it per saca received and per saca that went through the dryer, so that I see both the fee's coverage and the real cost of drying wet grain.
- As a dryer operator, I want to record the moisture, the temperatures, and the silo every 30 minutes on my phone, so that the log is never lost and the owners see it.
- As a cerealista owner, I want to see each shift's log as on the paper sheet, with who ran it, so that I follow the drying and find problems.

## Acceptance criteria

Texts in quotes are pt-BR; the designer may adjust the screens' wording, not the API's messages.

### Slice 1: the cost per saca

- **AC-1** Given the expense categories Lenha, Energia, Água, and Salários da secagem, when the owner saves "Entra no custo da secagem" as Lenha 100 %, Energia 80 %, Água 100 %, and Salários da secagem 100 %, then the list is kept in that order; a percentage outside 1 to 100 answers 422 `invalid` ("Informe um percentual entre 1 e 100."), an income category "Só categorias de despesa entram no custo da secagem.", a category twice "Esta categoria já está no custo." ([DryingCostItem](../../../backend/crates/drying/docs/drying-cost.md#dryingcostitem), [Errors](../../../backend/crates/drying/docs/drying-cost.md#errors)).
- **AC-2** Given Balança 1's discount code `01` named "UMIDADE", when a member with `discount_alias:update` marks it as moisture, then the report counts the tickets received from then on with that discount above 0 kg as grain that went through the dryer, and marking or unmarking a code changes no ticket already received (user, 2026-12-16), unless the person asks for it after seeing how many would change; the code carries `moisture: true` ([DiscountAlias](../../../backend/crates/weighing/docs/linking.md#discountalias)).
- **AC-3** Given the period 01/02/2026 to 30/04/2026, payables of Lenha (R$ 50.000,00), Energia (R$ 30.000,00), and Salários da secagem (R$ 24.000,00) due in it, and a manual lançamento of Água (R$ 2.000,00) dated in it, then the cost is R$ 100.000,00, each line showing its total, its percentage, and what counts (R$ 50.000,00, R$ 24.000,00, R$ 2.000,00, R$ 24.000,00) ([The figures](../../../backend/crates/drying/docs/drying-cost.md#the-figures)).
- **AC-4** Given, in that period, inbound tickets of grain, not avulsa and not removed, with 12.000.000 kg of final weight (200.000,00 sacas), 7.500.000 kg of them (125.000,00 sacas) with a moisture discount above 0 kg, then the cost is R$ 0,50 per saca received and R$ 0,80 per saca that went through the dryer; the period is by the second weighing, in Brasília dates ([drying cost](../../../backend/crates/drying/docs/drying-cost.md)).
- **AC-5** Given the fee of R$ 1,20 per saca in `finance`'s settings, then the report shows it, the difference R$ 0,70, and "A taxa cobre o custo: sobram R$ 0,70 por saca."; with a cost above the fee, "A taxa não cobre o custo: faltam R$ {valor} por saca."; with no fee set, "Taxa de secagem e limpeza não definida.", with the link to the settings for the owner.
- **AC-6** Given a period without grain received, then the cost shows, and the costs per saca show "—" with "Nenhum grão recebido no período."
- **AC-7** Given outbound tickets, pesagens avulsas, removed tickets, tickets whose product isn't linked or isn't a grain, then they don't count.
- **AC-8** Given a line of the report, when the owner opens it, then he sees `finance`'s payables of that category due in the period and its lançamentos in the period.
- **AC-9** Given a bill changed, removed, or moved to another category, then the next report follows it: the report is computed, never stored.
- **AC-10** Given `from` after `to`, then 422 `invalid` ("A data inicial não pode ser depois da final."); both dates are required.
- **AC-11** Given a farm company, then the menu has no Secagem, and `drying`'s routes answer 404 ([Company kinds](../../../backend/crates/drying/CLAUDE.md#company-kinds)).

### Slice 2: the drying log

- **AC-12** Given the dryer "Secador 1" with its default temperature names, when operator Carlos opens the day shift of 15/03/2026, then it runs 07:00 to 19:00, with Carlos as operator, by default the member who opens it, and the helper's name if typed ([Shifts](../../../backend/crates/drying/docs/drying-log.md#shifts), [Shift](../../../backend/crates/drying/docs/drying-log.md#shift)).
- **AC-13** Given that shift, when Carlos records at 07:30 umidade de entrada 18,5 %, de saída 13,5 %, temperaturas 85,0, 42,0, and 38,0 °C, and Silo 3, then the reading is kept on the 07:30 slot, and the form offers 08:00, the next free slot ([Shifts](../../../backend/crates/drying/docs/drying-log.md#shifts), [Reading](../../../backend/crates/drying/docs/drying-log.md#reading)).
- **AC-14** Given the night shift of 15/03/2026, then its grid runs from 19:00 of 15/03 to 07:00 of 16/03, every half hour, both ends included (25 slots); the day shift of 16/03 also has its 07:00 slot, so 07:00 of 16/03 can hold one reading on each shift, and a second reading at 07:00 on the same shift answers 409 `reading_exists` ([Shifts](../../../backend/crates/drying/docs/drying-log.md#shifts)); a reading outside it answers 422 `invalid` ("O horário está fora do turno: 19:00 às 07:00."), one off the grid (19:40) "Escolha um horário da grade: na hora cheia ou na meia hora.", one beyond the next slot after now "O horário ainda não chegou: registre até as {próximo horário}."; a reading may take the next slot early (at 07:48, the 08:00 slot), though it is still in the future; there is no off-grid reading ("Outro horário"): a check at 07:48 goes on the 08:00 line, as on paper.
- **AC-15** Given Secador 1's day shift of 15/03/2026 open, when another one is opened, then 409 `shift_exists` ("Este turno já foi aberto."); a second reading on a slot that has one, 409 `reading_exists` ("Já há uma leitura neste horário."); a reading can be moved to a free slot; a slot left empty stays empty ([Errors](../../../backend/crates/drying/docs/drying-log.md#errors)).
- **AC-16** Given a moisture outside 0 to 100 % or with two decimals, a temperature out of range, or a reading with no value, then 422 `invalid`; the silo comes from the company's silos.
- **AC-17** Given a shift, then its view follows the paper sheet: its 25 slots in time order, each with its reading, or "Sem leitura" and "Adicionar" when empty (the screen derives the slots from the shift's `starts_at` and `ends_at`), with the temperature names of its dryer, the averages of umidade de entrada and de saída, and the points removed; the list filters by date, dryer, period, operator, and product.
- **AC-18** Given a reading typed wrong, then a member with `drying_shift:update` changes or removes it, and the change is audited; an integration key can't open a shift or add a reading (403).
- **AC-19** Every screen of the log works on a 360 px phone.

### Every slice

- **AC-20** Permissions: `drying_cost:read` (the list and the report), `drying_cost:update` (the list), `dryer:*` (dryers and silos), `drying_shift:create` (open, add readings), `:read`, `:update`, `:delete`; the moisture mark is `weighing`'s `discount_alias:update` ([permissions](../../../backend/crates/drying/CLAUDE.md#this-modules-permissions)).
- **AC-21** Every change is audited; the helper's name and the notes are personal fields ([Audit](../../../backend/crates/drying/docs/integration.md#audit)).
- **AC-22** The data export adds `secagem/` (`custo_da_secagem.csv`, `secadores.csv`, `silos.csv`, `turnos.csv`, `leituras.csv`), and `balanca/codigos_da_balanca.csv` gains the moisture mark; the company purge deletes `drying`'s data ([Public queries](../../../backend/crates/drying/docs/integration.md#public-queries)).
- **AC-23** Given production data at release, then nothing existing changes: new tables, and the discount codes' new `moisture` column starting `false` ([production data](../../../backend/docs/production-data.md)).

## Out of scope

- Firewood kept in the stock by the metro estéreo, with what each shift burned (backlog idea; the stock has no such unit).
- Each employee's share of pay (slice 3, after #37).
- A cost weighted by the moisture points removed, or split per crop or producer.
- Readings from the dryer's sensors, and temperature alerts (backlog idea).
- The fee's revenue in the period against the total cost: the fee is charged only when a producer withdraws, while the dryer dries all grain received, the company's purchases included, so the report compares per saca.
- Storage and aeration costs (the storage fee is backlog #24).

## Open questions

1. **The boundary slot (19:00 and 07:00), from a code review (2026-10-26).** (a) It belongs to both shifts, as today and as on the paper sheet (the outgoing operator closes his sheet with it, the incoming one opens his): no change. (b) End excluded: 19:00 only on the night shift, 07:00 only on the day shift, 24 slots per shift, so one physical check is logged once, but the day sheet no longer ends at 19:00 as the paper does, and the screen, the export, and the tests change. PO recommendation: (a); written that way in the docs, pending the user's confirmation.

## Notes for the team

- **Shared changes, in order:**
  1. `Cargo.toml`: the `drying` crate.
  2. `app`: `drying`'s router (`COMPANY_KINDS = [GrainMerchant]`), migrations, permissions, the `CompanyPurged` subscriber, the data export source, and the adapters of `drying`'s ports (`finance::find_categories`, `find_category_expenses`, `find_settings`; `weighing::find_inbound_totals`; `inventory::find_products`; `party::find_member_contacts`).
  3. `data_export`: the `secagem/` folder's description in `LEIA-ME.txt`.
  4. `backend/docs/authorization.md` (Company kinds table) and `backend/CLAUDE.md` (the workspace's module list).
  5. Frontend shared: `lib/navigation.ts` ("Secagem", grain merchants only), `lib/permissions.ts`, and `schema.ts`.
- **`weighing`** (its owner's task, before slice 1): `DiscountAlias.moisture`, `PATCH /discount-aliases/{id}`, `discount_alias:update`, `find_inbound_totals`.
- **`finance`** (its owner's task, before slice 1): the three public queries; no change to titles or categories.
- **The weight:** the grain counts by its final weight (after the discounts), the weight the stock now takes and the fee is charged on, so the cost per saca received compares with the fee.
- **Additive only:** new tables; `weighing.discount_aliases.moisture BOOLEAN NOT NULL DEFAULT false`.
