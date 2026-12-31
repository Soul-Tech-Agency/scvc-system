# Close a harvest ("Fechar safra")

**Status:** ready (both slices) · **Modules:** `finance` (the closing, the sobra's computation); `inventory` (the sobra's adjustment, origin `HarvestClosing`); `weighing` (the refused tickets: a new query, and their repost); `shared_kernel` (three events); `app` (adapters and subscribers) · **Company kinds:** `Farm`, `GrainMerchant` (as `finance` and `inventory`; the sobra comes from the scale, so only a cerealista has one) · **Backlog:** #32, after #21 (both slices) and "Stock by the final weight" ([stock-final-weight](stock-final-weight.md))

Rules: [finance, Harvest position and closing](../../../backend/crates/finance/docs/harvest-position.md) (The sobra técnica, The closing, Usecases, Routes, Errors, Tables), [finance Ports](../../../backend/crates/finance/docs/integration.md#ports) (`TicketDirectory.refused_own_stock_exits`), [finance Events](../../../backend/crates/finance/docs/integration.md#events), [finance Audit](../../../backend/crates/finance/docs/integration.md#audit); [inventory, A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica), [Value objects](../../../backend/crates/inventory/docs/movements.md#value-objects) (`HarvestClosing`); [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock) (the sobra's tickets), [weighing Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries); [events catalog](../../../backend/crates/shared_kernel/docs/events.md#catalog).

## Problem

The user: "The harvest close is when it ends; I think we have all these data, so it can be automatic: in the system we click a button 'Fechar safra' or something like that."

Today the closing is a spreadsheet. At the end of Soja 2025/26 it showed: the balance in the silo per owner (Magno 18.430 sc, Clovito 13.275 sc, total 31.706 sc), 5.820,40 sacas bought, an average purchase price of R$ 113,10, an average sale price of R$ 117,80, a difference of R$ 4,70 per saca, a gross result of R$ 27.355,88, a sobra técnica of 346,65 sc, and its value ("bruto sobra") of R$ 41.598,00 (346,65 × R$ 120,00).

The sobra técnica, in the user's words: "a sobra é o que sai a mais do que o que tinha de total do líquido": what goes out beyond the total there was, after the discounts. The discounts take more than the grain really loses, so more grain leaves than the ledger holds. It becomes the company's and is sold apart.

## Decisions

| Topic | Decision | Who |
|---|---|---|
| One action | "Fechar safra" takes the harvest's position (#21) at that moment and keeps it; what is kept never changes | the user |
| The ledger | the stock in final weight, after the discounts ([stock-final-weight](stock-final-weight.md)), the base the sobra is measured against | the user |
| The sobra | what goes out beyond the total there was; computed, not typed | the user |
| Grain beyond the stock | for any grain, soybean included, the closing asks per product: "Sobra técnica", only the owner, or "Cobrir com entrada"; nothing is preselected (AC-24 to AC-31). Replaces "Soja não tem sobra técnica" (2026-12-29) and the setting per product, which is not built | the user, 2026-12-30 |
| How it is computed | from what was sold beyond the balance: the company's own-stock outbound tickets the stock refused for lack of balance, minus the company's own balance left in the harvest (see below) | chosen here, on the user's definition |
| In the stock | an adjustment increase of the company's own stock in the harvest, one per product, with the closing as its origin; then the refused tickets are reposted in the harvest and become sales to their buyers, like any sale | the user (sold apart, as any sale); the mechanism chosen here |
| Its value | the price per saca the owner types at the closing, starting with the lousa in effect; the closing also shows the total (the result plus the sobra's value) | the user |
| Movements after the closing | everything as before, except the purchase and the withdrawal typed by hand, refused until it is reopened (2026-12-29); a movement after it marks the closing as outdated; the closing is a picture | the user |
| Without a price at the closing | the closing is saved, marked "Parcial", with the unpriced sacas kept | the user |
| Before the harvest's end date | allowed, after a confirmation | the user |
| A sobra the stock refuses | the closing stays, its sobra marked "Não lançada no estoque" | the user |
| The balances kept | as before the sobra, the sobra apart | the user |
| Permission | a new `harvest_closing:create`, the owner's by default; reading the closings with `finance_report:read`, as the position | the user |
| Reopening | the owner can reopen a closing to redo the figures and close again (slice 2); the sobra and its sales stay, as a physical fact; the reopened closing stays as history | the user |
| Reopening's details | a reason of at least 10 characters, with no limit shown; one closing in force per harvest; refused while the sobra waits for the stock; a new closing carries the sobra already recorded into its total ("Sobra já lançada") and proposes only loads refused since, plus those of a sobra the stock refused | proposed with the designer |
| Permissions together | `harvest_closing:create` alone opens the preview and closes (both answer the figures they keep), but the position and the closings' history need `finance_report:read`; the two are meant to go together | proposed, following the user's permission decision |
| The sobra's documentation | the user asks the accountant how the sobra is documented: it enters the stock without a producer's note, and its sale needs an NF-e like any sale | the user |

### Why the sobra is computed from the refused exits

Two ways were weighed:

- **What was sold beyond the balance (chosen).** A load of the company's own stock beyond its balance enters and leaves that balance below zero (EST-10; user, 2026-12-30); one weighed before that was refused (`insufficient_stock`) and waits in `weighing`. Both are exactly "o que sai a mais": grain that physically left beyond the ledger, measured by the scale, with nothing typed. The refused ones are also sales that never reach `finance` while refused (no receivable from the buyer), and reposting them after the sobra turns them into sales.
- **The extra that physically remains, recorded by the owner (not chosen).** It needs a measurement of the silo that the user doesn't make, it would be typed, and at the closing the silo isn't empty (Magno's and Clovito's 31.706 sc stay in it), so what remains can't be read from the scale.

The owner sees the proposed tickets and may leave any of them out (a load of the next harvest, a typing mistake); those stay refused.

## Slices

| Slice | Delivers |
|---|---|
| 1 | "Fechar safra": the preview with the proposed sobra, the closing kept, the sobra in the company's stock, the tickets reposted as sales, the closing shown on the harvest's position |
| 2 | reopening a closing, and closing again with the sobra already recorded carried |

## User stories

- As an owner, I want to click "Fechar safra" at the end of a harvest, so that the system keeps its result (bought, sold, average prices, gain, balance per owner) without my spreadsheet.
- As an owner, I want the system to find the sobra técnica in what went out beyond the balance, so that I don't measure or type it.
- As an owner, I want the loads of the sobra to become sales to their buyers, so that I charge them like any other sale.
- As an owner, I want to see a closed harvest's figures later exactly as they were at the closing, so that what moves afterwards never changes the result I closed.
- As an owner, I want to reopen a closing and close again after a late purchase or a sale fixed after the closing, so that the kept result is right, without undoing the sobra's sales (slice 2).

## Acceptance criteria

Example: Soja 2025/26 as in [harvest-position](harvest-position.md), after the company delivered its last 1.000 sc to V1 at R$ 121,00: 4.000 sc bought at R$ 115,50; 4.000 sc sold (1.500 at R$ 119,00 and 2.500 at R$ 121,00) at R$ 120,25; V1 has 1.000 sc still to deliver and João's C1 500 sc to receive; the company's own Soja in the harvest is 0; Magno 18.430 sc and Clovito 13.275 sc (sócios), João 800 sc, Pedro 1.200 sc. The company then loaded two more trucks of its own Soja to the buyer Agro Comércio, and the stock refused both for lack of balance: tickets 1201 (15.000 kg) and 1202 (5.799 kg), weighed in April 2026.

- **AC-1** Given the example, when the owner opens "Fechar safra" for Soja 2025/26, then the preview shows the harvest's period (`harvest_starts_on`, `harvest_ends_on`) and proposes for Soja the tickets 1201 and 1202, each with its weighing's date and time (`second_weighing_at`) and buyer (`customer_name`: Agro Comércio), a sobra of 20.799 kg (346,65 sc), and the lousa in effect, R$ 120,00, as its price ([The sobra técnica](../../../backend/crates/finance/docs/harvest-position.md#the-sobra-técnica), [Routes](../../../backend/crates/finance/docs/harvest-position.md#routes)). The sobra exists only after the choice of AC-24; every criterion below with a sobra stands for the owner having chosen "Sobra técnica".
- **AC-2** Given the preview, when the owner confirms on 30/04/2026, then the closing keeps: "Da casa": Magno 18.430,00 sc, Clovito 13.275,00 sc; "Terceiros": João 800,00 sc, Pedro 1.200,00 sc; "Total no silo: 33.705,00 sc"; "Comprado: 4.000,00 sc · R$ 115,50"; "Vendido: 4.000,00 sc · R$ 120,25"; "Ganho por saca: R$ 4,75"; "Resultado bruto: R$ 19.000,00"; "A entregar: 1.000,00 sc"; "A receber: 500,00 sc"; "Faltam 500,00 sc para cobrir as vendas"; "Sobra técnica: 346,65 sc × R$ 120,00 = R$ 41.598,00"; "Resultado total: R$ 60.598,00"; "Fechada em 30/04/2026 por {nome}" ([The closing](../../../backend/crates/finance/docs/harvest-position.md#the-closing)).
- **AC-3** Given 5.820,40 sc bought and as much or more sold, with averages of exactly R$ 113,10 and R$ 117,80, and refused loads of 346,65 sc priced at R$ 120,00, then the closing shows "Ganho por saca: R$ 4,70", "Resultado bruto: R$ 27.355,88", and "Sobra técnica: R$ 41.598,00", as the user's sheet.
- **AC-4** Given the closing of AC-2, then the company's own Soja in Soja 2025/26 grows by 20.799 kg through an adjustment with the closing as its origin and the reason "Sobra técnica do fechamento da safra Soja 2025/26"; then tickets 1201 and 1202 are reposted in Soja 2025/26, posted as exits of the company's own stock (its balance back to 0), and `finance` has two sales to Agro Comércio, priced like any sale; the adjustment makes no purchase and no title ([A harvest's sobra técnica](../../../backend/crates/inventory/docs/tickets-and-purchases.md#a-harvests-sobra-técnica), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock)).
- **AC-5** Given 100 sc (6.000 kg) of the company's own Soja left in the harvest and the same refused tickets, then the sobra is 20.799 − 6.000 = 14.799 kg (246,65 sc), and after the reposts the company's balance is 0.
- **AC-6** Given the owner leaves ticket 1202 out, then the sobra is 15.000 kg (250,00 sc), only 1201 is reposted, and 1202 stays refused.
- **AC-7** The proposal leaves out: a refused own-stock ticket with another harvest chosen; a producer's or sócio's refused withdrawal; a pesagem avulsa; a removed ticket; a ticket refused for another reason (`product_not_found`, `owner_not_found`...); a ticket weighed before the harvest's start ([weighing Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries)).
- **AC-8** Given no refused ticket, then the closing is saved with no sobra, and nothing goes to the stock.
- **AC-9** Given the stock refuses the sobra (its product or harvest removed meanwhile), then the closing stays, its sobra "Não lançada no estoque" with the cause, and the tickets stay refused; the owner records it by hand.
- **AC-10** Given an own-stock load that goes out beyond the stock after the closing, then it isn't in the closing: it enters, the company's balance of the closed harvest goes below zero and the negative balances' notice shows it (AC-E7 of [negative-producer-balance](negative-producer-balance.md)); an entry or an adjustment covers it.
- **AC-11** Given the closing of AC-2, when a sale of the harvest is registered later, then the closing doesn't change; the harvest's position shows the live figures and "Safra fechada em 30/04/2026".
- **AC-12** Given Soja 2025/26 closed, then scale tickets, sales, the fixações of sale contracts, contracts, and the entries, losses, adjustments and corrections typed by hand of that harvest are accepted as before; the withdrawal and the purchase typed by hand follow AC-32.
- **AC-13** Given Soja 2025/26 closed on 30/04/2026, when someone opens the preview or closes it again, then 422 `harvest_already_closed` ("A safra Soja 2025/26 já foi fechada em 30/04/2026. Reabra o fechamento para fechar de novo."); two closings at the same moment save one, and the other gets 409 `conflict` ([Errors](../../../backend/crates/finance/docs/harvest-position.md#errors)).
- **AC-14** Given the harvest ends on 30/04/2026, when the owner closes it on 10/04/2026, then the screen asks "A safra termina em 30/04/2026. Fechar mesmo assim?", and, confirmed, the closing is saved.
- **AC-15** Given 300 sc sold under a contract a fixar with no fixation, then before confirming the screen warns "Há 300,00 sc vendidas sem preço: o resultado fica parcial.", and the closing keeps them and the mark "Parcial".
- **AC-16** Given a sobra and no price above 0, then 422 `invalid` on that product's `surplus_price_per_sack`; a left-out id that isn't a proposed ticket, 422 `invalid` on `excluded_ticket_ids` ([Routes](../../../backend/crates/finance/docs/harvest-position.md#routes)).
- **AC-17** Given a member without `harvest_closing:create`, then he can't preview or close (403); reading the closings needs `finance_report:read`; a member with `harvest_closing:create` and without `finance_report:read` previews and closes, sees the figures in the preview and in the close's answer, but not the position or the closings afterwards; the balances per owner come only with `stock_balance:read`, as in the position; a harvest of another company, removed, or that doesn't exist answers 404 `not_found`.
- **AC-18** The closing's audit record holds what it keeps, with the partners of its balances and its tickets' buyers as subjects; the adjustment and the reposts have the audit of any movement and repost. `finance`'s data export adds `fechamentos_de_safra.csv`, `saldos_dos_fechamentos.csv`, and `tickets_das_sobras.csv`; the company purge removes them ([finance Audit](../../../backend/crates/finance/docs/integration.md#audit), [finance Public queries](../../../backend/crates/finance/docs/integration.md#public-queries)).
- **AC-19** The release only adds: new `finance` tables, the `MovementOrigin` value `harvest_closing` (widening the movements' `CHECK`), and three events; no harvest is closed, and no movement or balance changes ([production data](../../../backend/docs/production-data.md)).
- **AC-20** (slice 2) Given the closing of AC-2, when the owner reopens it on 15/05/2026 with the reason "Compra de 200 sc registrada depois do fechamento", then it is marked "Reaberto em 15/05/2026 por {nome}", with the reason, and kept as history; the sobra's adjustment and the sales of tickets 1201 and 1202 stay; the position's `closing` is `null` and no longer shows "Safra fechada"; `GET /harvest-closings?harvest_id=` lists every closing of the harvest, newest first. A reason shorter than 10 characters answers 422 `invalid` on `reason`; a member who isn't the owner can't reopen (403) ([The closing](../../../backend/crates/finance/docs/harvest-position.md#the-closing), [Usecases](../../../backend/crates/finance/docs/harvest-position.md#usecases)).
- **AC-21** (slice 2) Given that reopening, and a purchase of 200 sc at R$ 116,00 registered late, when the owner closes again, then the new closing has the new figures, shows "Sobra já lançada: 346,65 sc · R$ 41.598,00" (carried, not recorded again), doesn't propose tickets 1201 and 1202, and proposes only loads refused since; its "Resultado total" adds the carried sobra, because the sobra's sales now count in "Vendido" while the gross result counts only the sacas both bought and sold, so without it the result in force would lose the sobra's value.
- **AC-22** (slice 2) Given a closing reopened, when the owner reopens it again, then 422 `harvest_closing_reopened` ("Este fechamento já foi reaberto em 15/05/2026."); given a closing whose sobra is still waiting for the stock, then 422 `harvest_closing_surplus_pending` ("O estoque ainda está lançando a sobra deste fechamento. Tente de novo em instantes.").
- **AC-23** (slice 2) Given a reopened closing whose sobra the stock had refused, then a new closing proposes its tickets again.
- **AC-24** Given a grain of any kind with refused loads of 20.799 kg and 6.000 kg of the company's own stock in the harvest, when "Fechar safra" opens, then it shows "Saiu além do estoque: 246,65 sc (14.799 kg)" and asks "Sobra técnica" or "Cobrir com entrada", none selected; without a choice the harvest isn't closed: "Escolha «Sobra técnica» ou «Cobrir com entrada».", and 422 `invalid` on `beyond_stock` from the API. With "Cobrir com entrada", no price is asked, the closing keeps the 14.799 kg missing, takes none of the loads (it keeps them named, as lacking an entry), and nothing goes to the stock.
- **AC-25** Given the loads included fit in the company's stock, then nothing is asked and they are posted again as sales. A load left out never counts in "Falta entrada": it is named apart, "Deixadas de fora: continuam recusadas e sem venda", and no entry is asked for it, even when every load is left out.
- **AC-26** Given a closing kept with a missing entry, when the owner reopens it, records the entry and closes again, then the same loads are proposed and posted; another grain of the same harvest has its own choice.
- **AC-27** Given a grain of the harvest with only refused loads, and no purchase, sale, contract or balance, then "Fechar safra" and the closing show it with all of them; the harvest never closes in silence.
- **AC-28** Given a closing kept with a missing entry, then its page names each load that lacks it, with the ticket's code and link, apart from the loads posted again, and says what to do: record the entry and relaunch each ticket or, when the entry is a purchase or a manual ticket, or the load is a manual ticket, have an owner reopen the harvest, record the entry and close again. Reopened, the page only shows what was kept, without telling anybody to record or relaunch.
- **AC-29** Given grain beyond the stock, when who closes isn't an owner, then "Sobra técnica" can't be chosen, with the reason shown, and the API answers 403; "Cobrir com entrada" can.
- **AC-30** Given the company's own stock of the harvest at −100 sc and no refused load, then the same choice is asked for the 100 sc: as "Sobra técnica" the stock goes back to 0 through the adjustment and the value enters the result; as "Cobrir com entrada" the stock stays negative and nothing enters the result.
- **AC-31** Given −100 sc and refused loads of 346,65 sc, then it is one quantity, 446,65 sc, with one choice.
- **AC-32** (EST-P6, user, 2026-12-29) Given a harvest with a closing in force, when a person types a withdrawal of a producer's grain from it by hand, then 422 `harvest_closing_in_force` with the harvest's name and nothing is written, until it is reopened; a scale ticket is still accepted, and so is every other movement typed by hand (AC-12). The purchase typed by hand is refused too (AC-33).
- **AC-33** (EST-P6, user, 2026-12-29) Given a harvest with a closing in force, when a person registers a purchase of it by hand, with a price, by contract or without a price, then 422 `harvest_closing_in_force`, "A safra Soja 2025/26 está fechada. Reabra o fechamento da safra antes de registrar esta compra.", and nothing is saved, until an owner reopens it. A purchase and the closing saved at the same moment: the purchase is saved before the closing, or refused.
- **AC-34** (FEC-P4, user, 2026-12-29) Given the closing of AC-2, when a scale ticket, entry, loss, adjustment, correction or reversal of the harvest is recorded in the stock after it, then the closing's page, the list of closings, the list of harvests and the harvest's page show "Desatualizado"; the kept figures don't change; the sobra and the tickets the closing posted don't mark it; reopened, it isn't marked.
- **AC-35** Given the preview showing 346,65 sc beyond the stock, when another load is refused, or one stops being refused, before the confirmation, then the closing answers 422 `invalid` on `products.<index>.beyond_stock` and saves nothing, whatever the choice; the screen shows the new quantity and asks for the choice again.
- **AC-36** Given 3 manual tickets of Soja 2025/26 waiting for approval, when the owner opens "Fechar safra", then the page says "3 tickets manuais desta safra esperam aprovação. Se você fechar agora, eles ficam fora do fechamento e só podem ser aprovados se um dono reabrir a safra." with a link to them, and the harvest can still be closed; with none, nothing is said.
- **AC-37** Given loads that went beyond the stock of Soja 2025/26, and 100 sc of the company's own soybeans without a harvest and 40 sc in Soja 2024/25, when "Fechar safra" opens, then it says how much there is and where, and that the account doesn't use it; the quantity beyond the stock doesn't change. Grain in a harvest that started after this one is shown as such; the one of a harvest that hasn't started, the producers' grain and a balance below zero aren't shown. Who can't read the stock's balances sees nothing of it.

## Out of scope

- Measuring the silo (cubagem).
- A quebra técnica (less grain than the ledger): with the final weight, the ledger stays below the grain.
- Closing the harvest's contracts.
- The storage fee (#24).
- Printing the closing (PDF).
- The sobra's fiscal documents (the accountant's answer).

## Open questions

None.

## Notes for the team

- Shared changes first (one integration task): the events `HarvestClosed`, `HarvestSurplusRecorded`, and `HarvestSurplusRejected` in `shared_kernel`; in `app`, the adapter `TicketDirectory.refused_own_stock_exits` → `weighing::find_refused_own_stock_exits`, `HarvestCatalog.find` answering `starts_on` and `ends_on` too (from `inventory::find_harvests`, which already has them), and the subscribers: `inventory` ← `HarvestClosed`; `finance` ← `HarvestSurplusRecorded` and `HarvestSurplusRejected`; `weighing` ← `HarvestSurplusRecorded`.
- The chain is finance → inventory → weighing, so the sobra is in the stock before the tickets are reposted: reposting them first would refuse them again.
- A harvest whose deliveries were posted at the net weight (before "Stock by the final weight") holds the discounts in its ledger, so its sobra comes out smaller or none; the owner can revert and repost those deliveries before closing.
- Frontend: the new permission `harvest_closing:create` in `src/lib/permissions.ts`; `schema.ts` regenerated.
