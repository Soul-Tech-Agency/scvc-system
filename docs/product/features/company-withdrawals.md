# Grain the company takes out without selling it ("Retirada da companhia") (backlog #156, number proposed)

**Status:** in progress: slices 1 (server) and 2 (its screens) built in code (2026-12-31), not verified; next: slice 3 · **Track:** Full (stock, migrations) · **Modules:** `finance` (owner), `inventory`, `shared_kernel` (one event field), `weighing` (one query), `app` (adapter), frontend (`finance`, `inventory`) · **Company kinds:** grain merchant and farm · **Input:** user, 2026-12-29 (EST-16, EST-P5, CVR-14, CVR-15) and 2026-12-30 (question 2) · **Rules:** [Applying a movement](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), [sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [movements](../../../backend/crates/inventory/docs/movements.md), [harvest closing](../../../backend/crates/finance/docs/harvest-position.md)

All names and figures here are invented.

## Problem

Every exit of the company's own grain becomes a sale waiting for a price, even when nobody bought it. A donation of 40 sacas sits in "Vendas" until someone clicks "Cancelar venda", which asks for no reason. After that nobody knows why the grain left or what it cost.

A **company withdrawal** ("retirada da companhia") is company grain that left with no buyer.

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| With a buyer | stays a sale | 2026-12-30, question 2 |
| Without a buyer (own use, donation, sample) | a withdrawal without fee, with the reason and the cost in sight; no unpriced sale | 2026-12-30, question 2 |
| By hand | the exit asks why; a sale is created only when it is one | EST-P5, "Pergunta o motivo" |
| Load with a customer on the ticket | a sale without price, the customer as buyer | CVR-14 |
| Giving grain to a producer | there must be a way that is not a sale of zero | CVR-15 |
| Moving grain between the company and a partner without a sale | only an owner, with a reason | EST-P8 |
| Closed harvest | typed purchases and withdrawals are refused; the scale ticket enters, with the warning | question 16 |
| Closed month | nothing is undone in it; an owner reopens it | question 8 |

### What follows from rules that already exist

| Situation | Result |
|---|---|
| Stock, balance, dates, `Idempotency-Key`, bell | those of any exit; only what `finance` makes of it changes |
| Money | none: no bill, contract, fixation, commission or invoice, because there is no sale |
| Grain below zero | the exit's rule of the day (EST-10), sale or not |
| Fertilizer, pesticide and other products | not affected: only grain becomes a sale today |

### Defaults of this spec (not user decisions; a "no" changes the text here)

- **How the system knows that a load has no buyer:** its ticket names no customer. A customer whose code is not linked yet is still a buyer, so that load stays a sale.
- A load without customer is never taken as own use by itself. It waits for a person, because the scale doesn't say why the grain left and it may be a sale whose customer nobody typed.
- The record is new. A producer's withdrawal always has a producer and a fee, and the version in production can't read one without them.
- The cost is the average purchase price of that product and harvest times the sacas. It is worked out when the screen opens, shown, and never deducted from the result or posted as an expense.
- It is answered by whoever cancels a pending sale today (`sale:update`). It is stricter than today: that person now leaves a reason, and the owner reads it.
- **Changes one built line:** today a closed harvest accepts "the company's own exit" typed by hand ([Closed harvests](../../../backend/crates/inventory/docs/movements.md#closed-harvests)). Without a buyer it is now a withdrawal, so question 16 refuses it. With a buyer it is accepted as today.

## User stories

- **US-1** As who controls the stock, I want to say that the grain was used, given or sampled, so that no sale is created for it.
- **US-2** As the office clerk, I want loads without a customer to ask me what they were, so that "Vendas" only has sales.
- **US-3** As the owner, I want to see what left without a sale, why, who got it and what it cost, so that nothing leaves unseen.
- **US-4** As the owner, I want to give grain to a producer, so that I don't have to invent a sale.
- **US-5** As the owner, I want the harvest closing to show this grain apart, so that it doesn't look like "Sobra técnica" or a loss.

## Acceptance criteria

The company bought 1.000,00 sc of Milho in Milho 2026, at an average of R$ 118,00, and sold 900,00. It has 100,00 sc of its own. João da Silva is a producer.

### By hand

- **AC-1** Given "Saída" of the company's own grain, then the form asks "Este grão foi vendido?" with nothing marked, and doesn't save without an answer. A partner's grain and other products are not asked.
- **AC-2** Given "Sim", then "Comprador" is required and a pending sale is created, as today.
- **AC-3** Given "Não", then it asks "Para quê" (Uso próprio, Doação, Amostra, Outro) and "Motivo" (required, up to 200 characters), and offers "Quem recebeu" (any partner). Saving a donation of 40,00 sc takes the company's balance from 100,00 to 60,00 sc and creates no sale and no bill.
- **AC-4** Given a request with neither buyer nor answer (an older screen, an integration key, the assistant), then it is accepted, no sale is created, and the withdrawal waits as "Sem motivo".
- **AC-5** Given an answer together with a buyer, on a partner's grain, on another product, with an unknown purpose or without a reason, then it is 422 `invalid` on that field and nothing is written.
- **AC-6** Given Milho 2026 is closed, then a typed withdrawal is refused with `harvest_closing_in_force`; a typed sale is accepted, as today. In a closed month both are refused with `period_closed`, as today.

### By the scale

- **AC-7** Given a load whose ticket, from the scale or manual, names a customer, linked or not, then a pending sale is created, as today.
- **AC-8** Given a load whose ticket names no customer, then no sale is created and the withdrawal waits as "Sem motivo". "Vendas" shows "1 retirada da companhia está sem motivo." with "Ver retiradas", to who has `sale:update`.
- **AC-9** Given "Foi venda", then it asks the buyer and creates the pending sale with the day of the load. The price or the contract comes after, as in any sale. In a closed month it is refused with `period_closed`.
- **AC-10** Given "Não foi venda", then it asks what AC-3 asks. It is accepted also in a closed month or harvest, because no quantity, value or date changes.
- **AC-11** Given a load that left two harvests, then one answer covers all its parts.
- **AC-12** Given an answered ticket is undone and enters again, then it keeps the answer while it names no customer, and becomes a sale if it now names one.
- **AC-13** Given a closed harvest, then the load enters, waits for the answer, and marks the closing as outdated, as today.

### From a pending sale

- **AC-14** Given a pending sale made by an exit, then "Cancelar venda" asks what AC-3 asks. The sale becomes "Cancelada", as today, and the withdrawal keeps the answer. This settles, one by one, the pending sales that already exist, and a load whose customer is who received the donation.
- **AC-15** Given a cancel without the answer (an older screen, a key, the assistant), then it works as today and the withdrawal waits as "Sem motivo", without "Foi venda".
- **AC-16** A sale to a producer by transfer, a priced sale and a closed month follow today's rules. Sales canceled before this feature stay as they are and are not listed.

### Seeing it

- **AC-17** Given `sale:read`, then "Vendas" has the tab "Retiradas da companhia": day, product and harvest, sacas, para quê, motivo, quem recebeu, who answered, and links to the ticket and the movement; filters by period, product, harvest and situation (Sem motivo, Com motivo, Virou venda, Desfeita). "Retiradas" has a link to it.
- **AC-18** Given `finance_report:read`, then each line and the total show the cost: 40,00 sc × R$ 118,00 = R$ 4.720,00. In a harvest without priced purchases it reads "sem compras com preço". Without the permission there is no cost column.
- **AC-19** Given `sale:update`, then the purpose, the reason and who received can be corrected later; the audit keeps what was there.

### Harvest closing

- **AC-20** Given the 40,00 sc answered, then the closing of Milho 2026 shows "Retiradas da companhia: 40,00 sc · R$ 4.720,00" as a line of its own, so 1.000,00 = 900,00 sold + 40,00 + 60,00 in stock.
- **AC-21** Given a refused load of 75,00 sc of the company's grain, then the closing finds 15,00 sc beyond the stock, as today. The 40,00 sc are never part of "Sobra técnica" or of a loss.
- **AC-22** Given withdrawals without a reason, then the preview says "2 retiradas da companhia estão sem motivo." with a link and blocks nothing; they count in the same line. Closings saved before this feature don't show the line.

### Giving grain to a producer

- **AC-23** Given the grain leaves the warehouse, then it is "Doação" with "Quem recebeu" João. His balance and his bills don't change.
- **AC-24** Given the grain stays stored in João's name, then it is "Correção de dono ou safra" from the company's stock to him, which exists today: only an owner, with a reason, no sale and no bill. Under "Doação" the form says "O grão vai continuar guardado aqui em nome dele? Um dono usa Correção de dono ou safra.". When João takes it out, it is a withdrawal of his, with the usual fee.

### Undoing, and the rest

- **AC-25** Given the movement or the ticket is undone, then the grain goes back, the withdrawal becomes "Desfeita", and no money changes. In a closed month it is refused, as today.
- **AC-26** Given two people answer at once, then the first is kept and the second gets 409 with "Outra pessoa já respondeu. Atualize a página.".
- **AC-27** Given a member of another company, then it is 404. The recipient must be a partner of the same company.
- **AC-28** The company export has `retiradas_da_companhia.csv`, one line for each, without the cost. The audit has each answer, with the reason and the recipient as personal data.
- **AC-29** The contracts, the forecast, the dashboard, "Vendido" and the average sale price count no company withdrawal.

## What an older version does with the new data

- The version before slice 1 ignores the new table. What slice 1 records comes from a pending sale, and that sale is "Cancelada" there too; the reason waits in the table.
- Slices 3 and 5 are turned on at least one release after slice 1. Going back one release finds a version that knows an exit may have no sale. There, a new exit makes a pending sale again, as today.
- Going back two releases: undoing one of these exits returns the grain, and `finance`'s message fails and waits in the queue. No money is involved, and it runs once the new version is back.
- The two columns of slice 7 accept empty, so an older version saves a closing without them. Nothing stored is rewritten, dropped or narrowed.

## Notes for the Architect

- Table proposed: `finance.company_withdrawals`: company, movement (unique), ticket, product, harvest, quantity, day, purpose, reason and recipient (empty while it waits), who answered and when, status, version. No sale row is created, so none of the readers of `finance.sales` changes.
- `MovementRegistered` gains one optional object (purpose, reason, recipient) with `#[serde(default)]`; `POST /movements` and its batch gain the same field, using the existing `reason`. `inventory` stores nothing new. The reason is never logged.
- `finance`'s `TicketDirectory.find` answers one more fact: whether the ticket names a customer. `counterparty_id` alone doesn't tell, because it is empty also while the customer's code is not linked.
- Today the reversal of an exit without sale and without withdrawal answers `NotFound("sale")`; slice 1 changes that first.
- Docs in the same change: `stock-and-pricing.md` (Applying a movement, step 3), `purchases-sales-withdrawals.md`, `harvest-position.md`, `movements.md` (Closed harvests), the glossary, the export, and the screens `sales.md`, `sale.md`, `harvest-closing.md` and the movement form.

## Slices

Each is at most a day and can go live alone, in this order.

| # | What goes live | Module | Migration | Depends on | With the others |
|---|---|---|---|---|---|
| 1 | The table, its list, the answer given from a pending sale, its correction, the undo without a sale and the CSV (AC-14 to AC-16, AC-19, AC-25 to AC-29). Nothing changes on the screens | `finance` | yes, one new table | nothing | one `finance` migration at a time |
| 2 | The tab and the new dialog of "Cancelar venda" (AC-14, AC-17, AC-18) | frontend | no | 1 | yes |
| 3 | The load without a customer waits, and its two answers (AC-7 to AC-13), behind a switch that is off | `finance`, `weighing`, `app` | no | 1 | yes, except with `finance` |
| 4 | The screen of the two answers and the notice; turns the switch of slice 3 on (AC-8 to AC-10) | frontend, one line in `finance` | no | 2, 3, and slice 1 already in production | yes |
| 5 | The answer in `POST /movements` and in the event (AC-4 to AC-6, AC-23) | `shared_kernel`, `inventory`, `finance` | no | 3, 4 | integration task, alone |
| 6 | The question in the form and the hint of the stored donation (AC-1 to AC-3, AC-24) | frontend | no | 5 | yes |
| 7 | The line of the harvest closing (AC-20 to AC-22) | `finance`, frontend | yes, two columns that accept empty | 1 | one `finance` migration at a time |

Until slice 5, a typed exit without a buyer still makes a pending sale, answered as in AC-14.

## Out of scope

- The invoice for a donation or a sample, and its tax: the accountant decides (`fiscal`).
- Deducting the cost from the result or creating an expense; the cost of a farm's own crop.
- Withdrawals of products that aren't grain; answering several at once; any change in old sales by the system.
