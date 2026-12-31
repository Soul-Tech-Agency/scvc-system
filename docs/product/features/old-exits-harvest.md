# Old exits that would leave the oldest harvest: the list, and the order to change them (backlog #175, number proposed)

**Status:** specified (2026-12-30); slice 1 (the list, in the API) and slice 3 (the page, still without what slice 2 brings: "Vendido", "Resultado bruto" and the closings) built on 2026-12-31; slice 2 built in the API the same day ("Vendido", "Resultado bruto" and the closings, with the two reads of `finance`), its columns on the page not yet; the order waits for A4 (`estoque-safra-direta-1`); two questions, which don't hold the list · **Track:** Full (stock, sales) · **Modules:** `inventory` (owner), `finance`, `weighing`, frontend (`inventory`) · **Company kinds:** grain merchant · **Input:** user, 2026-12-29 (BAL-P3 and EST-P1, "Faça o trabalho completo"; BAL-25; EST-05) and 2026-12-30 ("Preparo a lista dentro do sistema. Nada muda sem a sua ordem.") · **Completes:** [outbound-fifo-by-harvest](outbound-fifo-by-harvest.md) (#99, AC-8) · **Rules:** [Tickets](../../../backend/crates/inventory/docs/tickets-and-purchases.md#tickets), [ADR 0055](../../adr/0055-outbound-oldest-harvest-first.md)

All names and figures here are invented. 1 sc = 60 kg.

## Problem

New exits already take the grain sem safra first, then the oldest harvest. The ones before that took the newest. So Milho 2025 still shows 1.000 sc of the company that left the silo long ago, Milho 2026 shows less than there is, and the result of the two harvests is wrong.

## Decisions

| By the user | Decision | Source |
|---|---|---|
| The rule also for the old ones | "Faça o trabalho completo", to "Ligar e refazer as antigas, com prévia" | BAL-P3, EST-P1 |
| How | a list inside the system; nothing changes without his order | 2026-12-30 |
| A harvest picked by a person | wins; the oldest is only the default | BAL-25 |

**Readings taken.** (1) An old exit changes harvest without being undone: the grain passes from one harvest to the other, on the day of the exit (his rule for every undoing, 2026-12-29), and the sale or the withdrawal keeps its price, bill, nota, commission and fee. Undoing and posting again would cancel sales with a price, which is what the question warned him about. (2) The list has only what still matters today: an exit is there when an older harvest **still has** the grain it should have left. With nothing left in older harvests, the list is empty.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- A partner's load takes from the older harvest what it still has, and may end in two harvests, as the new exits do. A load of the company changes only when it fits whole: its sale has one price, one bill and one nota, and isn't divided.
- Only the owner, in person, sees the list and gives the order: it shows balances and results.
- The list has no cut-off date: it doesn't know which exits came before the rule. One posted after it is there only when older grain was registered later, with an earlier day.

## What goes in the list

Tickets of exit posted before the rule, of grain, with no harvest picked by a person, not undone. From the oldest to the newest, for each owner and product, the grain it would take is of the first harvest, sem safra first, that comes before the one it left, had started by that day, and has had the grain from that day until today, not counting what the lines above already take.

What a line would give back to the harvest it left isn't counted either: after some are changed, a new count may bring others, and the page says so. Example: Milho 2024 has 200 sc; A, 200 sc, left Milho 2025, and B, 200 sc, left Milho 2026. Only A is there. With A changed, Milho 2025 has 200 sc again, and B appears.

| Kept out, and shown apart | What the line says |
|---|---|
| either harvest has a closing in force | "A safra Milho 2025 está fechada." |
| the month of the exit is closed | "O mês 11/2026 está fechado." |
| the sale is in a contract, which is of one harvest | "A venda está no contrato 901/2026, da safra Milho 2026." |
| a load of the company that fits only in part | "Só cabem 400,00 sc das 500,00 sc desta carga." |
| the stock is still working on the ticket | "O estoque ainda está registrando. Tente daqui a pouco." |
| the ticket was corrected at the scale, which fixes on it the harvest where it was (Q2) | "A safra está fixada no ticket." |

While there is no button, no line says what to reopen, and the notice at the top ends with "Ainda não dá para mudar por aqui.": the owner would reopen for nothing. With the buttons (slice 6) that phrase goes, and two sentences come back: "Reabra o fechamento dela para mudar esta saída.", after the closed harvest, and "Reabra o mês para mudar esta saída.", after the closed month.

## User stories

- **US-1** As the owner, I want to see which old exits would leave another harvest and what that does to each balance and result, so that I decide with the numbers in front of me.
- **US-2** As the owner, I want to change one or all of them, and be able to go back, so that the harvests show what is in the silo.

## Acceptance criteria

Milho 2025: João 300 sc, the company 1.000 sc. Milho 2026: João 100 sc, the company 200 sc. Old exits, all from Milho 2026: 48101, João, 500 sc; 48115, the company, 600 sc, sold at R$ 60,00 without a contract; 48120, the company, 500 sc, without a contract; 48130, the company, 400 sc, in contract 901/2026.

### The list

- **AC-1** Given those exits, then "Saídas antigas e a safra", in Estoque > Safras, says "2 saídas mudariam de safra" and shows 48101 ("300,00 sc de Milho 2025 e 200,00 sc de Milho 2026") and 48115 ("600,00 sc de Milho 2025"), each with day, owner, product and a link to the ticket. Under "Ficam como estão": 48120, "Só cabem 400,00 sc das 500,00 sc desta carga.", and 48130, for its contract.
- **AC-2** "O que muda em cada safra" shows, with all of them changed: João, Milho 2025 from 300,00 to 0,00 sc and Milho 2026 from 100,00 to 400,00 sc; the company, from 1.000,00 to 400,00 sc and from 200,00 to 800,00 sc. "Vendido" passes 600,00 sc to Milho 2025 and "Resultado bruto" shows before and after in each. The total of each owner doesn't change, and the page says so.
- **AC-3** Given Milho 2024 has a closing in force and 48050 would leave it, then 48050 is under "Ficam como estão", and the closing shows what it keeps and what it would show if closed again: "Estoque da companhia: 250,00 sc → 0,00 sc". The closing itself never changes.
- **AC-4** Opening the page writes nothing. It is counted again each time, with the balances of that moment. With nothing to change: "Nenhuma saída antiga mudaria de safra."
- **AC-5** A member, a key or the assistant, the owner's too: 403 and no link on the screen. Another company's exit never appears. A farm has no such page.

### The order

- **AC-6** Given 48115 chosen, when the owner clicks "Mudar 1 saída", then the confirmation repeats that line and its balances and says "O preço, a conta, a nota e o contrato não mudam." Confirmed, 600 sc pass from Milho 2025 to Milho 2026 on the day of the exit, the sale becomes of Milho 2025, and its R$ 36.000,00, bill and nota are the same.
- **AC-7** Given 48101, then 300 sc of João pass; his withdrawal and its fee are the same, and the ticket shows both harvests.
- **AC-8** "Mudar todas" takes up to 100, from the oldest. Each one is saved by itself and answers by itself; one refused doesn't stop the others, and the answer says which and why.
- **AC-9** Given a balance changed after the page opened, then 409 `balances_changed`, "Os saldos mudaram. Confira de novo.", with the new numbers and nothing written. Given a harvest or a month closed in between, then that line answers its text of the table and stays as it was.
- **AC-10** Given 48115 changed, then its ticket and the page show "Safra mudada por Ana em 05/01/2027: de Milho 2026 para Milho 2025", with "Voltar como estava" while Milho 2026 still has the 600 sc and neither harvest nor the month is closed. It leaves everything as before the order.
- **AC-11** Given a changed ticket is undone later, by the ways that exist, then the grain goes back to the harvest it now counts as having left, not to the first one.
- **AC-12** Each change has its audit record: the ticket, the two harvests, the quantity, who, and that it came from this page; the sale's has the harvest before and after. `movimentos.csv` brings the change, and `vendas.csv` the new harvest. A reopened closing, kept as history, doesn't change.

## Data that exists and older versions

The release changes no record. Only the owner's click does: it adds a movement and changes the harvest written on the sale, both reversible by AC-10. The two modules that follow the change must read it one release before the button exists; otherwise, going back would leave the stock in one harvest and the sale in another.

## Notes for the Architect

- The change is the harvest correction tied to the ticket that A4 builds for entries, with its undo that follows the grain (A1). This page is its use for exits, by the owner. A new `TransferPurpose` isn't needed: `Correction` already means it, and `finance` creates nothing from it.
- `inventory` publishes the new harvest of the load; `finance` writes it on the sale, or on a withdrawal moved whole, and `weighing` on `posted_harvest_id` (`null` when it ended in two). `finance` answers the harvest closings, the contract of the sale and the two results; `weighing` answers whose harvest was picked by a person.
- Docs in the same change: `tickets-and-purchases.md`, `transfers-and-reversals.md`, `harvest-position.md`, `outbound-fifo-by-harvest.md` (AC-8), ADR 0055 (D4).

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The list and the balances, in the API (AC-1, AC-2, AC-4, AC-5) | `inventory` | nothing |
| 2 | Sold and result, before and after, per harvest and closing (AC-2, AC-3) | `finance` | 1 |
| 3 | The page, only to read (AC-1 to AC-5): the list he asked for | frontend | 1, 2 |
| 4 | The sale, the withdrawal and the ticket follow a change of harvest: reading only | `finance`, `weighing` | nothing; **one release before 5** |
| 5 | The order and "Voltar como estava" (AC-6 to AC-12) | `inventory` | 4 in the air; A4 and A1 |
| 6 | The buttons, with the two "Reabra…" sentences above | frontend | 5 |

**Out of scope:** exits typed by hand (a person chose the harvest); entries (A4); changing a closing's kept numbers; doing any of this by a command.

## Open questions

**Q1.** A load of the company that fits only in part. Example: 400 sc are left in Milho 2025 and the load has 500 sc, sold and paid. (a) It stays as it is, and the 400 sc stay in Milho 2025 until a smaller load or a correction by hand. (b) The ticket is undone and posted again in two harvests: the sale becomes two, the price is typed again, and with money received or a nota it can't be done. **Recommendation: (a).** Built this way until he answers.

**Q2.** A load corrected at the scale. Example: 48117, the company, 500 sc of Milho 2026, corrected at the scale to 490 sc: the system posts it again in Milho 2026 and writes that harvest on the ticket, though nobody picked it. (a) It stays, shown under "Ficam como estão". (b) It can change as the others. **Recommendation: (b)**, with the order (slice 5): nobody picked that harvest. Built as (a) until he answers.
