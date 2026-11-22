# Negative grain balance

**Status:** specified (direction decided 2026-11-22; blocked by N1–N14) · **Modules:** `inventory` (the rule), `weighing` (outbound tickets), `finance` (withdrawals, sales to producers, purchases), `party` (partner purge check, read only), `data_export` (no change expected), frontend design (balances, tickets, movements, dashboard) · **Company kinds:** `Farm`, `GrainMerchant`

Decision: [delivery decisions, 2026-11-22 "Negative stock: grain owners may go negative, item stock may not"](../../delivery/decisions.md). It reverses the entry "Producer negative balance: keep the current rule..." of the same day (block I), and returns to the user's earlier remark in U4 ("a withdrawal above the balance stays allowed with a warning; a producer's negative balance is normal").

Rules today: [inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners), [Harvests](../../../backend/crates/inventory/CLAUDE.md#harvests), [Average cost](../../../backend/crates/inventory/CLAUDE.md#average-cost), [Purchases](../../../backend/crates/inventory/CLAUDE.md#purchases), [Reversing a movement](../../../backend/crates/inventory/CLAUDE.md#reversing-a-movement), [Tickets](../../../backend/crates/inventory/CLAUDE.md#tickets), [StockBalance usecases](../../../backend/crates/inventory/CLAUDE.md#stockbalance-1), [Concurrency](../../../backend/crates/inventory/CLAUDE.md#concurrency), [Tables](../../../backend/crates/inventory/CLAUDE.md#tables); [weighing, Stock](../../../backend/crates/weighing/CLAUDE.md#stock); [finance, The stock and the money](../../../backend/crates/finance/CLAUDE.md#the-stock-and-the-money), [Purchase](../../../backend/crates/finance/CLAUDE.md#purchase), [Withdrawal](../../../backend/crates/finance/CLAUDE.md#withdrawal), [Stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md).

The module docs are **not changed yet**: the rules below marked (Nx) wait for the user's answer. Until then, the current rule (never negative) stays in force and nothing here is implemented.

## Problem

At a cerealista the truck leaves with the producer's grain when the producer asks, whether or not his balance in the system covers it: the producer will deliver more next week or next harvest, a ticket is still awaiting links, or the office simply trusts him. Today the system refuses the outbound ticket (`Rejected`, `insufficient_stock`) and asks the office to register a sale of the difference to the producer (lousa + R$ 10,00 per saca) before reposting. So the stock screen disagrees with what physically left the warehouse until someone acts, the scale clerk sees errors for a normal operation, and the office is forced into a sale the producer did not agree to. A producer "devendo grão" is normal: it is settled by his next deliveries.

Inputs and other items (diesel, parts, fertilizer, seeds...) are different: they are the company's own stock, valued at average cost, and taking out more than there is would mean a wrong count and an average cost with no meaning. They stay never negative.

Who has the problem: the scale operator (outbound tickets refused), the office clerk (forced sales, reposting), the owner (stock that doesn't match the warehouse, producers owing grain invisible).

## What changes per module (proposal; each item points to its question)

| Module | Today | After (proposed) | Questions |
|---|---|---|---|
| `inventory`, Stock and owners | a balance is never negative; a movement that would make it negative is rejected | a balance of a grain product may be negative for its owner; a balance of any other product never | N1, N2, N3 |
| `inventory`, Harvests | an outbound ticket comes out of the most recent harvest with enough, else sem safra with enough, else `insufficient_stock` | for grain, when none has enough, a harvest is chosen by the rule of N4 and goes negative | N4 |
| `inventory`, Purchases | `PurchaseRejected` `insufficient_stock` when the producer lacks the quantity | unchanged, or allowed (N5) | N5 |
| `inventory`, Reversing a movement / Tickets | a reversal that would make a balance negative is `insufficient_stock` | for grain, by N6 | N6 |
| `inventory`, Average cost | a negative line takes `round(value × q / quantity)`; value never negative; zero quantity resets value | unchanged: grain has no value (always 0), items never go negative, so no average cost at or below zero exists | N1 (only if seeds counted as grain) |
| `inventory`, StockBalance `list` | hides quantity 0 by default (board question 21); quantity ≥ 0 | negatives always shown (they are not zero); a filter for negative balances | N9 |
| `inventory`, StockBalance `summary` (#27) | totals per grain product: total, own, partners' | net totals, plus whatever N10 decides | N10 |
| `inventory`, Concurrency and Tables | decrease guarded by `quantity >= $q`; `CHECK (quantity >= 0)` on `stock_balances` | guard kept for items (and for grain movements N3 keeps blocked); the `CHECK` widened so grain rows may be negative. Widening a constraint drops or rewrites no data (not a narrowing); how to express it (the balance row has no category today) is for the Software Architect / Database Architect | N13 |
| `inventory`, `owner_has_stock` (party purge, board question 25) | blocks a partner purge while any balance is other than 0 | a negative balance blocks too (already "other than 0"); text by N12 | N12 |
| `weighing`, Stock | an outbound ticket beyond the balance is `Rejected` `insufficient_stock`; the producer buys the difference, then the ticket is reposted | for grain, the ticket is `Posted` and the balance goes negative; the "buys the difference" paragraph replaced by N7; `insufficient_stock` stays possible for a non-grain product weighed in kg | N7, N8, N11 |
| `finance`, The stock and the money / Stock and pricing | "he can sell or withdraw up to what he has"; the `Sale` transfer to a producer "the grain he buys to withdraw more than he has" | a withdrawal may exceed the balance; the `Sale` transfer to a producer stays available as an optional tool, by N7; the withdrawal's fee by N8 | N7, N8 |
| `finance`, Purchase | canceled when the producer lacks the grain (`insufficient_stock`, text approved in U4) | unchanged, unless N5 changes it | N5 |
| `fiscal` | no withdrawal note yet (backlog #19) | the part of a withdrawal above what the producer deposited is not a return of stored grain in tax terms: question for the accountant before #19 | N14 |
| `data_export` | `saldos.csv` with quantity, value, average cost | negative quantities exported as they are; no format change | — |
| frontend design | `balances.md` says "never negative"; `tickets.md` maps `insufficient_stock` to "Registrar venda para o produtor"; `movement-form.md` and `movements.md` show `insufficient_stock` | the designer revises these screens once N1–N12 are answered (negative quantities in `text-destructive` with the minus sign, as money in the design system; the warnings of AC-9 to AC-11) | N9, N11 |

## User stories

- **US-1** As a scale operator, I want an outbound grain ticket to be posted even when the producer's balance doesn't cover it, so that the stock records the truck that really left and I don't deal with a refusal for a normal operation.
- **US-2** As an office clerk, I want to see which producers owe grain (negative balances) and how much, per product and harvest, so that I settle it with their next deliveries or agree another way with them.
- **US-3** As an owner, I want stock of inputs and items (diesel, parts, fertilizer...) never to go negative, so that their count and average cost stay right.
- **US-4** As an owner, I want the dashboard and the stock lists to show negative grain balances clearly, so that grain owed to or by producers doesn't hide inside a total.
- **US-5** As an office clerk, I want to be warned when a manual grain movement will leave a balance negative, so that I don't do it by mistake.
- **US-6** As an owner, I want nothing that exists in production to be lost or changed by this release, so that past tickets, purchases, sales, and withdrawals keep meaning what they meant.

## Acceptance criteria

Each points to the module section that will hold its rule (written after the answers). Texts in pt-BR are proposals for the designer and the user.

### Classification and the rule (US-1, US-3), `inventory` Stock and owners

- **AC-1** Given a product of category `Grain` (N1), when a movement allowed by N3 takes more than its owner's balance, then the movement is written and the balance becomes negative ([inventory, Stock and owners](../../../backend/crates/inventory/CLAUDE.md#stock-and-owners)).
- **AC-2** Given a product of any other category (N1), when any movement would make a balance negative, then it is refused with 422 `insufficient_stock` "Saldo insuficiente." and nothing is written, as today ([inventory, Rule error texts](../../../backend/crates/inventory/CLAUDE.md#rule-error-texts)).
- **AC-3** Given a grain balance of the company's own stock (`owner_id` `None`), then it may go negative only if N2 allows it; otherwise AC-2 applies to it.
- **AC-4** Given a grain balance already negative, when an entry or a positive transfer line arrives, then it adds to the balance as usual (e.g., -6.000 kg plus a ticket of 18.000 kg gives 12.000 kg).

### Outbound tickets (US-1), `inventory` Harvests and Tickets, `weighing` Stock

- **AC-5** Given producer João with 6.000 kg of Soja 2025/26 and nothing elsewhere, when an outbound ticket of 18.000 kg of soybean (a `Grain` product) arrives without a chosen harvest, then `TicketStockPosted` is answered, the ticket becomes `Posted`, and the harvest chosen by N4 holds the exit (with N4 (a): Soja 2025/26 goes to -12.000 kg) ([inventory, Harvests](../../../backend/crates/inventory/CLAUDE.md#harvests)).
- **AC-6** Given an outbound ticket with a harvest chosen by the user in `weighing`, then the exit comes out of that harvest, even if it goes negative.
- **AC-7** Given an outbound ticket of a product outside `Grain` measured in kg, when the owner lacks the quantity, then it is `Rejected` with `insufficient_stock`, as today.
- **AC-8** Given tickets `Rejected` with `insufficient_stock` before this release, then they stay `Rejected` (no automatic repost, N11); when a user reposts one, it is checked by the new rule.

### Warnings and display (US-2, US-4, US-5)

- **AC-9** Given a manual grain movement (exit, loss, adjustment decrease, or transfer, as allowed by N3) that would leave a balance negative, when the clerk submits it, then the screen first warns "O saldo de {dono} em {produto} / {safra} ficará negativo: {quantidade}. Deseja continuar?" and writes only after confirmation (N9; the API itself doesn't refuse it).
- **AC-10** Given a `Posted` outbound ticket whose producer's balance of that product and harvest is negative now, then the ticket detail shows "O produtor está com saldo negativo neste produto: {quantidade}." with a link to his balances (N9).
- **AC-11** Given `GET /stock-balances` with default filters, then negative balances are listed (only quantity 0 is hidden, board question 21), negative quantities shown with the minus sign in `text-destructive`; a filter `negative=true` (name to confirm by the Architect) lists only negative balances (N9).
- **AC-12** Given the home dashboard's stock source (#27), then the totals are net sums of the balances (a negative partner balance lowers "De terceiros"), plus what N10 decides ([home-dashboard, AC-19](home-dashboard.md)).

### Purchases, reversals, finance (US-6)

- **AC-13** Given a producer with 100 sacas of a harvest, when a purchase of 200 sacas of that harvest is registered, then 422 `insufficient_stock` (and, for an event already published, `PurchaseRejected`), as today, unless N5 decides otherwise ([finance, Stock and pricing, Registering a purchase](../../../backend/crates/finance/docs/stock-and-pricing.md#registering-a-purchase); [purchase-to-be-fixed AC-6](purchase-to-be-fixed.md), [contract-payment-modalities AC-8](contract-payment-modalities.md) unchanged).
- **AC-14** Given an inbound grain ticket already posted and the producer has since withdrawn the grain, when the ticket is reverted, then the result follows N6 (with N6 (a): `TicketStockReversed`, the balance goes negative).
- **AC-15** Given a grain withdrawal (an `Exit` on a producer's balance) beyond his balance, then `finance` creates one `Withdrawal` for the whole quantity, with its fee as N8 decides; no `Sale` is created automatically (N7) ([finance, Withdrawal](../../../backend/crates/finance/CLAUDE.md#withdrawal)).
- **AC-16** Given a `Transfer` with purpose `Sale` from the company's own stock to a producer, then it is still a `Sale` to that producer at the lousa plus `withdrawal_markup_per_sack`, as today (N7 (a) or (b)).
- **AC-17** Given the release, then no row of `stock_balances`, `movements`, `movement_lines`, tickets, purchases, sales, or withdrawals is changed or deleted; only the balance constraint is widened (US-6; [backend, Changing what is already in production](../../../backend/CLAUDE.md)).

### Purge (N12), `party` and `inventory` public queries

- **AC-18** Given a partner with a negative balance, when the owner purges him, then it is refused as for a positive balance ([inventory, Public queries](../../../backend/crates/inventory/CLAUDE.md#public-queries) `owner_has_stock`), with the text decided in N12.

## Out of scope

- Automatic settlement of a negative balance by the next delivery across harvests (netting harvests): done by hand with a `Correction` transfer unless N4 decides otherwise.
- Charging money for grain owed (interest, a deadline, a lousa-based invoice) beyond the existing optional `Sale` transfer.
- Negative stock of items in any form.
- The withdrawal NF-e (backlog #19) and its handling of the excess (N14).
- The position per harvest (backlog #21).

## Open questions

Numbered for the user. Each has the options, the trade-offs, and a recommendation.

**N1. What counts as "grain"?**
- (a) The existing category `Grain` (`ProductCategory::Grain(Crop)`), already in the products and in `MovementRegistered.category`. No new field; seeds (`Seed`, also per crop) are items.
- (b) `Grain` and `Seed`. Seeds have average cost; a negative seed balance would need a rule for value at or below zero.
- (c) A new per-product flag "permite saldo negativo". Flexible, but a new field, a migration, and a choice on every product.
- **Recommended: (a).** It matches the decision's words, needs no new data, and grain has no value in `inventory`, so the average cost question never arises.

**N2. May the company's own grain stock (`owner_id` empty) go negative too, or only partners'?**
- (a) Any owner, including the company. Literal reading of the decision; covers a cerealista that ships producers' grain under its own sales before buying it (giro de estoque).
- (b) Partners only; the company's own grain stays never negative. Keeps "the company sells only what it bought" but refuses sales that physically happened.
- **Recommended: (a)**, with the same warnings, since an outbound ticket of a sale records a truck that already left.

**N3. Which grain movements may take a balance negative?**
- (a) Every grain movement except purchases (N5): outbound tickets, manual exits, losses, adjustment decreases, transfers (correction, sale, between companies), reversals (N6).
- (b) Only outbound tickets and their reversals (physical facts from the scale); manual movements keep refusing.
- (c) Outbound tickets and manual exits; losses, adjustments, and transfers keep refusing.
- **Recommended: (a).** One simple rule ("grain can go negative"), with the screen warning of AC-9 for manual ones. (b) is safer against typing mistakes but makes the office unable to record a withdrawal without a ticket.

**N4. Which harvest goes negative on an outbound ticket when no harvest covers it?**
- (a) The most recent harvest of the crop that started on or before the ticket's date (the first one the current rule tries), the whole quantity; sem safra if there is no such harvest. The ticket stays one line.
- (b) Take what exists from the harvests with balance first (oldest or newest), and only the rest negative. Fewer negatives, but one ticket becomes several lines, which changes the movement model and `finance`'s withdrawal (one per movement).
- (c) Always sem safra.
- **Recommended: (a);** the user can still choose the harvest in `weighing`, and a `Correction` transfer nets harvests afterwards.

**N5. May a purchase (the company buying a producer's grain) exceed his balance?**
- (a) No, as today: `insufficient_stock`, the purchase canceled (U4 texts kept). The user's own remark in U4 limited the cancellation to purchases.
- (b) Yes: buying grain not yet delivered. That is a purchase contract, which already exists (#10, #29).
- **Recommended: (a).**

**N6. Reversals that would take a grain balance negative (reverting an inbound ticket after the producer withdrew; reversing a purchase after the company sold the grain)?**
- (a) Allowed, like any grain movement (consistent with N3 (a)).
- (b) Still refused with `insufficient_stock`, so the user corrects in order.
- **Recommended: (a);** a refused reversal leaves a wrong ticket in the stock, which is worse than a visible negative.

**N7. What happens to the "producer buys the difference" flow?**
- (a) It stops being required; the `Sale` transfer to a producer (lousa + `withdrawal_markup_per_sack`, R$ 10,00 per saca by default) stays as an optional tool when the producer agrees to buy instead of owing grain. The weighing paragraph and the ticket screen's "Registrar venda para o produtor" action are rewritten.
- (b) The system creates that sale automatically for the part above the balance. Not what the decision says (the balance goes negative), and it decides a price for the producer.
- (c) Remove the `Sale`-to-producer flow and `withdrawal_markup_per_sack`. Narrows existing data and behavior (existing sales and the setting stay in the database anyway).
- **Recommended: (a).**

**N8. The drying and cleaning fee on a withdrawal beyond the balance?**
- (a) On the whole withdrawn quantity, as today; the clerk may still change `fee_per_sack` while the receivable has no settlement.
- (b) Only on the part covered by the balance; the excess pays nothing until delivered.
- (c) On the whole, and the next deliveries that cover the debt are not charged again. Needs tracking which grain was charged.
- **Recommended: (a);** no change to `finance` and the existing manual adjustment covers exceptions. Confirm with the business practice: is the fee charged when grain enters or when it leaves?

**N9. Limits and alerts?**
- (a) No block; warnings only: the confirmation on manual movements (AC-9), the note on the ticket (AC-10), and a "Saldos negativos" filter on the balances list (AC-11).
- (b) (a) plus a limit per producer (e.g., at most X sacas negative), refusing beyond it. Needs a new partner setting; a ticket refused by a limit brings back today's problem.
- (c) (a) plus a notification (e-mail/WhatsApp) to the owners when a balance turns negative.
- (d) (a) plus a physical check: the company's total of a product (all owners) can't go below zero.
- **Recommended: (a);** (c) and (d) can come later as their own slices once the user sees how often it happens.

**N10. The dashboard (#27) and summary totals?**
- (a) Net sums only (a negative partner lowers "De terceiros").
- (b) Net sums plus a separate figure "Produtores devendo" (the sum of negative partner balances, per product), in the summary read and as a dashboard metric.
- **Recommended: (b);** a net total hides grain owed, and the figure is one more sum in a read that already exists.

**N11. Tickets `Rejected` with `insufficient_stock` already in production?**
- (a) Stay `Rejected`; the user reposts them when he wants (they already show under "Precisam de atenção").
- (b) Reposted automatically once by the release.
- **Recommended: (a);** some may have been settled another way (a sale registered, a correction), and an automatic repost could double them.

**N12. Partner purge while a balance is negative?**
- (a) Blocked, as for a positive balance (already "other than 0"); text "O parceiro ainda tem saldo em estoque, positivo ou negativo." replacing "O parceiro ainda tem saldo em estoque." (approved in block I).
- (b) Blocked, text unchanged.
- (c) Allowed for negative balances (the company writes off the grain debt). The purged partner's negative balance would stay with no owner.
- **Recommended: (a).**

**N13. Production data.** The release changes no existing row; it widens the balance constraint so grain balances may be negative (rows already there satisfy both the old and the new rule). Confirm that this widening needs no further approval, or that you want it stated in the agents' tasks anyway. **Recommended:** state it in the task as information; no data is dropped or narrowed.

**N14. Fiscal (for the accountant, with T1/T8).** When a producer withdraws more than he deposited, the excess is not a "retorno de mercadoria depositada" in tax terms; the old flow made it a sale with a note. Does the excess need a note (sale, or "remessa" to be returned later) at withdrawal time? It doesn't block the stock change, but it blocks the withdrawal note (backlog #19). **Recommended:** keep it with the accountant's questions and record it in fiscal Pending when #19 is specified.

## Contradictions found

- `docs/delivery/decisions.md` block I ("Producer negative balance: keep the current rule") versus the 2026-11-22 correction: resolved by the user in favor of the correction; the module docs still state the old rule until N1–N14 are answered (inventory line "never negative", weighing Stock last paragraph, finance "he can sell or withdraw up to what he has", Stock and pricing "inventory doesn't let him sell or withdraw more than that").
- Frontend design docs (`frontend/docs/design/screens/inventory/balances.md` "never negative"; `weighing/tickets.md` `insufficient_stock` actions) assume the old rule; for the `ux-ui-designer` after the answers.

## Slices (after the answers)

1. **A — backend rule:** `inventory` (rule, harvest choice, reversals, constraint widening, `list` filter, `summary` figure), `weighing` (doc only, unless N11 (b)), `finance` (doc only, unless N8 (b)/(c)). Backend QA; Database Architect review (constraint); Code Reviewer.
2. **B — screens:** balances, movements, movement form, ticket detail, dashboard card, after the designer.
