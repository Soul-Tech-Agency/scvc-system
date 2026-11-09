# Producer balance may go negative on a weighing ticket (with a warning to transfer)

**Status:** user answers of 2026-11-04 00:35 recorded; slice 1 **ready** for tickets and hand-registered purchases and withdrawals; the rest waits for Q-A to Q-D · **Backlog:** #72 (proposed number; the Maestro confirms) · **Modules:** `inventory` (balances, movements), `weighing` (the ticket's stock answer and repost), `finance` (reads), frontend · **Company kinds:** those that store third parties' grain (grain merchant) · **Input:** the user's request of 2026-11-04, about the refusal "Recusado pelo estoque: O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket.": "não gostei que isso aconteça, eu prefiro que a entidade fique negativa no caso e avise para que seja feito uma transferência" · **Rules linked, not copied:** [stock balances](../../../backend/crates/inventory/docs/stock-balances.md), [movements](../../../backend/crates/inventory/docs/movements.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md), [harvest position](../../../backend/crates/finance/docs/harvest-position.md), [stock-final-weight](stock-final-weight.md), [harvest-close](harvest-close.md)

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

## User decisions (2026-11-04 00:35, relayed by the Maestro; logged in `docs/delivery/decisions.md`) [confirmed]

1. **Both**: weighing tickets **and** purchases/withdrawals registered by hand may take the producer's balance below zero.
2. **Warning** on the ticket, a **"Saldo negativo" badge** on the producer's stock screen, and a **home card until resolved**.
3. The way out: a transfer **from another producer or from the company's own stock** (a sale to the producer), either.
4. **No limit**, only the warning.
5. Tickets **already refused** by the stock are **re-sent automatically**.

## Recommended behavior (proposal, after the answers)

A third-party owner's (producer's) balance may go **below zero** when the exit comes from an **outbound weighing ticket** or from a **purchase or withdrawal registered by hand**; the movement is recorded in full and the system warns. The company's own stock, non-grain products, and the other hand movements keep refusing until the user says otherwise (Q-A, Q-B). One risk the user should know: by hand, a typing mistake (a purchase of 1.000 sc instead of 100) now registers silently as "grain the producer does not have"; I propose a confirmation in the form (AC-3a) in addition to the warning afterwards.

## Questions still open for the user (short, one line each)

Q-A. **The company's own stock** (not a producer): keep refusing when it would go below zero, because those refused loads become the "sobra técnica" of the harvest closing? *(recommendation: yes, keep; you did not say otherwise)*
Q-B. **Other hand movements** that take grain out of a producer's balance: a loss, an adjustment to less, a transfer out, a fixation. Which may also go negative? *(recommendation: fixation yes, as it is a purchase; loss, adjustment and transfer out no, so the transfer that covers one producer cannot push the other below zero)*
Q-C. **Tickets already refused, sent again automatically:** once, when this goes live, in order of weighing, only for producers (never the company's own stock), and leaving out tickets of a **harvest already closed** (you decide those one by one)? *(recommendation: yes to all)*
Q-D. **Reports:** the harvest position lists the negative balances in a group "Devendo", not netted against the positives; and the farm sees a negative at the cerealista as negative? *(recommendation: yes to both; shown as proposed until you answer)*

Answered and no longer asked: tickets only or also by hand (answered: both), where to warn (answered), where the transfer comes from (answered: either), limit (answered: none), what to do with refused tickets (answered: automatic).

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **A producer's balance may go below zero** on an outbound ticket and on a purchase or withdrawal registered by hand (AC-1, AC-3, AC-3a, AC-4, AC-13, AC-14) | a schema delta of the balance rule (Database Architect, via the Maestro); the Software Architect for the hand flows | **ready** (decided by the user) |
| 2 | **The warning and the way out**: ticket, producer's stock screen badge, home card until resolved (AC-5 to AC-9) | slice 1 | **ready** (decided by the user); starts with slice 1 |
| 3 | **Tickets already refused sent again automatically** (AC-12) | slice 1; Q-C | specified; blocked by Q-C |
| 4 | **Reports and reads** (harvest position, the farm's view, export, assistant) (AC-10, AC-11, AC-15, AC-16) | slice 1; Q-D | specified; blocked by Q-D (proposed meanwhile) |

## 1. The ticket posts below zero

- **AC-1.** Given an outbound weighing ticket of a **third-party owner** (a producer) with a final weight above his balance of that product and harvest, when the stock answers, then the ticket becomes `Posted` ("No estoque"), the exit is recorded in full, and the owner's balance is negative by the difference. No "Recusado pelo estoque" for this reason.
- **AC-2.** Given an outbound ticket of the **company's own stock** beyond its balance, then it is still refused (`insufficient_stock`) and becomes the sobra técnica at the harvest closing, unchanged ([harvest-close](harvest-close.md)). *(Q-A, kept until the user says otherwise)*
- **AC-3.** Given a **purchase from a producer** or a **withdrawal** (an exit of a producer's grain) registered by hand, or a fixation of his purchase contract, beyond his balance, then it is recorded in full and his balance goes negative, as a ticket does (AC-1). Given a loss, an adjustment to less, a transfer out of a balance, a field application or the reversal of an entry, beyond the balance, then it is still refused with 422 `insufficient_stock` ("Saldo insuficiente."); when the owner is already negative the message adds "O saldo de {nome} está negativo." *(Q-B; the second half is a proposal)*
- **AC-3a.** *(proposal)* Given a purchase or withdrawal typed by hand that will take the producer below zero, then before saving the form says "Este lançamento deixa o saldo de {nome} negativo em {x} sc. Confirmar?" and saves only after the clerk confirms; the same through the assistant's preview (AC-24 of the assistant spec). A ticket (the scale measured it) has no such step.
- **AC-4.** Given a product that is not grain (fuel, fertilizer, seed), then nothing changes: the balance and its average cost never go negative.
- **AC-5.** Given the ticket posted below zero, then its screen says, in pt-BR: "O estoque de {produtor} ficou negativo em {x} sc. Registre uma transferência para cobrir a diferença." with the actions of AC-8, and the ticket list marks it "Saldo negativo". The same warning appears on the form of a purchase or withdrawal after saving.

## 2. The warning and the way out

- **AC-6.** Given the producer's stock screen, then a negative balance is **shown** (with the minus sign and the badge "Saldo negativo"), is **never hidden** by the "hide zero" filter, and the screen has a filter "Saldo negativo". *(decided)*
- **AC-7.** Given a member who can read stock balances, then the home page shows the card "Saldos negativos" with the number of producers below zero (and the total in sacas), **until resolved** (it shows only while at least one balance is negative), opening the stock screen filtered; a member who cannot read stock sees no card. *(decided)*
- **AC-8.** Given a negative balance, then the clerk covers it with a transfer that already exists: a **sale** from the company's own stock to the producer (which `finance` bills at the lousa plus the markup) or a **correction** from another producer's balance; either (decided); the screen offers both from the warning. No new kind of movement is created, and the source of a correction must hold the quantity (AC-3).
- **AC-9.** Given the balance back to 0 or more, then the warning, the mark and the card count clear **by themselves**; the ticket stays "No estoque". Given a balance still negative, the warning stays, however many tickets contributed.

## 3. Reads, reports, tickets already refused

- **AC-10.** Given a producer with a negative balance, then he cannot sell, be bought from (a purchase, a fixation) or withdraw more until it is covered (AC-3); a **sale** to him from the company's stock, the way out, is allowed.
- **AC-11.** Given the harvest position, then the owners' balances list the negative ones too, in a separate group "Devendo", **not netted** against the other balances; the totals of positives do not change, and a new line shows the sacas owed in total. *(Q-D)*
- **AC-12.** Given the release, then the tickets already `Rejected` with `insufficient_stock` of third-party owners are **sent again automatically**, **once**, in order of weighing, each following AC-1; tickets of the company's own stock are never part of it (AC-2), and tickets of a harvest already **closed** are left out and listed for the clerk to decide one by one *(Q-C; the exclusion is a proposal)*. The result is recorded (how many sent, how many left out) and visible to the owner; a ticket that fails for another reason stays `Rejected` with that reason. Afterwards nothing is refused for this reason, so nothing waits any more.
- **AC-13.** Given two tickets of the same producer arriving at once, then both are recorded and the balance is the exact sum (no lost update, no double warning); the order of arrival decides nothing.
- **AC-14.** Given audit and permissions, then the ticket's stock answer and the transfer are audited as today; seeing the warning needs the permission to read stock balances; every figure belongs to one company (another company's producer never shows).
- **AC-15.** Given the stock export and the assistant, then the balances list negative values as they are (the assistant reads them with the permission of the member).
- **AC-16.** Given the farm's read of its balance at a cerealista, then a negative balance is shown as negative with the note "Saldo negativo: o cerealista tem grão retirado a mais." *(Q-D; proposal)*

## Existing data and risk (for the Database Architect)

No balance is negative today, so no data changes. The rule "a balance is never negative" is a database `CHECK` and a domain rule; relaxing it only for third-party grain balances is a **widening**, not a loss of data, but it touches the foundation of the ledger. The Database Architect and the Software Architect decide how to keep the company's own stock and non-grain products strictly non-negative; I specify the outcome only.

## Not part of this (noted)
- The board line "Review #32 Q1/Q2" (a refused ticket corrected after the closing; the sobra entering stock at cost 0) is a different question and is unchanged.
- Charging a fee or interest on a negative balance; notifying the producer by WhatsApp.
