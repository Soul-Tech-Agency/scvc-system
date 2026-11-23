# Negative grain balance

**Status:** specified (decided 2026-11-23: N1–N13 with the recommended options; N14 with the accountant; one follow-up of N8 pending) · **Modules:** `inventory` (the rule), `weighing` (outbound tickets), `finance` (withdrawals, sales to producers, purchases), `party` (partner purge text), `fiscal` (an accountant question only), `data_export` (no change), frontend design (balances, tickets, movements, movement form, dashboard) · **Company kinds:** `Farm`, `GrainMerchant`

Decisions: [delivery decisions, 2026-11-22 "Negative stock: grain owners may go negative, item stock may not"](../../delivery/decisions.md) and 2026-11-23 "Negative grain balance #32: N1–N14". They reverse the 2026-11-22 entry "Producer negative balance: keep the current rule..." (block I).

Rules: [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners) (Negative balances), [Harvests](../../../backend/crates/inventory/CLAUDE.md#harvests), [Average cost](../../../backend/crates/inventory/CLAUDE.md#average-cost), [Purchases](../../../backend/crates/inventory/CLAUDE.md#purchases), [Reversing a movement](../../../backend/crates/inventory/CLAUDE.md#reversing-a-movement), [Tickets](../../../backend/crates/inventory/CLAUDE.md#tickets), [StockBalance usecases](../../../backend/crates/inventory/CLAUDE.md#stockbalance-1), [Concurrency](../../../backend/crates/inventory/CLAUDE.md#concurrency), [Tables](../../../backend/crates/inventory/CLAUDE.md#tables), [Public queries](../../../backend/crates/inventory/CLAUDE.md#public-queries); [weighing, Stock](../../../backend/crates/weighing/CLAUDE.md#stock); [finance, The stock and the money](../../../backend/crates/finance/CLAUDE.md#the-stock-and-the-money), [Withdrawal](../../../backend/crates/finance/CLAUDE.md#withdrawal), [Pending 2](../../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined), [Stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md); [party, Partner usecases](../../../backend/crates/party/CLAUDE.md) (purge); [fiscal, Pending 2](../../../backend/crates/fiscal/CLAUDE.md#pending-do-not-implement-until-defined).

## Problem

At a cerealista the truck leaves with the producer's grain when he asks, whether or not his balance in the system covers it: he will deliver more next week or next harvest, a ticket is still awaiting links, or the office trusts him. Until now the system refused the outbound ticket (`Rejected`, `insufficient_stock`) and the office had to register a sale of the difference to the producer (lousa + R$ 10,00 per saca) before reposting. The stock disagreed with what physically left, the scale clerk saw errors for a normal operation, and the office forced a sale the producer did not agree to. A producer "devendo grão" is normal: his next deliveries settle it.

Inputs and other items (diesel, parts, fertilizer, seeds...) are the company's own stock valued at average cost; taking out more than there is would make the count and the average cost meaningless. They stay never negative.

Who has the problem: the scale operator, the office clerk, the owner.

## Decisions

| # | Decision | Rejected | Where |
|---|---|---|---|
| N1 | Grain = the existing category `Grain`; `Seed` and every other category are items, never negative | Grain + Seed; a per-product flag | inventory, Stock and owners |
| N2 | Any owner's grain balance may go negative, the company's own included | partners only | inventory, Stock and owners |
| N3 | Every grain movement may take a balance negative except a purchase; manual movements ask for confirmation on screen | outbound tickets only; tickets and manual exits only | inventory, Stock and owners |
| N4 | An outbound ticket no harvest covers takes the whole quantity from the most recent harvest of the crop started on or before its date, or sem safra when there is none; one line | split across harvests; always sem safra | inventory, Harvests |
| N5 | A purchase may not exceed the producer's balance (as before) | allowing it | inventory, Purchases; finance, Stock and pricing |
| N6 | Grain reversals that would go negative are written | refusing them | inventory, Reversing a movement, Tickets |
| N7 | "Producer buys the difference" is no longer required; the `Sale` transfer to a producer (lousa + `withdrawal_markup_per_sack`) stays as an optional tool | an automatic sale; removing the flow | weighing, Stock; finance |
| N8 | Drying and cleaning fee on the whole withdrawn quantity, as built | fee on the covered part only; no second charge on later deliveries | finance, Withdrawal; follow-up in finance Pending 2 |
| N9 | No block; warnings only: confirmation on manual movements, a note on the ticket, a "Saldos negativos" filter | per-producer limit; notification; company-total check (later, if needed) | inventory, StockBalance `list`; frontend |
| N10 | Dashboard #27: net sums plus "Produtores devendo" | net sums only | inventory, StockBalance `summary`; [home-dashboard AC-19](home-dashboard.md) |
| N11 | Tickets already `Rejected` with `insufficient_stock` stay; the user reposts them | automatic repost | weighing, Stock |
| N12 | Purging a partner with a negative balance is blocked: "O parceiro ainda tem saldo em estoque, positivo ou negativo." | text unchanged; allowing it | party, Partner purge; inventory `owner_has_stock` |
| N13 | Only the balance constraint is widened; no row changed or deleted; no narrowing approval needed | | inventory, Tables |
| N14 | To the accountant, with T1 and T8: does the excess of a withdrawal over the deposit need a note? | | fiscal, Pending 2 |

## User stories

- **US-1** As a scale operator, I want an outbound grain ticket to be posted even when the producer's balance doesn't cover it, so that the stock records the truck that really left and I don't deal with a refusal for a normal operation.
- **US-2** As an office clerk, I want to see which producers owe grain (negative balances) and how much, per product and harvest, so that I settle it with their next deliveries or agree another way with them.
- **US-3** As an owner, I want stock of inputs and items never to go negative, so that their count and average cost stay right.
- **US-4** As an owner, I want the dashboard and the stock lists to show negative grain balances clearly, so that grain owed doesn't hide inside a total.
- **US-5** As an office clerk, I want to be warned when a manual grain movement will leave a balance negative, so that I don't do it by mistake.
- **US-6** As an owner, I want nothing that exists in production to be lost or changed by this release.

## Acceptance criteria

### The rule (US-1, US-3), [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners)

- **AC-1** Given a product of category `Grain`, when an exit, loss, adjustment decrease, transfer (any purpose, or between companies), or reversal takes more than its owner's balance, then the movement is written and the balance becomes negative (N1, N3, N6).
- **AC-2** Given a product of any other category, `Seed` included, when a movement would make a balance negative, then 422 `insufficient_stock` "Saldo insuficiente." and nothing is written.
- **AC-3** Given the company's own grain stock (`owner_id` empty), then AC-1 applies to it too (N2).
- **AC-4** Given a grain balance of -6.000 kg, when an inbound ticket of 18.000 kg posts to it, then the balance is 12.000 kg.

### Outbound tickets (US-1), [inventory, Harvests](../../../backend/crates/inventory/CLAUDE.md#harvests) and [Tickets](../../../backend/crates/inventory/CLAUDE.md#tickets), [weighing, Stock](../../../backend/crates/weighing/CLAUDE.md#stock)

- **AC-5** Given producer João with 6.000 kg of Soja 2025/26, nothing elsewhere, and Soja 2025/26 the most recent soybean harvest started on or before the ticket's date, when an outbound ticket of 18.000 kg of soybean arrives without a chosen harvest, then `TicketStockPosted` is answered, the ticket is `Posted`, and Soja 2025/26 goes to -12.000 kg in one line (N4).
- **AC-5a** Given no soybean harvest started on or before the ticket's date, then the whole quantity comes out of João's balance sem safra, which goes negative (N4).
- **AC-5b** Given a harvest with enough for the whole quantity, then the exit comes out of it, as before (the most recent such harvest, else sem safra with enough).
- **AC-6** Given an outbound ticket with a harvest chosen by the user in `weighing`, then the exit comes out of that harvest, even if it goes negative.
- **AC-7** Given an outbound ticket of a product outside `Grain` measured in kg, when the owner lacks the quantity, then it is `Rejected` with `insufficient_stock`.
- **AC-8** Given tickets `Rejected` with `insufficient_stock` before the release, then they stay `Rejected`; when a user reposts one, it is checked by the new rule (N11).

### Warnings and display (US-2, US-4, US-5)

- **AC-9** Given a manual grain movement that would leave a balance negative, when the clerk submits it, then the screen first asks for confirmation (proposed text for the designer: "O saldo de {dono} em {produto} / {safra} ficará negativo: {quantidade}. Deseja continuar?") and sends it only after confirmation; the API doesn't refuse it (N3, N9).
- **AC-10** Given a `Posted` outbound ticket whose producer's balance of that product and harvest is negative now, then the ticket detail shows a note (proposed: "O produtor está com saldo negativo neste produto: {quantidade}.") with a link to his balances (N9).
- **AC-11** Given `GET /stock-balances` with default filters, then negative balances are listed (only quantity 0 is hidden), and `negative=true` lists only balances below 0, the "Saldos negativos" filter ([inventory, StockBalance usecases](../../../backend/crates/inventory/CLAUDE.md#stockbalance-1)) (N9).
- **AC-12** Given the stock summary (`SummarizeStockUseCase`), then per grain product the total, own, and partners' figures are net sums, and `partners_owing` is the sum of the partners' balances below 0 (0 when none), shown as "Produtores devendo" on the dashboard ([home-dashboard AC-19](home-dashboard.md)) (N10).

### Purchases, reversals, finance (US-6)

- **AC-13** Given a producer with 100 sacas of a harvest (or a negative balance), when a purchase of 200 sacas of that harvest is registered, then 422 `insufficient_stock`, or, for an event already published, `PurchaseRejected` and the purchase canceled, as before ([finance, Stock and pricing, Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase)); [purchase-to-be-fixed AC-6](purchase-to-be-fixed.md) and [contract-payment-modalities AC-8](contract-payment-modalities.md) don't change (N5).
- **AC-14** Given an inbound grain ticket posted and the producer has since withdrawn the grain, when the ticket is reverted, then `TicketStockReversed` and the balance goes negative; given a purchase transfer whose grain the company already sold, when it is reversed, then the reversal is written and the company's own balance goes negative (N6).
- **AC-15** Given a grain withdrawal beyond the producer's balance, then `finance` creates one `Withdrawal` for the whole quantity with the fee on the whole quantity, and no `Sale` ([finance, Withdrawal](../../../backend/crates/finance/CLAUDE.md#withdrawal)) (N7, N8).
- **AC-16** Given a `Transfer` with purpose `Sale` from the company's own stock to a producer, then it is still a `Sale` to him at the lousa plus `withdrawal_markup_per_sack` (N7).
- **AC-17** Given the release, then no row of `stock_balances`, `movements`, `movement_lines`, tickets, purchases, sales, or withdrawals is changed or deleted; only the balance constraint is widened, for grain only ([inventory, Tables](../../../backend/crates/inventory/CLAUDE.md#tables)) (N13).

### Purge, [party](../../../backend/crates/party/CLAUDE.md) and [inventory, Public queries](../../../backend/crates/inventory/CLAUDE.md#public-queries)

- **AC-18** Given a partner with a negative balance, when the owner purges him, then 422 `partner_has_stock` "O parceiro ainda tem saldo em estoque, positivo ou negativo." (N12).

## Out of scope

- Netting harvests automatically: a user does it with a `Correction` transfer.
- Charging for grain owed (interest, a deadline) beyond the optional `Sale` transfer.
- A limit per producer, notifications, a company-total check (N9, later if needed).
- Negative stock of items.
- The withdrawal NF-e (backlog #19) and the excess note (N14).

## Open questions

1. **N8 follow-up (finance Pending 2):** is the drying and cleaning fee charged when the grain enters or when it leaves? Current behavior (on withdrawal) is kept until decided.
2. **N14 (fiscal Pending 2, for the accountant):** does the excess of a withdrawal over the deposit need a note of its own? Blocks only backlog #19.
3. **Rules review of 2026-11-23 (awaiting decision):** B1.2 (backlog #34) proposes the fee on receipt, which answers item 1 and reopens N8's base; B3.9 (backlog #41) proposes the oldest harvest first, which reopens N4 and Q-N2. Both in [decisoes-para-o-luan](../decisoes-para-o-luan.md); N4, N8, and Q-N2 stand until the user reopens them. N14 is in [perguntas-para-o-contador](../perguntas-para-o-contador.md), 2.5.

## What the frontend design docs need (owner: `ux-ui-designer`)

- `frontend/docs/design/screens/inventory/balances.md`: drop "never negative"; negative quantities with the minus sign and `text-destructive` (as negative money); the "Saldos negativos" filter (`negative=true`); negatives shown under the default filter.
- `frontend/docs/design/screens/weighing/tickets.md`: `insufficient_stock` only for products outside `Grain`; the action "Registrar venda para o produtor" no longer the fix for a grain ticket (the optional sale stays reachable from the movement form); the negative-balance note of AC-10; the dialog that shows the producer's balance on an `insufficient_stock` rejection applies to items only.
- `frontend/docs/design/screens/inventory/movement-form.md` and `movements.md`: the confirmation of AC-9 for grain; `insufficient_stock` kept for items and purchases; on a grain reversal it no longer happens.
- The dashboard card spec: "Produtores devendo" (AC-12).
- `frontend/docs/design/design-system.md`, rule error table: `insufficient_stock` scope; the new `partner_has_stock` text.
- `frontend/docs/design/screens/finance/purchases.md` and `purchase-to-be-fixed.md`: no change (N5).

## Slices

1. **A, backend:** `inventory` (rule, N4 harvest choice, reversals, constraint widening, `negative` filter, `partners_owing`); `party` (text); `weighing` and `finance` need no code change expected beyond tests (a withdrawal above the balance is already one `Withdrawal`). Backend QA, Database Architect review (constraint), Code Reviewer.
2. **B, screens:** after the designer, the screens listed above.
