# Barter: a sale contract paid in inputs

**Status:** ready (slice 1; slice 2 after slice 1) · **Modules:** `finance` (contracts, input purchases, titles and settlements); `inventory` and `fiscal` unchanged · **Company kinds:** `Farm` and `GrainMerchant` · **Backlog:** #60 · Rules: [Contract](../../backend/crates/finance/docs/contracts.md#contract), [Titles](../../backend/crates/finance/docs/stock-and-pricing.md), [Input purchases](../../backend/crates/finance/docs/input-purchases.md), [Settlement](../../backend/crates/finance/docs/titles-and-settlements.md), [company kinds](../../backend/crates/finance/docs/company-kinds.md), [finance, Pending](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined)

## Problem

A farm often gets its inputs (fertilizer, seed, agrochemicals) before planting from the company that will buy its grain, and pays them in sacas at the harvest: the barter (troca). Today a sale contract is paid only in money (a prazo, por fixação, sobre rodas), so the farm records the inputs as a payable, the deliveries as a receivable, and nothing ties them: both look open, and the cash flow shows money that never moves. The user decided (2026-10-26) that a farm has sale contracts only and asked whether a sale contract supports barter; on 2026-10-27, to specify it now.

## Decisions

| Topic | Decision | Who |
|---|---|---|
| Do it | specify barter now | user, 2026-10-27 |
| A farm's contracts | sale only; barter is a sale contract paid in inputs | user, 2026-10-26 |
| Record (Q1 a) | a barter part on the sale contract, linking the input purchases it pays | user, 2026-10-27 |
| Pricing (Q2 a) | `Fixed` only | user, 2026-10-27 |
| Whole or part (Q3 a) | part in troca, the rest in money by the contract's modality | user, 2026-10-27 |
| Paying (Q4 a) | automatic offset of each delivery's receivable against the inputs' payable, no account movement, reversed together | user, 2026-10-27 |
| Who delivers the inputs (Q5 a) | only the contract's buyer | user, 2026-10-27 |
| Short at the closing (Q6 a) | the inputs' payable stays open in money | user, 2026-10-27 |
| Company kinds (Q7 a) | farm and grain merchant | user, 2026-10-27 |
| Changing the barter part (ADR 0003 Q-1 a) | only before the contract's first delivery, like its price | user, 2026-10-27 |
| Barter above the contract (ADR 0003 Q-2 a) | refused: "A troca passa da quantidade do contrato." | user, 2026-10-27 |
| The offset's date (ADR 0003 Q-3 a) | the sale's date | user, 2026-10-27 |
| The contracts list (design Q-A a) | no "Troca" mark on the contracts list in slice 1 | Maestro, 2026-10-27; decided by the user 2026-11-27, Phase 0 review, P-039 |
| Who sees the barter summary | whoever reads a contract (`contract:read`) sees the summary of its input purchases (invoice number, purchase date, total, open amount); the links and other purchase details need `input_purchase:read` | user, 2026-10-27; summary fields and link split: Maestro, 2026-10-27, decided by the user 2026-11-27, Phase 0 review, P-043 |
| Barter above the contract on the screen | a notice on the screen; the API refuses it on save | user, 2026-10-27 |

## How it works

1. The buyer delivers the inputs: the farm records them as today, an input purchase from the buyer (as the supplier), with its payable.
2. The farm registers the sale contract (`Fixed`, the price per saca agreed in the troca) and marks the barter part: the input purchases it pays and the sacas they are worth (their total ÷ the price, e.g. R$ 120.000 ÷ R$ 120,00 = 1.000 sacas).
3. Each sale delivered under the contract makes its receivable as today; while the barter part isn't paid, that receivable is offset (compensação) against the inputs' payable: both are settled with no account movement and marked "Compensado na troca".
4. Sacas beyond the barter part follow the contract's money modality. Sacas short at the closing leave the inputs' payable open, in money.

## User stories

- As a farm's owner, I want to record that my fertilizer is paid in sacas of soja, so that my payables and cash flow don't show money that never moves.
- As a farm's owner, I want each delivery to pay down the inputs by itself, so that I see how many sacas I still owe the buyer.
- As a farm's owner, I want a contract half in troca and half in money, so that the extra sacas are received as usual.

## Acceptance criteria

Rules: [Barter](../../backend/crates/finance/docs/contracts.md#barter).

Example: the buyer Agro Insumos delivers fertilizer of R$ 120.000 (input purchase on 10/09/2025, payable due 30/04/2026); the farm signs a sale contract of 1.500 sacas of soja "Soja 2025/26", `Fixed` at R$ 120,00, 1.000 sacas in troca for that input purchase and 500 sacas a prazo 30 days.

- **AC-1** Given the input purchase above, when the farm registers the contract with the barter part linked to it, then the contract shows "Troca: 1.000 sacas (R$ 120.000,00)" and "Em dinheiro: 500 sacas"; the barter's sacas are the purchases' total ÷ the price, to 2 places.
- **AC-2** Given a barter part on a `ToBeFixed` contract, then 422 on `pricing` ("A troca precisa de preço fixo no contrato.").
- **AC-3** Given an input purchase from another supplier than the contract's buyer, then 422 on the barter part ("A troca só paga insumos comprados do próprio comprador do contrato."); one already linked to another contract, the same.
- **AC-4** Given a sale of 600 sacas delivered under the contract, then its receivable of R$ 72.000 is settled against the inputs' payable, both marked "Compensado na troca", no account balance changes, and the payable has R$ 48.000 left; the contract shows "Troca: faltam 400 sacas".
- **AC-5** Given the next sale of 700 sacas, then 400 sacas (R$ 48.000) are offset and settle the payable, and the other 300 sacas (R$ 36.000) make a receivable a prazo 30 days, as any `Term` sale.
- **AC-6** Given an offset, when the sale is cancelled or its settlement reversed (estorno), then both sides of the offset are reversed together and the payable is open again by that amount.
- **AC-7** Given the contract closed with 200 sacas of the troca not delivered, then the payable keeps R$ 24.000 open, due in money on its own date, and the contract shows "Troca não quitada: 200 sacas".
- **AC-8** Given the cash flow and the categories report, then the offsets move no account: the inputs stay an expense of their category and the grain a sale, each on its own date.
- **AC-9** Given the farm's harvest position, then the barter contract counts its whole quantity in "Vendido em contrato" (1.500 sacas).
- **AC-10** Given a grain merchant, then the same barter works on its sale contracts.
- **AC-11** Given a member without `contract:update`, or the input purchases of another company, then 403 or 404 as today; the barter changes nothing in `inventory` (inputs enter by the input purchase, grain leaves by the ticket) nor in `fiscal`.
- **AC-12** Given the release, then no contract, title, or settlement stored changes; the barter is new, additive storage.
- **AC-13** Given a member with `contract:read` but without `input_purchase:read`, when they open a contract with a barter part, then they see the barter summary of its input purchases (invoice number, purchase date, total, and open amount) and not the purchases' links or other details; given a member with `input_purchase:read` too, then the links and details show. Without `contract:read` the contract, and its barter, answer 403 as today.
- **AC-14** Given a barter part with more sacas than the contract's quantity, when the farm types it, then the screen shows a notice "A troca passa da quantidade do contrato."; when it saves, the API refuses it with 422 on `barter` and the same text.

## Out of scope

- A triangular troca (inputs from a revenda, grain to a trading): later.
- Interest or charges on the inputs until the harvest.
- The notas fiscais of the troca (the inputs' and the grain's notes stay as today in `fiscal`).
- Inputs priced in sacas by the supplier with no money value.

## Open questions

None (Q1 to Q7 decided 2026-10-27, all option (a)).

## Notes for the team

- Slice 1 = the barter part and the offset (AC-1 to AC-6, AC-8 to AC-12); slice 2 = the closing's shortfall (AC-7).
- The offset touches titles and settlements, the most audited part of `finance`; the Software Architect should weigh in on how an offset is a settlement of two titles at once.
