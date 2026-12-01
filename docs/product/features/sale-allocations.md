# Sale allocated across several contracts (one ticket, several sale contracts)

**Status:** **ready** for the rules the user decided on 2026-12-01 12:12 ([decisions](../../delivery/decisions.md), entries "sale allocated across several contracts" and "numbering note"); one question still open (the producer-balance delivery, Q-1 below), which doesn't block the slices here · **Backlog:** #121 · **Design:** [ADR 0037](../../adr/0037-sale-allocations.md) (the Software Architect; schema, migration, title and commission origins, API shape, slices) · **Track:** Full (money, titles, commissions, migration) · **Modules:** `finance` (sales, contracts, fixations, titles, commissions, barter offsets, reports, export, audit), `fiscal` (reads the sale and its receivables for the NF-e), `mcp` (assistant preview/apply), frontend (sale screen, contract screen, sales list) · **Company kinds:** both (sale contracts and sales are both kinds', see [company-kinds](../../../backend/crates/finance/docs/company-kinds.md)) · **Input:** the user's request of 2026-12-01 (points 1 to 10).

The rules live in [finance, Allocations](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#allocations-of-a-sale); this spec holds the stories, the acceptance criteria and the cases.

## Problem

A sale (an exit of the company's own stock, usually one outbound ticket) is allocated to **one** sale contract through `sale.contract_id`. Real trucks are split between contracts: ticket 832 carried 78.720,0 kg, 19.819,8 kg for contract 007/2026 and 58.900,2 kg for 008/2026; ticket 876 carried 53.680,0 kg across 008/2026, 009/2026 and 010/2026. Today the clerk must put the whole truck on one contract, so one contract's `delivered` is too high and the others' too low, and every figure built on it (the remainder to deliver, the contracts totals, the harvest position's "a entregar", the receiving capacity, the commission, the receivable's price and due date) is wrong. The grain merchant's commercial and finance staff meet it on every split load.

**Goal:** one sale allocated across several sale contracts by quantity, each contract's figures and money following only its own part.

## Where the sale's contract is read today (business figures)

The code inventory is in ADR 0037, section 1. The figures that follow the allocations:

| Figure / behaviour | Today | After |
|---|---|---|
| contract `delivered`, `unpriced_delivered` | the sales with `contract_id` = it, not `Canceled` | its active allocations of sales not `Canceled` (AC-12) |
| `contract_in_use`, `contract_quantity_below_used`, contract `remove`, `contract_buyer_in_use` | "has a sale" | "has an allocation" (AC-13) |
| contracts totals `to_move`, harvest position `to_deliver`, receiving capacity `contracts_to_deliver` | `delivered` through `ContractRepository::aggregate` | same formula, new `delivered` (AC-14) |
| fixation free quantity and receivable | the items of sales not canceled | the items of allocations (AC-17) |
| the sale's receivable | one per sale (or per fixation) | one per allocation to a `Fixed` contract, one for a priced remainder; fixations as today (AC-16, AC-8) |
| commission | one per sale | one per allocation (AC-19) |
| barter offset | per sale receivable | per allocation receivable (AC-20) |
| `GET /sales?contract_id=`, the sale's `contract_*`, `find_sales` for `fiscal` | the sale's contract | the active allocations (AC-21, AC-24) |
| export, audit | `contract_id` on the sale | the allocations (AC-26) |
| covered, uncovered, margin, margin after commission | **not** the sales: the links and the contract's price | unchanged (only the commissions behind the margin after commission become per allocation) |
| harvest position `sold`, average sale price | the sales' items | unchanged in total (AC-15) |

## User stories

- **US-1** As a commercial clerk, I want to split one ticket's sale across several sale contracts by quantity, so that each contract shows exactly what was delivered on it.
- **US-2** As a commercial clerk, I want to see how much of a sale is still unallocated, so that no load is forgotten off a contract.
- **US-3** As a commercial clerk working from a contract, I want to split a ticket into this contract from the contract screen ("Dividir ticket"), so that I settle the contract's deliveries without leaving it.
- **US-4** As a finance clerk, I want each contract's part of a ticket to have its own price and receivable with that contract's due date, so that what I charge matches each contract.
- **US-5** As the owner, I want a broker's commission to follow only the part delivered on his contract.
- **US-6** As the owner, I want a change of allocation after the sale was invoiced or paid to leave a trail with a reason, never a silent edit.
- **US-7** As a user of the assistant, I want to ask it to split a ticket and confirm a preview before it applies.
- **US-8** As the owner, I want every existing sale to keep its contract after the release, with no figure changing.

## Acceptance criteria

Texts users read are pt-BR. Quantities are grams in the API; the screen types and shows kg, with the sacas beside (decision 9).

### Point 1: the allocation

- **AC-1** Given a sale, when the user saves its allocations, then the sale holds 0 to 20 active allocations (decision 15), each a sale contract and a quantity in grams greater than 0; no allocation is a sale without contract, as today. Storage: `finance.sale_allocations`, never deleted, only ended (ADR 0037 D0, D1).
- **AC-2** Given two lines of the same contract, then they are one allocation (merged), never two active ones (ADR 0037 D1).
- **AC-3** Given a line with quantity 0 or less, then `invalid` on that line, "Informe uma quantidade maior que zero."
- **AC-4** Given 21 lines, then `invalid` on `allocations`, "A venda aceita no máximo 20 contratos."

### Point 2: the unallocated remainder

- **AC-5** Given a sale of quantity Q and lines summing A, when A > Q, then nothing changes: `allocation_exceeds_sale`, "A soma das alocações passa do peso do ticket." The screen disables **Salvar** before that (AC-27).
- **AC-6** Given A ≤ Q, then the sale carries `unallocated_quantity` = Q − A, shown "Não alocado: {kg} kg ({sc} sc)", or "Totalmente alocada" at 0.
- **AC-7** Given the sales list, when filtered by "Com saldo não alocado" (`unallocated=true`), then only sales with `unallocated_quantity > 0`, not `Canceled`, are listed.
- **AC-8** (decision 1) Given a remainder above 0, then it has **no receivable** until it is allocated or priced by hand ("venda avulsa": `remainder_price_per_sack`), which makes one item and one receivable `Venda de {produto} em {dd/mm/aaaa}`, due on `sold_on`. While any part of the sale has no price the sale stays `Pending` and **the ticket can't be invoiced**; the screen says "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado."

### Point 3: what may be allocated

- **AC-9** Given a line whose contract isn't a sale contract of the sale's product, then `contract_mismatch`; of another harvest or a sale sem safra, `contract_harvest_mismatch`; closed, `contract_closed` (a line kept unchanged on a contract closed since is not re-checked); removed or of another company, 404. One failing line refuses the whole list.
- **AC-10** Given a line, when the sale's buyer is not a buyer of its contract (`Contract::is_buyer`), then `contract_mismatch`. A buyer change on a sale with allocations re-checks every allocated contract.
- **AC-11** (decision 4) Given a line above the contract's remaining quantity (`quantity − delivered` without this sale), then the screen warns "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada." and saves only after the user confirms; the contract is marked "Acima do contrato". Without the confirmation the API refuses; the confirmation field is in ADR 0037's API.
- **AC-11b** (decision 14) Given a sale to a producer (a `Sale` transfer, priced at the lousa plus the markup), then any allocation is `invalid`: "Venda para produtor pela lousa não vai para contrato."

### Point 4: figures read the allocations

- **AC-12** Given a contract, then `delivered` = the sum of its active allocations of sales not `Canceled` (`Pending`, `Priced`, `Reverted` count, as today), and a contract a fixar's `unpriced_delivered` = its allocations' unpriced items. Ticket 832: 007/2026 counts 19.819,8 kg and 008/2026 58.900,2 kg, never 78.720,0 kg on either.
- **AC-13** Given a contract with an active allocation, then its terms don't change (`contract_in_use`), it can't be removed, its quantity can't go below `delivered`, and an additional buyer named by a sale allocated to it can't be removed (`contract_buyer_in_use`).
- **AC-14** Given split sales, then the contracts totals, the harvest position's `to_deliver` and the receiving capacity's `contracts_to_deliver` use the new `delivered` through `ContractRepository::aggregate`; an equivalence test proves that sales with one whole allocation give today's figures.
- **AC-15** Given the harvest position, then `sold` and the average sale price don't change with a split: a sale's items are its allocations' items plus the remainder's.

### Point 5: pricing and titles per allocation

- **AC-16** Given an allocation to a `Fixed` contract and a sale with a buyer, then its item is at that contract's price and it has **its own receivable** to the sale's buyer, category `GrainSale`, due by that contract's modality (`Term`: `payment_due_on`, or `sold_on` + `payment_term_days`; `OnDelivery`: `sold_on`), described `Venda de {produto} em {dd/mm/aaaa} · contrato {número}` (decision 11).
- **AC-17** Given an allocation to a `ToBeFixed` contract, then its items take quantity from **that contract's** fixations, oldest `fixed_on` first, their values joining those fixations' receivables; what no fixation covers stays unpriced on that allocation until that contract's next fixation, oldest sale first.
- **AC-18** Given a sale with allocations to contracts of different prices or terms, then each receivable keeps its own price and due date; nothing is averaged. The sale is `Priced` when it has a buyer and every gram is priced.

### Point 6: commission

- **AC-19** Given an allocation to a contract with a current brokerage, then the commission is earned per allocation (`PerSack` on its quantity at once; `Percentage` on its value once priced; `Fixed` per brokerage, unchanged), `earned_on` = `sold_on`. Ending or changing the allocation cancels its commission and takes it off the payable; when that payable has a settlement the change is refused, `title_has_settlements` (decision 5, today's rule).

### Barter, fiscal, several buyers

- **AC-20** Given an allocation to a contract with a barter part, then the offset runs on that allocation's receivable only, up to that contract's barter left; ending the allocation reverses its offsets first.
- **AC-21** (decisions 12, 13) Given a sale with several allocations, then `fiscal` issues **one NF-e per ticket** (per sale): one item per price, the duplicatas from every receivable of the sale; the note's recipient must be a buyer of **every** contract the sale is allocated to (`contract_buyer_ids` is the intersection). One note per ticket may be revisited after the accountant's answer.

### Point 7: migration

- **AC-22** Given production, when the release runs, then every sale with `contract_id` becomes one allocation of its whole quantity to that contract, with its items, receivable, commission and offsets pointing to it, and **no figure changes**: each contract's `delivered`, `fixed`, `unpriced_delivered`, every title's amount, due date and settlements, every commission's value and the contracts totals are equal before and after (the migration's checks abort it otherwise; ADR 0037 D3). `sales.contract_id` stays as a mirror, written only from the allocations, read by no rule, and is dropped in a later release only with the user's explicit approval (decision 7).

### Point 8: API and assistant

- **AC-23** Given a sale, when the client sends the whole list (`PUT /sales/{id}/allocations` with the sale's `version`), then it replaces the active list atomically: all lines validated together (AC-1 to AC-11b), and either all apply with their pricing, titles, commissions and offsets, or nothing does. A stale version is 409 `conflict`; `[]` removes every allocation. Permission: owner or `sale:update` (decision 8). `PATCH /sales/{id}` with `contract_id` stays as "one allocation of the whole quantity".
- **AC-24** Given a sale, when read, then it carries `allocations[]` (contract number, buyer, pricing, quantity, value, unpriced quantity, its receivable's `title_*`, its `commission` only with `commission:read`) and `unallocated_quantity`; `GET /sales?contract_id=` lists the sales with an active allocation to it.
- **AC-25** Given the assistant with a member who has `sale:update`, when asked to split a ticket, then `preview_write` shows "Venda do ticket {código} ({sc} sc): contrato {nº} → {sc} sc a R$ {preço}; …; sem contrato: {sc} sc", the receivables created or removed, the commissions undone, the "Acima do contrato" warnings and, for a correction, its reason; `apply_confirmed` applies exactly that list or refuses when the sale changed since.

### Point 9: the screens

- **AC-26** Given a company export, then `financeiro/alocacoes_das_vendas.csv` lists every allocation, ended ones included; each save writes an audit record with the list before and after (a correction with its reason), subjects the sale's buyer and the contracts' buyers. A company purge deletes the rows; a partner purge keeps them.
- **AC-27** Given the sale screen, when the user opens "Dividir entre contratos", then each line has a contract (only those AC-9 to AC-10 allow, with number, price and free quantity) and a quantity in kg with the sacas beside; the screen shows live "Alocado {kg} kg ({sc} sc) de {kg} kg · Não alocado {kg} kg ({sc} sc)", and **Salvar** is disabled while the sum passes the ticket: "A soma passa do peso do ticket em {kg} kg."
- **AC-28** (decision 10) Given a contract screen, when the user chooses "Dividir ticket", then they pick an existing sale of the contract's product and harvest, of one of its buyers, and type this contract's quantity; it edits that sale's allocation list (the same PUT), never creates a sale.

### Point 10: no silent edit

- **AC-29** (decision 6) Given a priced sale with no settlement or offset on any receivable it feeds and no authorized NF-e, when its allocations change, then the changed allocations end (`replaced`), new ones start, their titles and commissions are redone, in one transaction, audited.
- **AC-30** Given a change touching an allocation whose receivable (or a fixation receivable its items feed) has a settlement or an offset, or a sale with an authorized NF-e, then the request must carry a reason (`correction.note`), else `sale_allocation_locked`, "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo."
- **AC-31** (decision 2) Given a touched receivable with a settlement, then the change is refused, `title_has_settlements` ("A conta já tem baixas. Estorne as baixas antes."), until the user reverses the settlement.
- **AC-32** (decision 3) Given an authorized NF-e, then the correction is accepted only when the sale's total value doesn't change; otherwise `sale_invoiced_value_change`, "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor." Accepted, the old allocations end `corrected` with the reason and the new ones start.
- **AC-33** Given a ticket's reversal (estorno do movimento), then today's rule applies per allocation: unsettled titles removed, settled ones stay and the sale becomes `Reverted`; the allocations stay as history, and the sale's status decides what each contract counts.

## Acceptance cases (decision 16)

Run as backend tests (domain and usecase) and as the frontend's split-screen tests. Prices and terms are the test's own data [illustrative]; the quantities are the user's.

**Ticket 832, 78.720,0 kg (1.312,00 sc).** Contracts 007/2026 and 008/2026 of the same buyer, product and harvest. Illustrative terms: 007 `Fixed` R$ 120,00 `OnDelivery`; 008 `Fixed` R$ 122,00 `Term` 30 days, broker at R$ 0,10 per saca. Sold on 05/03/2026.

| Line | Contract | kg | sc | Value | Due | Commission |
|---|---|---|---|---|---|---|
| 1 | 007/2026 | 19.819,8 | 330,33 | R$ 39.639,60 | 05/03/2026 | – |
| 2 | 008/2026 | 58.900,2 | 981,67 | R$ 119.763,74 | 04/04/2026 | R$ 98,17 |
| | Não alocado | 0,0 | 0,00 | | | |

- 832-a: saved, 007 `delivered` +19.819,8 kg, 008 +58.900,2 kg; two receivables `Venda de Soja em 05/03/2026 · contrato 007/2026` and `… · contrato 008/2026`; the sale `Priced`; one NF-e with both items and both duplicatas.
- 832-b: 007 = 19.819,8 and 008 = 60.000,0 → refused, `allocation_exceeds_sale` (79.819,8 > 78.720,0); the screen had **Salvar** disabled, "A soma passa do peso do ticket em 1.099,8 kg."
- 832-c: only line 1 saved → "Não alocado: 58.900,2 kg (981,67 sc)", one receivable (007), the sale `Pending`, no NF-e (AC-8).
- 832-d: after a settlement on 008's receivable, moving 1.000,0 kg from 008 to 007 → `title_has_settlements` until the estorno.
- 832-e: before any note or settlement, moving 1.000,0 kg from 008 to 007 → 008's allocation ends and a new one of 57.900,2 kg starts, its receivable and commission redone (R$ 96,50), 007's likewise; audited.

**Ticket 876, 53.680,0 kg (894,67 sc).** Contracts 008/2026, 009/2026 and 010/2026.

| Line | Contract | kg | sc |
|---|---|---|---|
| 1 | 008/2026 | 8.640,0 | 144,00 |
| 2 | 009/2026 | 9.279,6 | 154,66 |
| 3 | 010/2026 | 35.760,4 | 596,01 |
| | Não alocado | 0,0 | 0,00 |

- 876-a: saved in one PUT; each contract's `delivered` grows by its line; three allocations, positions 1 to 3.
- 876-b: with 008/2026 already at its quantity (after 832), line 1 → the warning "acima da quantidade contratada", saved only after confirmation, 008 marked "Acima do contrato".
- 876-c: line 3 typed as 35.760,5 kg → the sum passes by 0,1 kg: refused.
- 876-d: if 010/2026 is `ToBeFixed` [illustrative] with 300 sc fixed and free, then 300 sc are priced by the fixation, 296,01 sc stay unpriced on that allocation, the sale stays `Pending` and the ticket can't be invoiced until 010's next fixation.

## Out of scope

- Purchases split across purchase contracts.
- Splitting a sale between buyers (one sale keeps one buyer; the note's recipient is #71).
- Contract links, coverage and margin (they never read sales).
- The fiscal correction of an authorized note (complementary or return note): `fiscal`, with the accountant.

## Slices

As in ADR 0037, section 3 (B1 to B6 backend, F1 to F3 frontend, R3 only with the user's approval); next: `ux-ui-designer` (S0-D) for the split editor, "Dividir ticket", the sales list filter and the title and commission origins.

## Contradictions and notes

- **Request point 4 vs docs (settled):** covered, uncovered and margin read the links and the contract's price, never the sales; ADR 0037 D4 agrees.
- **Several buyers (#71) (settled by decision 12):** the note's CNPJ must be a buyer of every allocated contract.
- **#71 PO reading of Q8 (superseded by decision 6):** a priced sale's contract may now change while there is no note or settlement.
- **Directive R5 (FIFO by safra), to confirm with the Architect:** a sale has one harvest and each allocation must match its contract's harvest; if R5 ever splits a company exit across harvests, one ticket would be two sales.

## Open questions

- **Q-1 Delivery from a producer's balance to a company sale contract.** Outbound tickets whose grain left a **producer's** balance (not the company's stock) and went to the buyer of a company sale contract (e.g., Hiperagro contract 015, Cevamix 006). Today such an exit is a `Withdrawal`, never a `Sale`, so it can't be allocated and the contract's `delivered` misses it. Open: the Software Architect is proposing options before implementation; nothing in this spec covers it.
- The accountant's answer on one NF-e per ticket (decision 13, revisitable).
