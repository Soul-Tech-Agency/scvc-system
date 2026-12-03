# Firewood (Lenha) bought by the m³ or by the tonne, with no stock product

**Status:** rules confirmed (user, 2026-10-30, option C); all questions answered; slices 1 and 2 ready, slice 3 ready after slice 1 and #40 slice 2 · **Backlog:** #49 closed (see Notes) · **Modules affected (to confirm):** `procurement`, `finance`, `weighing` (scale alias mark), `inventory` (retire one product) · **Decisions:** [decisions.md](../../delivery/decisions.md), entries of 2026-10-30 on firewood

## Problem

The user: "existe o produto 'Lenha' que não é medido por KG e sim por Metro"; later: the metro is the metro cúbico (m³) and Lenha may also be bought by the tonne. The stock can't hold it in these units, and the user does not want it in the stock anyway: its use can't be measured. The purpose is to know the firewood spent per saca. The drying feature that gives firewood its use (#38) is kept: its removal ([ADR 0007](../../adr/0007-remove-the-drying-module.md)) was REVOKED by the user on 2026-11-26 (R6 of the directive; confirmed 2026-11-27, Phase 0 review, P-109 to P-111). The rule here stands on its own either way.

## Decisions (all confirmed by the user, 2026-10-30)

| Topic | Decision |
|---|---|
| Units | m³ (metro cúbico) or tonne; never the metro estéreo (`st`) |
| Bought only | Lenha is only bought, never sold |
| No stock | no stock control and **no stock product** (option C): the use can't be measured; leftover firewood is not tracked. #49 is out. Rejected: a tonne catalog product (B), changing the unit in place (A) |
| The purchase | a purchase request **without `product_id`**, quantity in `m³` or `Tonelada` |
| The expense | a payable with category "Lenha": when a purchase request exists, the payable form opens **pre-filled from it** (option b1) and the quantity, unit and unit price stay in `procurement` and show with the payable; a **manual payable** without a request stays possible. Ships after #40 slice 2 (payable ↔ purchase request link, not built). Rejected: manual only; volume columns on the finance titles |
| What stays measurable | spend in R$, spend per saca, volume bought |
| Q-5 | a firewood payable that comes from a purchase request shows quantity and unit price in the purchase's unit (kept in `procurement`, see above); a payable entered by hand stays by value only |
| Q-7 | the buyer picks m³ or tonne on each purchase; not fixed per supplier |
| Q-8 | a read-only report of the R$ of Lenha per saca received; m³ and tonnes shown apart, never added |
| Q-10 | the report's period uses the payable's issue date |
| The scale | a Lenha load sometimes passes over the scale. The scale's Lenha product code gets the alias mark "não vai ao estoque" (`no_stock`, weighing) |
| Marking | marking sweeps the alias's AwaitingLinks tickets to Skipped (no more alerts); Posted tickets stay; unmarking leaves Skipped tickets as they are |
| Weighed tonnes | the purchase request pre-fills tonnes from the ticket (net kg ÷ 1000); no ticket link is stored. Rejected: keeping a link |
| The product in production | the Lenha product the user created in production (nothing associated) is retired with the existing `remove` (soft delete), authorized by the user, **after a read-only query shows zero references** (the DBA runs it once); no purge |
| Loads | the spreadsheet notes loads of 34, 30, 40 and 35 m³ (fact) |

## Rules

- **AC-1** Given a purchase request for Lenha with no product, when the buyer fills the item, then the unit list is the usual one, **not filtered**, and the request is accepted without `product_id`. The list has `m³` ("Metro cúbico") and `Tonelada` (see [purchase-requests-and-quotes AC-4](purchase-requests-and-quotes.md)); the metro estéreo does not exist in it; the label "Metro" becomes "Metro linear" (same unit, label only) so it is not taken for the firewood's measure.
- **AC-2** The buyer chooses m³ or tonne on each purchase; a load is never converted between the two; quotes of one request compare only in the same unit.
- **AC-3** No stock: no stock product, balance, entry or exit exists for Lenha. The existing Lenha product in production is retired by `remove` only when the read-only query shows zero references; if it shows any, nothing is removed and the PO is told.
- **AC-4** Given a Lenha purchase request, when the user opens the payable form from it, then the form comes pre-filled with the category "Lenha" and the value, and the payable shows the quantity, unit (m³ or tonne) and unit price, which stay stored in `procurement`; given a payable entered by hand without a request, then it shows the value only and the category stays "Lenha" when chosen. Depends on #40 slice 2.
- **AC-9** Given the report "Lenha por saca", then for a period it shows the R$ of payables with category "Lenha" by their **issue date**, the sacas received in the same period (weighed inbound tickets, Lenha's own excluded), and R$ per saca; the volume bought is shown in m³ and in tonnes **apart, never added or converted**; a period with no sacas shows no per-saca figure (not a division by zero); it only reads, and answers 404 across companies.
- **AC-5** Given the scale's Lenha product code marked "não vai ao estoque", then its tickets are Skipped, raise no alert, stay out of the sacas totals, and keep their net weight.
- **AC-6** Given marking the alias, then its AwaitingLinks tickets go to Skipped; Posted tickets stay. Given unmarking, then Skipped tickets stay as they are.
- **AC-7** Given a Lenha purchase request started from a weighed ticket, then tonnes are pre-filled with the ticket's net kg ÷ 1000, editable, with no link kept between the request and the ticket. Hand entry stays possible.
- **AC-8** Company isolation: the purchases, payables, tickets, alias marks and the retire act only inside the owning company; another company gets 404.

## Slices and order for engineering

- **Slice 1 (ready now): purchase without a stock product.** AC-1, AC-2, AC-8. The Architect confirms `procurement` already accepts the item without `product_id`; the work is the m³/Tonelada choice per purchase.
- **Slice 2 (ready now, in parallel with slice 1): the scale mark and the retire.** AC-3, AC-5, AC-6, AC-8. Runs in `weighing`, independent of slice 1; the DBA's read-only query comes first, then the retire.
- **Slice 3 (ready, waits for #40 slice 2): the payable pre-filled from the request,** AC-4.
- **Slice 4 (ready, after slice 1; the pre-fill from the ticket needs slice 2): the weighed tonnes pre-fill (AC-7) and the report "Lenha por saca" (AC-9).** The report reads payables by category, so it works with manual payables before slice 3; its volume figures fill as slice 3 ships.
- **Order:** slices 1 and 2 together now; slice 4 after them; slice 3 when #40 slice 2 is built.

## Open questions

None for the user. Answered 2026-10-30: Q-1 to Q-10 (see Decisions).

## Items for the Architects

- **Resolved by option C:** representing m³ and tonne in the stock (no stock product). **Dropped** along with the earlier A/B options for the kg products.
- **Confirmed by the Software Architect:** `procurement` already accepts an item without `product_id`; the payable pre-fill (b1) depends on #40 slice 2, not built.
- **Already in the Architect's report** `inbox/reports/prancheta-firewood.md`: the alias mark `no_stock`, the sweep, the ticket-to-request pre-fill without a link.
- **DBA:** the read-only query (counts only) on production before the retire.

## Notes for the team

- **#49 closed.** Its premise (firewood in stock) is gone; the backlog row points here.
- Not canonical yet: module documentation in `procurement`, `weighing` and `finance` changes only when the slices are implemented.
