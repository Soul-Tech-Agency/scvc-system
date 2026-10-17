# Stock by the final weight

**Status:** ready · **Modules:** `weighing` (the weight a ticket sends to the stock, discount weights with decimals in the import and in corrections, the ticket's `stock_weight_kg`); `inventory`, `finance`, and `fiscal` unchanged (they receive grams as today) · **Company kinds:** `GrainMerchant` (as `weighing`) · **Backlog:** new row; before #32 ([harvest-close](harvest-close.md)); it also makes #31's third-party sacas match the sheet

Rules: [weighing, Stock](../../../backend/crates/weighing/docs/stock.md#stock), [Import](../../../backend/crates/weighing/docs/scales-and-import.md#import), [Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket), [Ticket and Discount](../../../backend/crates/weighing/docs/tickets.md#ticket), [ticket Routes](../../../backend/crates/weighing/docs/tickets.md#routes), [Discount weights in grams](../../../backend/crates/weighing/docs/tickets.md#discount-weights-in-grams), [weighing Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries), [weighing glossary](../../../backend/crates/weighing/CLAUDE.md#glossary).

## Problem

Today the stock takes each ticket's net weight (gross minus tare, the sheet's "líquido sem desconto"), and the ticket screens say "O estoque usa o peso líquido. Os descontos não mudam o estoque." The cerealista credits the producer with the weight after the moisture and impurity discounts, the sheet's "líquido total": ticket 250 is 33.442,5 kg there, not 34.300 kg. So every producer's balance in the system also holds the water and dirt the discounts take out: a purchase from that balance pays for them, the third parties' sacas of the receiving-capacity panel (#31) are higher than the sheet's, and the sobra técnica (#32), defined against the ledger after the discounts, can never appear.

On top of that, discount weights are whole kilograms in the system. The scale (Balanças Jundiaí BJ-850) weighs in steps of 20 kg, so the gross and tare are whole, but a discount is a percentage of the net weight: 2,5% of 34.300 kg is 857,5 kg. Rounded to a whole kilogram, the final weight would be 33.442 or 33.443 kg, not the sheet's 33.442,5 kg.

The user: "Líquido com desconto"; "não quero nenhuma diferença"; "na saída não existe desconto".

## Decisions

| Topic | Decision | Who |
|---|---|---|
| The stock's weight | the final weight: the net weight minus the scale's discounts ("líquido total") | the user |
| Exact | no difference from the sheet: a discount's weight keeps its decimals, up to 3 places (grams), so the final weight is exact to the gram (33.442,5 kg = 33.442.500 g); a weight with more places is refused, never rounded | the user ("não quero nenhuma diferença") |
| Gross and tare | stay whole kilograms: the scale weighs in steps of 20 kg | the user |
| From when | every posting from the release on; postings made before keep the net weight; no data is changed | the user |
| An old ticket reposted | a ticket reverted and reposted after the release posts its final weight, as every new posting | the user (the option chosen: "unless reverted and reposted") |
| Exits | the rule holds in both directions, but an exit has no discounts, so it takes its net weight | the user ("na saída não existe desconto") |
| Discounts move the stock | a ticket's discounts are corrected only while it isn't in the stock, like its weights; a correction takes the same decimals as the import | follows from the rule |
| A final weight of 0 | the ticket doesn't go to the stock ("Fora do estoque"), as a net weight of 0 today | follows from the rule |
| The weight sent | each ticket keeps the weight it sent to the stock (`stock_weight_kg`); empty for those sent before, which took the net weight | proposed: the screens never have to guess which weight an old ticket posted |
| Storage | additive: new columns in grams (`BIGINT`), filled from the whole kilograms in the same migration and checked; the old integer columns become nullable, are no longer written, and are dropped in a later release with the user's approval | follows the production data rules |
| Unchanged | freight per ton keeps the ticket's net weight (the truck's load); the drying cost (#38) keeps reading the tickets' net weight; a pesagem avulsa never goes to the stock | follows |

## User stories

- As an owner of a cerealista, I want each delivery to enter the producer's balance at its weight after the discounts, exactly as in my sheet, so that the system's balances are what we owe him.
- As the scale automation, I want to send each discount's weight with its decimals, so that nothing is rounded on the way.
- As a scale clerk, I want to see on each ticket the weight that went to the stock, so that I know whether it was the final weight or, for an old ticket, the net weight.
- As an owner, I want to bring an old ticket to the final weight by reverting and reposting it, so that I fix the current harvest's balances when I choose.

## Acceptance criteria

- **AC-1** Given ticket 250 of João, inbound, gross 49.300 kg and tare 15.000 kg (net 34.300 kg), with a discount of 2,5% sent as `weight_kg` 857.5, when it goes to the stock, then João's balance grows by 33.442.500 g (33.442,5 kg, 557,38 sc); the ticket answers `discount_weight_kg` `"857.5"`, `final_weight_kg` `"33442.5"`, and `stock_weight_kg` `"33442.5"` ([Stock](../../../backend/crates/weighing/docs/stock.md#stock), [ticket Routes](../../../backend/crates/weighing/docs/tickets.md#routes)).
- **AC-2** Given a discount sent as `"728.875"` (2,125% of 34.300 kg), then it is kept exactly; one sent as `857.55555` or `-1` answers 422 `invalid` on `discounts.0.weight_kg`; a whole number (`857`) is accepted as before ([Import](../../../backend/crates/weighing/docs/scales-and-import.md#import)).
- **AC-3** Given a ticket imported before the release with a whole discount, when the scale resends it unchanged, then the resend is identical (its fingerprint doesn't change) and answers 200 with the ticket; resent with a fraction its first sending didn't have, it answers 409 `ticket_conflict`, and the discount is fixed by a correction ([Ticket](../../../backend/crates/weighing/docs/tickets.md#ticket)).
- **AC-4** Given an inbound ticket posted before the release at its net weight, then its movement and the balance don't change, and its `stock_weight_kg` is `null`; when it is reverted and reposted, the reversal takes out the net weight it put in, and the new entry adds its final weight.
- **AC-5** Given a `TicketStockRequested` already waiting in the outbox at the release, then it posts the quantity it carries.
- **AC-6** Given a posted ticket, when a user corrects its discounts, then 422 `ticket_in_stock` ("Desfaça o lançamento do ticket no estoque antes de corrigir este campo."); once it is reverted, the correction (with decimals, as in the import) is accepted, and `repost` posts the new final weight ([Correcting a ticket](../../../backend/crates/weighing/docs/corrections.md#correcting-a-ticket)).
- **AC-7** Given a ticket `AwaitingLinks` or `Skipped`, when its discounts are corrected, then it goes through the stock check again; with discounts equal to its net weight, it is `Skipped` ("Fora do estoque").
- **AC-8** Given an outbound ticket of 30.000 kg net (exits have no discounts), then the exit is 30.000.000 g.
- **AC-9** Given a pesagem avulsa with discounts, then it never goes to the stock, as today.
- **AC-10** Given a freight per ton on a ticket, then its measure still starts from the ticket's net weight ([finance, Freight](../../../backend/crates/finance/docs/freights.md)).
- **AC-11** Given a producer withdrawing more than his balance, then the ticket is refused with `insufficient_stock` and he buys the difference, as today, against his balance in final weight.
- **AC-12** The data export's `descontos_dos_tickets.csv` and `tickets.csv` carry the weights with their decimals, and `tickets.csv` the weight sent to the stock, empty for tickets sent before ([weighing Public queries](../../../backend/crates/weighing/docs/integration.md#public-queries)).
- **AC-13** The release changes no weight: the new gram columns are filled from the whole kilograms (857 kg is 857.000 g), the migration fails if the row counts or the sums differ, the old columns stay (nullable), and no ticket, movement, or balance changes; `weighing.ticket_stock` gains `stock_weight_grams`, nullable and not filled ([Discount weights in grams](../../../backend/crates/weighing/docs/tickets.md#discount-weights-in-grams), [production data](../../../backend/docs/production-data.md)).
- **AC-14** (screens) The ticket's note becomes "O estoque usa o peso final: o líquido menos os descontos."; weights with a fraction show it ("33.442,5 kg"); the tickets list marks "Final" as the weight the stock uses; a ticket sent before shows "Lançado pelo peso líquido (regra anterior)."; the correction's discount fields take up to 3 decimal places.

## Out of scope

- Reposting the tickets already in the stock in one go: each is reverted and reposted by hand (a batch action can be a later idea).
- Computing discounts in the system: the scale computes them, as today.
- Fractions in the gross and tare weights.

## Notes for the team

- `weighing` only: the import and the correction take discount weights as decimals (number or string, up to 3 places), kept in grams; the responses answer a discount's `weight_kg`, `discount_weight_kg`, `final_weight_kg`, and `stock_weight_kg` as decimal strings without trailing zeros, like `measured_value` (they were integers: the frontend's types change with the regenerated `schema.ts`); the stock receives grams. `inventory`, `finance`, and `fiscal` receive quantities as today.
- The scale automation must send the discount's weight exactly as the scale computed it, with its decimals, instead of rounding it.
- The fingerprint normalizes a discount's weight without trailing zeros and a whole one without a decimal point, so tickets sent before keep theirs.
- The current harvest's balances in production keep the discounts of the tickets posted before; the owner reverts and reposts the ones he wants at the final weight.
- The ticket screens' texts and the correction's discount fields change (`ux-ui-designer`): the ticket, the tickets list, the correction, the pesagem avulsa dialog's preview ("entrada de {peso final}"), and the voice-and-tone line on weights.
