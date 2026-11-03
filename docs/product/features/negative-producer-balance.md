# Producer balance may go negative on a weighing ticket (with a warning to transfer)

**Status:** specified; **blocked** by Q1 to Q7 (slice 1 is marked ready when Q1, Q2 and Q3 are answered) · **Backlog:** #72 (proposed number; the Maestro confirms) · **Modules:** `inventory` (balances, movements), `weighing` (the ticket's stock answer and repost), `finance` (reads), frontend · **Company kinds:** those that store third parties' grain (grain merchant) · **Input:** the user's request of 2026-11-04, about the refusal "Recusado pelo estoque: O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket.": "não gostei que isso aconteça, eu prefiro que a entidade fique negativa no caso e avise para que seja feito uma transferência" · **Rules linked, not copied:** [stock balances](../../../backend/crates/inventory/docs/stock-balances.md), [movements](../../../backend/crates/inventory/docs/movements.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md), [harvest position](../../../backend/crates/finance/docs/harvest-position.md), [stock-final-weight](stock-final-weight.md), [harvest-close](harvest-close.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Problem

A producer drives out more grain than his balance holds (the scale measured it; the grain has left). Today `inventory` refuses the exit (`insufficient_stock`), the ticket waits in `weighing` as "Recusado pelo estoque", and the clerk must register a sale to the producer and relaunch the ticket. The user prefers that **the producer's balance goes negative** and the system **warns** that a transfer is needed.

## What exists (checked in the docs and the code paths)

| Where | Today | Source |
|---|---|---|
| The rule | a balance is never negative: a movement that would make it so is rejected and nothing is written; the table has `CHECK (quantity >= 0)` | inventory `CLAUDE.md`; [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) |
| **Flows that refuse (`insufficient_stock`)** | every line that takes quantity out: manual `Exit`, `Loss`, `Adjustment` decrease, `Transfer` origin; a **ticket exit** (outbound); the **reversal** of an entry (the stock no longer has it); the reversal of an input purchase; the **field application** (inputs from the company's stock, fields AC-13); the purchase por fixação of a producer (contract-payment-modalities AC-8) | [movements](../../../backend/crates/inventory/docs/movements.md), [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md) |
| The producer's withdrawal beyond his balance | the ticket is `Rejected`; he "buys the difference" (a `Sale` transfer from the company's stock, which `finance` turns into a sale at the lousa plus the withdrawal markup, R$ 10,00 per saca by default); then `repost` | [weighing, Stock](../../../backend/crates/weighing/docs/stock.md); stock-final-weight AC-11 |
| The company's **own** stock beyond its balance | the ticket is `Rejected` and becomes the harvest's **sobra técnica** when the owner closes the harvest; this depends on the refusal | [harvest-close](harvest-close.md); [harvest position](../../../backend/crates/finance/docs/harvest-position.md) |
| Reads of balances | the harvest position lists the owners' balances **above 0** only; the stock screen hides zero balances; the farm reads its balance at a cerealista | [harvest position](../../../backend/crates/finance/docs/harvest-position.md); [farm-balance-at-grain-merchant](farm-balance-at-grain-merchant.md) |
| Non-grain products | the balance carries a `value` for the average cost, never negative | [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) |

**Important:** the refusal is also what produces the **sobra técnica** of the company's own stock, so allowing a negative there would silently change the harvest closing. The user spoke of "a entidade" (the producer); I scope the change to the **producer's (third party's) balance** and keep the company's own stock as is (Q2).

## Recommended behavior (proposal)

An **outbound weighing ticket of a third-party owner** beyond his balance is **posted**: the ticket is "No estoque", the producer's balance becomes negative, and the system **shows a warning** on the ticket and in the stock area, asking for a transfer. The warning disappears by itself when the balance is back to 0 or more. Everything else keeps refusing, because a person typing a manual movement can type it right and a negative from a typing error would go unnoticed.

## Questions for the user (each answerable in one line; recommendation first)

1. **Only weighing tickets, or also movements typed by hand** (exits, losses, withdrawals, transfers, a fixation)? Recommendation: **only weighing tickets** (the grain already left, the scale measured it); by hand the system keeps refusing.
2. **The company's own stock** (not a producer): keep refusing, because the refused loads are the "sobra técnica" of the harvest closing? Recommendation: **yes, keep**.
3. **Transfer from where?** The system already has: (a) a sale from the company's stock to him (he buys the difference, at the lousa plus the withdrawal markup) and (b) a correction transfer from another producer. Recommendation: **either, as today**; nothing new to build.
4. **Where and for whom the warning:** on the ticket, a "Saldo negativo" mark/filter on the stock screen, and a home card with the count; shown to members who can read stock. Recommendation: **all three**.
5. **Limit:** none, or a ceiling (for example up to 500 sc negative, then refuse)? Recommendation: **no limit**, with the warning; a ceiling can come later if it becomes a problem.
6. **Tickets already refused** by this rule: relaunch them **all at once** after your confirmation (one click, in order of weighing), **automatically**, or one by one as today? Recommendation: **all at once, with a confirmation**.
7. **Reports:** show the negative balances in the harvest position, listed apart ("Devendo") and not netted against the other producers' positives? And the farm, who reads its balance at a cerealista, sees a negative as negative? Recommendation: **yes to both**.

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **A third party's outbound ticket may take the balance below 0** and is posted (AC-1 to AC-5, AC-13, AC-14) | Q1 to Q3; a schema delta of the balance rule (Database Architect, via the Maestro) | specified; **blocked by Q1 to Q3** |
| 2 | **The warning and the way out**: ticket, stock screen, home card, automatic clearing (AC-6 to AC-9) | slice 1; Q4 | specified; blocked by slice 1 and Q4 |
| 3 | **Tickets already refused**: bulk relaunch (AC-12) | slice 1; Q6 | specified; blocked by slice 1 and Q6 |
| 4 | **Reports and reads** (harvest position, the farm's view, export, assistant) (AC-10, AC-11, AC-15, AC-16) | slice 1; Q7 | specified; blocked by slice 1 and Q7 |

## 1. The ticket posts below zero

- **AC-1.** Given an outbound weighing ticket of a **third-party owner** (a producer) with a final weight above his balance of that product and harvest, when the stock answers, then the ticket becomes `Posted` ("No estoque"), the exit is recorded in full, and the owner's balance is negative by the difference. No "Recusado pelo estoque" for this reason.
- **AC-2.** Given an outbound ticket of the **company's own stock** beyond its balance, then it is still refused (`insufficient_stock`) and becomes the sobra técnica at the harvest closing, unchanged ([harvest-close](harvest-close.md)). *(Q2)*
- **AC-3.** Given any movement registered by a person (manual exit, loss, adjustment decrease, transfer from a balance, a withdrawal), a field application, a fixation or the reversal of an entry, beyond the balance, then it is refused as today with 422 `insufficient_stock` (message "Saldo insuficiente."); when the owner's balance is **already negative**, the message adds "O saldo de {nome} está negativo." *(Q1)*
- **AC-4.** Given a product that is not grain (fuel, fertilizer, seed), then nothing changes: the balance and its average cost never go negative.
- **AC-5.** Given the ticket posted below zero, then its screen says, in pt-BR: "O estoque de {produtor} ficou negativo em {x} sc. Registre uma transferência para cobrir a diferença." with the actions of AC-8, and the ticket list marks it "Saldo negativo".

## 2. The warning and the way out

- **AC-6.** Given the stock screen, then a negative balance is **shown** (with the minus sign and the mark "Saldo negativo"), is **never hidden** by the "hide zero" filter, and the screen has a filter "Saldo negativo". *(Q4)*
- **AC-7.** Given a member who can read stock balances, then the home page shows the card "Saldos negativos" with the number of producers below zero (and the total in sacas), opening the stock screen filtered; given zero, the designer decides to hide or show it; given a member who cannot read stock, no card. *(Q4)*
- **AC-8.** Given a negative balance, then the clerk covers it with a transfer that already exists: a **sale** from the company's stock to the producer (which `finance` bills at the lousa plus the markup) or a **correction** from another producer's balance (Q3); the screen offers both from the warning. No new kind of movement is created.
- **AC-9.** Given the balance back to 0 or more, then the warning, the mark and the card count clear **by themselves**; the ticket stays "No estoque". Given a balance still negative, the warning stays, however many tickets contributed.

## 3. Reads, reports, tickets already refused

- **AC-10.** Given a producer with a negative balance, then he cannot sell, be bought from (a purchase, a fixation) or withdraw more until it is covered (AC-3); a **sale** to him from the company's stock, the way out, is allowed.
- **AC-11.** Given the harvest position, then the owners' balances list the negative ones too, in a separate group "Devendo", **not netted** against the other balances; the totals of positives do not change, and a new line shows the sacas owed in total. *(Q7)*
- **AC-12.** Given tickets already `Rejected` with `insufficient_stock` of third-party owners, then the system offers "Relançar recusados por saldo" on the tickets list: it shows how many and the total sacas, asks the clerk to confirm, and relaunches them in order of weighing; each relaunch follows AC-1. Nothing is relaunched without the confirmation; tickets of the company's own stock are never part of it (AC-2). *(Q6)*
- **AC-13.** Given two tickets of the same producer arriving at once, then both are recorded and the balance is the exact sum (no lost update, no double warning); the order of arrival decides nothing.
- **AC-14.** Given audit and permissions, then the ticket's stock answer and the transfer are audited as today; seeing the warning needs the permission to read stock balances; every figure belongs to one company (another company's producer never shows).
- **AC-15.** Given the stock export and the assistant, then the balances list negative values as they are (the assistant reads them with the permission of the member).
- **AC-16.** Given the farm's read of its balance at a cerealista, then a negative balance is shown as negative with the note "Saldo negativo: o cerealista tem grão retirado a mais." *(Q7; proposal)*

## Existing data and risk (for the Database Architect)

No balance is negative today, so no data changes. The rule "a balance is never negative" is a database `CHECK` and a domain rule; relaxing it only for third-party grain balances is a **widening**, not a loss of data, but it touches the foundation of the ledger. The Database Architect and the Software Architect decide how to keep the company's own stock and non-grain products strictly non-negative; I specify the outcome only.

## Not part of this (noted)
- The board line "Review #32 Q1/Q2" (a refused ticket corrected after the closing; the sobra entering stock at cost 0) is a different question and is unchanged.
- Charging a fee or interest on a negative balance; notifying the producer by WhatsApp.
