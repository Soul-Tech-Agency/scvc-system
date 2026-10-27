# Barter: a sale contract paid in inputs

**Status:** specified as a proposal; blocked by Q1 to Q7 (no rule decided besides doing it) · **Modules:** `finance` (contracts, input purchases, titles and settlements); `inventory` and `fiscal` unchanged · **Company kinds:** `Farm` and `GrainMerchant` (Q7) · **Backlog:** #60 · Rules: [Contract](../../backend/crates/finance/docs/contracts.md#contract), [Titles](../../backend/crates/finance/docs/stock-and-pricing.md), [Input purchases](../../backend/crates/finance/docs/input-purchases.md), [Settlement](../../backend/crates/finance/docs/titles-and-settlements.md), [company kinds](../../backend/crates/finance/docs/company-kinds.md), [finance, Pending](../../backend/crates/finance/CLAUDE.md#pending-do-not-implement-until-defined)

## Problem

A farm often gets its inputs (fertilizer, seed, agrochemicals) before planting from the company that will buy its grain, and pays them in sacas at the harvest: the barter (troca). Today a sale contract is paid only in money (a prazo, por fixação, sobre rodas), so the farm records the inputs as a payable, the deliveries as a receivable, and nothing ties them: both look open, and the cash flow shows money that never moves. The user decided (2026-10-26) that a farm has sale contracts only and asked whether a sale contract supports barter; on 2026-10-27, to specify it now.

## Decisions

| Topic | Decision | Who |
|---|---|---|
| Do it | specify barter now | user, 2026-10-27 |
| A farm's contracts | sale only; barter is a sale contract paid in inputs | user, 2026-10-26 |
| Everything else | proposal below, pending Q1 to Q7 | — |

## Proposal (how it would work)

1. The buyer delivers the inputs: the farm records them as today, an input purchase from the buyer (as the supplier), with its payable.
2. The farm registers the sale contract (`Fixed`, the price per saca agreed in the troca) and marks the barter part: the input purchases it pays and the sacas they are worth (their total ÷ the price, e.g. R$ 120.000 ÷ R$ 120,00 = 1.000 sacas).
3. Each sale delivered under the contract makes its receivable as today; while the barter part isn't paid, that receivable is offset (compensação) against the inputs' payable: both are settled with no account movement and marked "Compensado na troca".
4. Sacas beyond the barter part follow the contract's money modality. Sacas short at the closing leave the inputs' payable open, in money.

## User stories

- As a farm's owner, I want to record that my fertilizer is paid in sacas of soja, so that my payables and cash flow don't show money that never moves.
- As a farm's owner, I want each delivery to pay down the inputs by itself, so that I see how many sacas I still owe the buyer.
- As a farm's owner, I want a contract half in troca and half in money, so that the extra sacas are received as usual.

## Acceptance criteria (proposed; each follows its question's recommendation)

Example: the buyer Agro Insumos delivers fertilizer of R$ 120.000 (input purchase on 10/09/2025, payable due 30/04/2026); the farm signs a sale contract of 1.500 sacas of soja "Soja 2025/26", `Fixed` at R$ 120,00, 1.000 sacas in troca for that input purchase and 500 sacas a prazo 30 days.

- **AC-1** (Q1, Q2) Given the input purchase above, when the farm registers the contract with the barter part linked to it, then the contract shows "Troca: 1.000 sacas (R$ 120.000,00)" and "Em dinheiro: 500 sacas"; the barter's sacas are the purchases' total ÷ the price, to 2 places.
- **AC-2** (Q2) Given a barter part on a `ToBeFixed` contract, then 422 on `pricing` ("A troca precisa de preço fixo no contrato.").
- **AC-3** (Q5) Given an input purchase from another supplier than the contract's buyer, then 422 on the barter part ("A troca só paga insumos comprados do próprio comprador do contrato."); one already linked to another contract, the same.
- **AC-4** (Q4) Given a sale of 600 sacas delivered under the contract, then its receivable of R$ 72.000 is settled against the inputs' payable, both marked "Compensado na troca", no account balance changes, and the payable has R$ 48.000 left; the contract shows "Troca: faltam 400 sacas".
- **AC-5** (Q3, Q4) Given the next sale of 700 sacas, then 400 sacas (R$ 48.000) are offset and settle the payable, and the other 300 sacas (R$ 36.000) make a receivable a prazo 30 days, as any `Term` sale.
- **AC-6** (Q4) Given an offset, when the sale is cancelled or its settlement reversed (estorno), then both sides of the offset are reversed together and the payable is open again by that amount.
- **AC-7** (Q6) Given the contract closed with 200 sacas of the troca not delivered, then the payable keeps R$ 24.000 open, due in money on its own date, and the contract shows "Troca não quitada: 200 sacas".
- **AC-8** Given the cash flow and the categories report, then the offsets move no account: the inputs stay an expense of their category and the grain a sale, each on its own date.
- **AC-9** Given the farm's harvest position, then the barter contract counts its whole quantity in "Vendido em contrato" (1.500 sacas).
- **AC-10** (Q7) Given a grain merchant, then the same barter works on its sale contracts.
- **AC-11** Given a member without `contract:update`, or the input purchases of another company, then 403 or 404 as today; the barter changes nothing in `inventory` (inputs enter by the input purchase, grain leaves by the ticket) nor in `fiscal`.
- **AC-12** Given the release, then no contract, title, or settlement stored changes; the barter is new, additive storage.

## Out of scope

- A triangular troca (inputs from a revenda, grain to a trading): Q5 (b), later.
- Interest or charges on the inputs until the harvest.
- The notas fiscais of the troca (the inputs' and the grain's notes stay as today in `fiscal`).
- Inputs priced in sacas by the supplier with no money value.

## Open questions

1. **How the barter is recorded.** (a) a barter part on the sale contract, linking the input purchases it pays [recommended: reuses the contract and the input purchase as they are]; (b) a separate "troca" record joining one input purchase and one contract.
2. **Pricing.** (a) `Fixed` only: the troca sets the price per saca when the inputs come [recommended: the sacas owed are known from the start]; (b) `ToBeFixed` too, with the sacas owed known only at each fixation.
3. **Whole or part.** (a) part in troca and the rest in money by the contract's modality [recommended; the backlog says "in whole or in part"]; (b) whole contract only.
4. **Paying the troca.** (a) automatic offset: each delivery's receivable settles the inputs' payable, no account movement, reversed together [recommended]; (b) the user settles both titles by hand with a new "compensação" settlement; (c) no titles for the barter part at all (breaks the inputs' payable, already recorded).
5. **Who delivers the inputs.** (a) only the contract's buyer [recommended for the first slice]; (b) also a third party (triangular troca).
6. **Sacas short at the closing.** (a) the inputs' payable stays open in money [recommended: the debt is the inputs' value]; (b) the short sacas carry into a contract of the next safra.
7. **Company kinds.** (a) both, as sale contracts are [recommended]; (b) farm only.

## Notes for the team

- No slice is ready: every AC depends on a question. After the answers, slice 1 = the barter part and the offset (AC-1 to AC-6, AC-8 to AC-12); slice 2 = the closing's shortfall (AC-7).
- The offset touches titles and settlements, the most audited part of `finance`; the Software Architect should weigh in on how an offset is a settlement of two titles at once.
