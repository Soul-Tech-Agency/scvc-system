# Purchase split across purchase contracts (one delivery, several purchase contracts)

**Status:** specified (user, 2026-12-11); Q-1 to Q-6 open, none blocks the Architect · **Backlog:** #130, right after #121 part 2 · **Track:** Full (money, payables, withholdings, commissions, a new link) · **Modules:** `finance` (purchases, contracts, titles, withholdings, commissions, export, audit), `inventory` (reads the ticket's entry: owner, product, harvest, final weight), `weighing` (the ticket screen shows the purchases), `fiscal` (the producer's notes per part or per ticket), `mcp`, frontend · **Company kinds:** `GrainMerchant` (purchase contracts are the grain merchant's on the screens, [company kinds](../../../backend/crates/finance/docs/company-kinds.md)) · **Sale side:** [sale-allocations](sale-allocations.md) (#121); the order suggestion and the note basis are the same on both sides (user, 2026-12-11).

Rules it builds on, not copied: [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [Purchase](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#purchase), [Contract](../../../backend/crates/finance/docs/contracts.md#contract), [withholdings](../../../backend/crates/finance/docs/withholdings.md), [brokerage](../../../backend/crates/finance/docs/brokerage.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md).

## Problem

A producer's delivery often covers more than one of his purchase contracts: contract A is almost full, the rest of the truck goes to B. Today a purchase is a quantity taken from the producer's balance with one contract or one spot price, not linked to any ticket ("Which ticket the sacas came from doesn't matter"). The clerk can register one purchase per contract, but by hand, one at a time, with no suggestion of which contract comes next, and the ticket never shows where its sacas went, nor which producer's note covers each part.

Who has it: the commercial clerk (registers the purchases), finance (pays each contract's payable), the owner (each contract's delivered and remainder).

## User stories

- **US-1** As a commercial clerk, I want one action "Dividir entre contratos" on a producer's delivery, so that I register every contract's part at once.
- **US-2** As a commercial clerk, I want the system to suggest filling the producer's contracts in order, closing one before the next, so that I only check and confirm.
- **US-3** As the owner, I want the ticket to show where its sacas went (each contract's part and what stayed in deposit), so that a delivery is traceable.
- **US-4** As finance, I want each part to show which producer's note covers it, and on which basis, so that no payment is made without knowing its note.

## Acceptance criteria

Texts users read are pt-BR. Quantities are grams in the API; screens type kg with the sacas beside.

### The split

- **AC-1** Given an inbound ticket of a producer posted to his balance, when a member with `purchase:create` (or the owner) opens "Dividir entre contratos" on the ticket, then each line is an open purchase contract of that producer for the ticket's product and harvest (number, pricing, remaining quantity), or "Pela lousa" (a spot price, as [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), the "Negociar preço" rule included), with a quantity in kg and the sacas beside; the screen shows live "Comprado {kg} kg ({sc} sc) de {kg} kg · Em depósito {kg} kg ({sc} sc)".
- **AC-2** (user, 2026-12-11) Given the dialog opens, then it **suggests** the lines in contract order, oldest first ([pending Q-4], as [sale-allocations](sale-allocations.md) Q-17), each contract up to its remaining quantity (`quantity − delivered`) before the next; what no contract takes stays "Em depósito". The user may change, remove or add any line before confirming; nothing is written by the suggestion. Example [the user's]: contracts A (1.000 sc, 900 sc delivered) and B (1.000 sc, nothing delivered), a ticket of 400 sc → A 100 sc (A reaches its quantity), B 300 sc, 0 sc in deposit.
- **AC-3** Given the confirmation, then in one transaction one `Purchase` per line is registered with the ticket as its origin (`ticket_id`, name the Architect's), each by today's rules: priced by its contract (`Fixed`: its price; `ToBeFixed`: the lousa in effect plus `premium`, see Q-5) or the spot price, the producer's withholdings, its payable, the contract's broker commission, and its `PurchaseRegistered`; either every line is registered or none.
- **AC-4** Given lines summing above the ticket's final weight minus what earlier purchases of the ticket (not `Canceled`) took, then nothing is written: "A soma passa do peso do ticket em {kg} kg.", and **Confirmar** is disabled before that. A remainder stays in the producer's balance as deposit; it is not a purchase.
- **AC-5** Given a line, then its contract is a purchase contract of the producer, of the ticket's product and harvest (`contract_harvest_mismatch`), open (`contract_closed`), not removed (404); one failing line refuses all. A line with quantity 0 or less: "Informe uma quantidade maior que zero."
- **AC-6** [pending Q-1] Given a line above the contract's remaining quantity, then, as the sale side (#121 AC-11, kept by the user on 2026-12-11), the screen warns "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada.", saves only after the confirmation, marks the contract "Acima do contrato", and suggests the excess to the next contract.

### Where the sacas went

- **AC-7** Given a split ticket, then the ticket's screen lists its purchases: contract number (or "Pela lousa"), sacas, price, status, and note (AC-10), and "Em depósito: {sc} sc" for the rest; each contract's screen lists its purchases with the ticket's code. A purchase without a ticket shows "Sem ticket".
- **AC-8** Given the release, then no existing purchase changes and none gets a ticket by itself (no backfill); linking an existing purchase is Q-2.
- **AC-9** Given a wrong split, then it is corrected as any purchase today: by reversing the wrong purchase's transfer ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)), which cancels it or, when its payable has settlements, marks it `Reverted` ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 5); the ticket's quantity is free again and the dialog may be used again. A priced purchase's contract never changes.

### Notes (user, 2026-12-11)

- **AC-10** Given a split ticket, then its producer's notes follow one basis per ticket: **"Por sacas"**: one note per part (purchase), linked to that purchase (today's attach, [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md#keeping-a-note-issued-elsewhere)); **"Por ticket"**: one note covering every part of the ticket (F-1). Each part shows "NF {número} · por sacas", "NF {número} · por ticket", or "Sem nota", on the ticket and on the contract; no part is covered by two notes, nor left ambiguous. The basis is set by the first note linked and is free again only when every note of the ticket is unlinked or removed. Example: the 400 sc ticket "por sacas": A "NF 5531 · por sacas", B "Sem nota"; "por ticket": A and B "NF 5531 · por ticket".
- **AC-11** Given a note issued by the company on a purchase (the entry note), then it waits for the accountant ([fiscal Pending](../../../backend/crates/fiscal/docs/pending.md) 2, A2); until then only the producer's notes are linked.

### Assistant, audit, export

- **AC-12** Given the split, then each purchase is audited as `finance.purchase.register` with the ticket; the company export's purchases file carries the ticket.
- **AC-13** Given the assistant, then the split is one `preview_write` listing every line (contract, sacas, price, payable, commission, "Em depósito") and `apply_confirmed` registers exactly that or refuses when the ticket's free quantity changed; closed until its enricher exists.
- **AC-14** Given a farm company, then the action is hidden, as purchase contracts are.

## Slices

| # | Slice | ACs |
|---|---|---|
| P1 | Purchase linked to its ticket; the split as one transaction; ticket and contract show the parts | AC-1, AC-3 to AC-9, AC-12, AC-14 |
| P2 | The suggestion in contract order | AC-2 |
| P3 | Notes per part or per ticket | AC-10, AC-11 (needs F-1) |
| P4 | Assistant | AC-13 |

## Out of scope

- One ticket with grain of several owners (#127 Q-15: a separate item when a real case shows up).
- Issuing the company's entry note (fiscal Pending 2).
- Changing how the balance works: a purchase still takes from the producer's balance of the harvest; the ticket link is traceability, not a separate stock.

## Conflicts with module docs (not settled here)

- **F-1** [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md): an invoice links at most one operation (`fiscal.invoice_operations`, 1:1 by `invoice_id`); "Por ticket" needs one producer's note linked to several purchases (or to the ticket). The Architect.
- **F-2** [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) ("which ticket the sacas came from doesn't matter") and the Purchase entity (no ticket): a new optional link; `finance` reads the ticket's entry (owner, product, harvest, final weight) through a port to `inventory` or `weighing` (the Architect).
- **F-3** A purchase of a `ToBeFixed` contract is priced when registered ("he chooses the moment"): a split at delivery fixes that part at once (Q-5).

## Open questions

- **Q-1: Above the contract on the purchase side.** | Recommended: as the sale side (AC-6): allowed with confirmation, "Acima do contrato", excess suggested to the next contract | Options: that / refused.
- **Q-2: Linking an existing purchase to a ticket.** | Recommended: optional, by `purchase:update`, while the ticket's sum stays within its weight, audited; no automatic backfill | Options: that / never.
- **Q-3: A split ticket reversed or corrected at the scale.** | Recommended: its purchases stay (they took from the balance, today's rule), the ticket shows "Ticket estornado: confira as compras" and the office reverses them by hand | Options: that / block the ticket's reversal while it has purchases.
- **Q-4: "Oldest first" by what?** Same as [sale-allocations](sale-allocations.md) Q-17. | Recommended: `delivery_from`, then registration.
- **Q-5: A `ToBeFixed` purchase contract in the split.** | Recommended: the line prices that part at the lousa in effect plus `premium` (the producer fixes it now) and the dialog says "Esta parte fica fixada pela lousa de hoje."; a producer who doesn't want to fix leaves it "Em depósito" | Options: that / leave `ToBeFixed` contracts out of the suggestion.
- **Q-6: May one purchase cover several tickets?** | Recommended: not in this feature (each line is one ticket's); existing purchases without a ticket stay | Options: no / yes.
