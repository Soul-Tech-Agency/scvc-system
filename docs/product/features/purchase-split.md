# Purchase split across purchase contracts (one delivery, several purchase contracts)

**Status:** specified (user, 2026-12-11; Q-1 to Q-6 answered the same day); no question open; F-1, F-2 and F-3 need the Architect · **Backlog:** #130, right after #121 part 2 · **Track:** Full (money, payables, withholdings, commissions, a new link) · **Modules:** `finance` (purchases, contracts, titles, withholdings, commissions, export, audit), `inventory` (reads the ticket's entry: owner, product, harvest, final weight), `weighing` (the ticket screen shows the purchases; the alert of AC-9a), `fiscal` (the producer's notes per part or per ticket), `mcp`, frontend · **Company kinds:** `GrainMerchant` (purchase contracts are the grain merchant's on the screens, [company kinds](../../../backend/crates/finance/docs/company-kinds.md)) · **Sale side:** [sale-allocations](sale-allocations.md) (#121); the order suggestion, the "Contrato completo" flag, "Acima do contrato" and the note basis are the same on both sides (user, 2026-12-11).

Rules it builds on, not copied: [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [Purchase](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#purchase), [Contract](../../../backend/crates/finance/docs/contracts.md#contract), [withholdings](../../../backend/crates/finance/docs/withholdings.md), [brokerage](../../../backend/crates/finance/docs/brokerage.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md).

## Problem

A producer's delivery often covers more than one of his purchase contracts: contract A is almost full, the rest of the truck goes to B. Today a purchase is a quantity taken from the producer's balance with one contract or one spot price, not linked to any ticket ("Which ticket the sacas came from doesn't matter"). The clerk can register one purchase per contract, but by hand, one at a time, with no suggestion of which contract comes next, and the ticket never shows where its sacas went, nor which producer's note covers each part.

Who has it: the commercial clerk (registers the purchases), finance (pays each contract's payable), the owner (each contract's delivered and remainder).

## Decisions (user, 2026-12-11)

| # | Decision | Rejected |
|---|---|---|
| Item | One "Dividir entre contratos" action on the purchase side; the ticket shows where its sacas went (a purchase linked to its ticket) | — |
| Order | The split suggests filling contracts in order, oldest first: delivery start date (`delivery_from`), ties by registration (`created_at`); editable before confirming (Q-4) | order by number |
| Complete | A contract the split fills is flagged "Contrato completo", stays open until the user closes it, and is never suggested again; it takes sacas only when the user deliberately sends an excess to it, under "Acima do contrato" | closing automatically |
| Above | Above the contract: the sale side's rule, allowed with confirmation, flagged "Acima do contrato", the excess suggested to the next contract (Q-1) | refused |
| Notes | "Por sacas" (one note per part) or "Por ticket" (one note for the whole ticket); every part shows which note covers it and on which basis | — |
| Old purchases | Not linked automatically; a manual link is allowed (Q-2) | never |
| Ticket deleted at the scale | The purchases stay; the ticket gets an alert (Q-3) | blocking the ticket's reversal |
| A fixar | A part on a `ToBeFixed` purchase contract enters **with no price** ("a fixar") and is priced only when the user registers its fixação, which may be outside the lousa (Q-5) | fixing the part at the day's lousa plus premium |
| One ticket | A purchase belongs to at most one ticket; the link is optional: purchases taken from the producer's accumulated balance with no ticket stay valid (Q-6) | one purchase over several tickets |

## User stories

- **US-1** As a commercial clerk, I want one action "Dividir entre contratos" on a producer's delivery, so that I register every contract's part at once.
- **US-2** As a commercial clerk, I want the system to suggest filling the producer's contracts in order, one before the next, so that I only check and confirm.
- **US-3** As the owner, I want the ticket to show where its sacas went (each contract's part and what stayed in deposit), so that a delivery is traceable.
- **US-4** As finance, I want each part to show which producer's note covers it, and on which basis, so that no payment is made without knowing its note.
- **US-5** As a producer's buyer, I want a part on a contract a fixar to wait for the producer's fixação, so that he fixes when he chooses, not at delivery.

## Acceptance criteria

Texts users read are pt-BR. Quantities are grams in the API; screens type kg with the sacas beside.

### The split

- **AC-1** Given an inbound ticket of a producer posted to his balance, when a member with `purchase:create` (or the owner) opens "Dividir entre contratos" on the ticket, then each line is an open purchase contract of that producer for the ticket's product and harvest (number, pricing, remaining quantity), or "Pela lousa" (a spot price, as [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), the "Negociar preço" rule included), with a quantity in kg and the sacas beside; the screen shows live "Comprado {kg} kg ({sc} sc) de {kg} kg · Em depósito {kg} kg ({sc} sc)".
- **AC-2** Given the dialog opens, then it **suggests** the lines in contract order, oldest first (by `delivery_from`, ties by `created_at`), each contract up to its remaining quantity (`quantity − delivered`) before the next, leaving out every contract flagged "Contrato completo" (AC-6a); what no contract takes stays "Em depósito". The user may change, remove or add any line before confirming; nothing is written by the suggestion. Example [the user's]: contracts A (1.000 sc, 900 sc delivered) and B (1.000 sc, nothing delivered), a ticket of 400 sc → A 100 sc, B 300 sc, 0 sc in deposit; A becomes "Contrato completo".
- **AC-3** Given the confirmation, then in one transaction one `Purchase` per line is registered with the ticket as its origin (`ticket_id`, name the Architect's), each by today's rules: a `Fixed` contract's price, or the spot price, with the producer's withholdings, its payable, the contract's broker commission, and its `PurchaseRegistered`; a `ToBeFixed` contract's part as AC-3a; either every line is registered or none.
- **AC-3a** (Q-5) Given a line on a `ToBeFixed` purchase contract, then its purchase is registered **unpriced** ("A fixar"), allocated to that contract, with no payable yet; the grain moves to the company's stock as for any purchase; the contract's `delivered` counts it. It gets its price, withholdings, payable and commission only when the user registers that part's fixação, at the price the user types (by default the lousa in effect plus the contract's `premium`; a different price follows "Negociar preço", [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase)). The dialog says "Esta parte entra a fixar: o preço vem na fixação." (F-3)
- **AC-4** Given lines summing above the ticket's final weight minus what earlier purchases of the ticket (not `Canceled`) took, then nothing is written: "A soma passa do peso do ticket em {kg} kg.", and **Confirmar** is disabled before that. A remainder stays in the producer's balance as deposit; it is not a purchase.
- **AC-5** Given a line, then its contract is a purchase contract of the producer, of the ticket's product and harvest (`contract_harvest_mismatch`), open (`contract_closed`), not removed (404); one failing line refuses all. A line with quantity 0 or less: "Informe uma quantidade maior que zero."
- **AC-6** (Q-1) Given a line above the contract's remaining quantity, then, as the sale side ([sale-allocations](sale-allocations.md) AC-11), the screen warns "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada.", saves only after the confirmation, marks the contract "Acima do contrato", and suggests the excess to the next contract.
- **AC-6a** Given a purchase contract whose `delivered` reaches its quantity, then it is flagged "Contrato completo" and stays open until the user closes it (`close`); it is never suggested in a later split (AC-2), and takes sacas only when the user adds it by hand, under AC-6. A reversal that brings `delivered` below the quantity removes the flag.

### Where the sacas went

- **AC-7** Given a split ticket, then the ticket's screen lists its purchases: contract number (or "Pela lousa"), sacas, price ("A fixar" while unpriced), status, and note (AC-10), and "Em depósito: {sc} sc" for the rest; each contract's screen lists its purchases with the ticket's code. A purchase without a ticket shows "Sem ticket".
- **AC-8** (Q-2, Q-6) Given the release, then no existing purchase changes and none gets a ticket by itself. A member with `purchase:update` may link an existing purchase to one ticket of the same producer, product and harvest, while the ticket's purchases stay within its final weight (AC-4), audited; a purchase is linked to at most one ticket, and a purchase with no ticket (taken from the producer's accumulated balance) stays valid and is still registered by `POST /purchases` as today.
- **AC-9** Given a wrong split, then it is corrected as any purchase today: by reversing the wrong purchase's transfer ([transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)), which cancels it or, when its payable has settlements, marks it `Reverted` ([stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement), step 5); the ticket's quantity is free again and the dialog may be used again. A priced purchase's contract never changes.
- **AC-9a** (Q-3) Given a split ticket reversed or deleted at the scale, then its purchases stay as they are (they took from the producer's balance), and the ticket and each of its purchases show "Ticket estornado na balança: confira as compras deste ticket."; the office reverses a purchase by hand if needed (AC-9).

### Notes (user, 2026-12-11)

- **AC-10** Given a split ticket, then its producer's notes follow one basis per ticket: **"Por sacas"**: one note per part (purchase), linked to that purchase (today's attach, [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md#keeping-a-note-issued-elsewhere)); **"Por ticket"**: one note covering every part of the ticket (F-1). Each part shows "NF {número} · por sacas", "NF {número} · por ticket", or "Sem nota", on the ticket and on the contract; no part is covered by two notes, nor left ambiguous. The basis is set by the first note linked and is free again only when every note of the ticket is unlinked or removed. Example: the 400 sc ticket "por sacas": A "NF 5531 · por sacas", B "Sem nota"; "por ticket": A and B "NF 5531 · por ticket".
- **AC-11** Given a note issued by the company on a purchase (the entry note), then it waits for the accountant ([fiscal Pending](../../../backend/crates/fiscal/docs/pending.md) 2, A2); until then only the producer's notes are linked.

### Assistant, audit, export

- **AC-12** Given the split, then each purchase is audited as `finance.purchase.register` with the ticket; a link or fixação later is audited too; the company export's purchases file carries the ticket.
- **AC-13** Given the assistant, then the split is one `preview_write` listing every line (contract, sacas, price or "A fixar", payable, commission, "Em depósito") and `apply_confirmed` registers exactly that or refuses when the ticket's free quantity changed; closed until its enricher exists.
- **AC-14** Given a farm company, then the action is hidden, as purchase contracts are.

## Slices

| # | Slice | ACs |
|---|---|---|
| P1 | Purchase linked to its ticket; the split as one transaction; ticket and contract show the parts; the scale alert | AC-1, AC-3 to AC-9a, AC-12, AC-14 (AC-3a needs F-3) |
| P2 | The suggestion in contract order and "Contrato completo" | AC-2, AC-6a |
| P3 | Notes per part or per ticket | AC-10, AC-11 (needs F-1) |
| P4 | Assistant | AC-13 |

## Out of scope

- One ticket with grain of several owners (#127 Q-15: a separate item when a real case shows up).
- Issuing the company's entry note (fiscal Pending 2).
- Changing how the balance works: a purchase still takes from the producer's balance of the harvest; the ticket link is traceability, not a separate stock.

## Conflicts with module docs (not settled here)

- **F-1** [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md): an invoice links at most one operation (`fiscal.invoice_operations`, 1:1 by `invoice_id`); "Por ticket" needs one producer's note linked to several purchases (or to the ticket). The Architect.
- **F-2** [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) ("which ticket the sacas came from doesn't matter") and the Purchase entity (no ticket): a new optional link; `finance` reads the ticket's entry (owner, product, harvest, final weight) through a port to `inventory` or `weighing`, and hears the ticket's reversal for AC-9a (the Architect).
- **F-3** (AC-3a vs [contracts](../../../backend/crates/finance/docs/contracts.md#contract), [Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase), [purchase update](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#purchase-and-sale)): today a `ToBeFixed` purchase contract's purchase is priced when registered (the lousa plus `premium`, "he chooses the moment"), a purchase contract has no fixations (`fixation_not_allowed`: "Num contrato de compra, cada fixação é uma compra"), and a purchase gets its `contract_id` only when priced. The user's rule needs an unpriced purchase allocated to the contract and a later fixação of it: a change to those three rules, for the Architect, then written into the finance docs.
- **F-4** "Contrato completo" (AC-6a and #121 AC-27b) is a new flag on both kinds of contract; not in [contracts](../../../backend/crates/finance/docs/contracts.md#contract) today.

## Open questions

None (Q-1 to Q-6 answered by the user on 2026-12-11; see Decisions).
