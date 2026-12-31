# Sale allocated across several contracts (one ticket, several sale contracts)

**Status:** **ready** for the rules the user decided on 2026-12-01 12:12 ([decisions](../../delivery/decisions.md), entries "sale allocated across several contracts" and "numbering note"); Q-9 (b), Q-10 (a), the screen texts, and Q-1 in part decided on 2026-12-01 17:40 (AC-6a, AC-31a, AC-32a, AC-34 to AC-39); contracts 045 and 036 decided 18:20 as partner-contract cases, reclassified out of the company contracts by [ADR 0038](../../adr/0038-producer-own-sales.md) (built later; AC-34); nothing open blocks B1 to B6 · **Backlog:** #121 · **Design:** [ADR 0037](../../adr/0037-sale-allocations.md) (the Software Architect; schema, migration, title and commission origins, API shape, slices) · **Track:** Full (money, titles, commissions, migration) · **Modules:** `finance` (sales, contracts, fixations, titles, commissions, barter offsets, reports, export, audit), `fiscal` (reads the sale and its receivables for the NF-e), `mcp` (assistant preview/apply), frontend (sale screen, contract screen, sales list) · **Company kinds:** both (sale contracts and sales are both kinds', see [company-kinds](../../../backend/crates/finance/docs/company-kinds.md)) · **Input:** the user's request of 2026-12-01 (points 1 to 10).

The rules live in [finance, Allocations](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#allocations-of-a-sale); this spec holds the stories, the acceptance criteria and the cases.

## Problem

A sale (an exit of the company's own stock, usually one outbound ticket) is allocated to **one** sale contract through `sale.contract_id`. Real trucks are split between contracts: ticket 732 carried 76.500,0 kg, 19.219,8 kg for contract 037/2026 and 57.280,2 kg for 038/2026; ticket 776 carried 50.500,0 kg across 038/2026, 039/2026 and 040/2026. Today the clerk must put the whole truck on one contract, so one contract's `delivered` is too high and the others' too low, and every figure built on it (the remainder to deliver, the contracts totals, the harvest position's "a entregar", the receiving capacity, the commission, the receivable's price and due date) is wrong. The grain merchant's commercial and finance staff meet it on every split load.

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
- **AC-6** Given A ≤ Q, then the sale carries `unallocated_quantity` = Q − A, shown "Não alocado: {kg} kg ({sc} sc)", or "Alocada" at 0 (also in the split editor's summary: Maestro, 2026-12-01, reversible, for consistency with AC-6a).
- **AC-6a** (screen texts, approved 2026-12-01 17:40) The sale's allocation status reads "Alocada" (`unallocated_quantity` 0), "Parcialmente alocada" (some allocation and a remainder above 0), "Não alocada" (no active allocation), and "Acima do contrato" (an allocation confirmed above its contract's quantity, AC-11); the rest of the texts as designed (agent/des121 8d9dfd5d).
- **AC-7** Given the sales list, when filtered by "Com saldo não alocado" (`unallocated=true`), then only sales with `unallocated_quantity > 0`, not `Canceled`, are listed; of a `Reverted` sale only the part its reversal kept counts, the reversed part is hidden (user, 2026-12-28).
- **AC-8** (decision 1) Given a remainder above 0, then it has **no receivable** until it is allocated or priced by hand ("venda avulsa": `remainder_price_per_sack`), which makes one item and one receivable `Venda de {produto} em {dd/mm/aaaa}`, due by the company's term for buyers or, when it replaces another, on that one's date (FIN-02; [Default term](../../../backend/crates/finance/docs/stock-and-pricing.md)). While any part of the sale has no price the sale stays `Pending` and **the ticket can't be invoiced**; the screen says "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado."

### Point 3: what may be allocated

- **AC-9** Given a line whose contract isn't a sale contract of the sale's product, then `contract_mismatch`; of another harvest or a sale sem safra, `contract_harvest_mismatch`; closed, `contract_closed` (a line kept unchanged on a contract closed since is not re-checked); removed or of another company, 404. One failing line refuses the whole list.
- **AC-10** Given a line, when the sale's buyer is not a buyer of its contract (`Contract::is_buyer`), then `contract_mismatch`. A buyer change on a sale with allocations re-checks every allocated contract.
- **AC-11** (decision 4) Given a line above the contract's remaining quantity (`quantity − delivered` without this sale), then the screen warns "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada." and saves only after the user confirms; the contract is marked "Acima do contrato". Without the confirmation the API refuses; the confirmation field is in ADR 0037's API.
- **AC-11b** (decision 14) Given a sale to a producer (a `Sale` transfer, priced at the lousa plus the markup), then any allocation is `invalid`: "Venda para produtor pela lousa não vai para contrato."

### Point 4: figures read the allocations

- **AC-12** Given a contract, then `delivered` = the sum of its active allocations of sales not `Canceled` (`Pending`, `Priced`, `Reverted` count, as today), and a contract a fixar's `unpriced_delivered` = its allocations' unpriced items. Ticket 732: 037/2026 counts 19.219,8 kg and 038/2026 57.280,2 kg, never 76.500,0 kg on either.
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
- **AC-30** Given a change touching an allocation whose receivable (or a fixation receivable its items feed) has a settlement or an offset, or a sale with an authorized NF-e (a test note doesn't count), then the request must carry a reason (`correction.note`), else `sale_allocation_locked`, "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo."
- **AC-31** (decision 2) Given a touched receivable with a settlement, then the change is refused, `title_has_settlements`, until the user reverses the settlement; the split screen says "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." (approved 2026-12-01 17:40).
- **AC-31a** (Q-9 (b), decided 2026-12-01 17:40) Given an allocation to a `ToBeFixed` contract whose items feed a fixation receivable with a settlement (possibly paid for another ticket), then the settlement alone doesn't refuse the change: it is accepted while that fixation receivable stays **at or above what was already settled on it**, and refused with `title_has_settlements` when it would fall below (the rule of the ticket reversal, [stock and pricing, step 5](../../../backend/crates/finance/docs/stock-and-pricing.md)). Example [illustrative]: fixation receivable R$ 100.000,00 with R$ 60.000,00 settled: a correction that takes it to R$ 70.000,00 is accepted; one that takes it to R$ 50.000,00 is refused. The change carries the reason of AC-30. A fixation receivable the change doesn't touch asks for nothing. Rejected: (a) locked while the fixation receivable has any settlement.
- **AC-32** (decision 3) Given an authorized NF-e, then the correction is accepted only when the sale's total value doesn't change; otherwise `sale_invoiced_value_change`, "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor." Accepted, the old allocations end `corrected` with the reason and the new ones start.
- **AC-32a** (Q-10 (a), decided 2026-12-01 17:40) Given an authorized NF-e and a correction that keeps the total value, when the set of installments `(due date, amount)` of the sale's receivables would change (e.g. the new contract has another due date or term), then it is refused, `sale_invoiced_terms_change`, "A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes."; the note's duplicatas and the receivables always agree. Rejected: (b) letting the receivables differ from the duplicatas.
- **AC-33** Given a ticket's reversal (estorno do movimento), then today's rule applies per allocation: unsettled titles removed, settled ones stay and the sale becomes `Reverted`; the allocations stay as history, and the sale's status decides what each contract counts.

### Point 11: a load out of a producer's balance delivered to a company contract's buyer (Q-1, decided in part 2026-12-01 17:40)

Design: [ADR 0037, section 6](../../adr/0037-sale-allocations.md) (option (a), back-to-back). The rules of the conversion live in the module docs once the Architect's design is approved.

- **AC-34** (the cases given, not option (a)) Given the outbound tickets delivered to Exemplagro under contract 045 and to Nutrimel under contract 036, then they stay **withdrawals** of the producer (045: Magno; 036: Magno Filho), never converted, with no sale and no allocation; this feature changes neither them nor contracts 045 and 036. Facts given by the user: 045 was Magno's own sale (a sócio) to Exemplagro, his grain stored at the company, no fee charged to him (storage, cleaning, drying, withdrawal), not bought or sold by the company; 036 was sold in Magno Filho's name (contract and invoice) with the company's money, the company's name not being usable. (18:20) Magno and Magno Filho are both sócios in Settings, so both sales are **partner contracts** (ADR 0019): 045 and 036 will be reclassified out of the company's sale contracts by "Reclassificar como venda do produtor" ([ADR 0038](../../adr/0038-producer-own-sales.md), built later; the user approved changing these two production contracts through it; they are not closed meanwhile), their withdrawals linked to the partner contract; the Magno Filho / cerealista settlement for 036 is a manual title linked to that partner contract, its exact form waiting for the accountant ([fiscal Pending](../../../backend/crates/fiscal/docs/pending.md)).
- **AC-35** (option (a), kept for future cases) Given a withdrawal out of a producer's balance whose grain the company really bought from him and sold to the buyer of a company sale contract, when a user converts it, then the withdrawal is canceled, a purchase from the producer and a sale to the buyer of the same quantity and harvest are registered, and the sale is allocated by this feature's rules (AC-1 to AC-33). The usecase, its permission, and the `inventory` movements: ADR 0037 section 6 (a), to be designed.
- **AC-36** (QP-2) The purchase is priced as any purchase, chosen at conversion: the lousa of the load's day plus adicional, or the producer's purchase contract.
- **AC-37** (QP-3 and its addition) The converted load pays no withdrawal fee (it is a purchase, not a withdrawal); any discount goes into the purchase price. Drying and cleaning fees already charged at receipt are neither refunded nor charged again.
- **AC-38** (QP-4) The company issues the sale's NF-e to the buyer, as for any sale; direct sale or venda à ordem is the accountant's (see [fiscal Pending](../../../backend/crates/fiscal/docs/pending.md)).
- **AC-39** (QP-5, QP-6) Past loads of option (a) are converted one by one by the conversion, after checking the withdrawal fee was not paid (045 and 036 are not such loads, AC-34). Until the conversion is built, the clerks register the purchase before weighing and post such tickets out of the company's stock (no code).

## Acceptance cases (decision 16)

Run as backend tests (domain and usecase) and as the frontend's split-screen tests. Prices and terms are the test's own data [illustrative]; the quantities are the user's.

**Ticket 732, 76.500,0 kg (1.275,00 sc).** Contracts 037/2026 and 038/2026 of the same buyer, product and harvest. Illustrative terms: 037 `Fixed` R$ 120,00 `OnDelivery`; 038 `Fixed` R$ 122,00 `Term` 30 days, broker at R$ 0,10 per saca. Sold on 05/03/2026.

| Line | Contract | kg | sc | Value | Due | Commission |
|---|---|---|---|---|---|---|
| 1 | 037/2026 | 19.219,8 | 320,33 | R$ 38.439,60 | 05/03/2026 | – |
| 2 | 038/2026 | 57.280,2 | 954,67 | R$ 116.469,74 | 04/04/2026 | R$ 95,47 |
| | Não alocado | 0,0 | 0,00 | | | |

- 732-a: saved, 037 `delivered` +19.219,8 kg, 038 +57.280,2 kg; two receivables `Venda de Soja em 05/03/2026 · contrato 037/2026` and `… · contrato 038/2026`; the sale `Priced`; one NF-e with both items and both duplicatas.
- 732-b: 037 = 19.219,8 and 038 = 60.000,0 → refused, `allocation_exceeds_sale` (79.219,8 > 76.500,0); the screen had **Salvar** disabled, "A soma passa do peso do ticket em 2.719,8 kg."
- 732-c: only line 1 saved → "Não alocado: 57.280,2 kg (954,67 sc)", one receivable (037), the sale `Pending`, no NF-e (AC-8).
- 732-d: after a settlement on 038's receivable, moving 1.000,0 kg from 038 to 037 → `title_has_settlements` until the estorno.
- 732-e: before any note or settlement, moving 1.000,0 kg from 038 to 037 → 038's allocation ends and a new one of 56.280,2 kg starts, its receivable and commission redone (R$ 93,80), 037's likewise; audited.

**Ticket 776, 50.500,0 kg (841,67 sc).** Contracts 038/2026, 039/2026 and 040/2026.

| Line | Contract | kg | sc |
|---|---|---|---|
| 1 | 038/2026 | 8.100,0 | 135,00 |
| 2 | 039/2026 | 8.799,6 | 146,66 |
| 3 | 040/2026 | 33.600,4 | 560,01 |
| | Não alocado | 0,0 | 0,00 |

- 776-a: saved in one PUT; each contract's `delivered` grows by its line; three allocations, positions 1 to 3.
- 776-b: with 038/2026 already at its quantity (after 732), line 1 → the warning "acima da quantidade contratada", saved only after confirmation, 038 marked "Acima do contrato".
- 776-c: line 3 typed as 33.600,5 kg → the sum passes by 0,1 kg: refused.
- 776-d: if 040/2026 is `ToBeFixed` [illustrative] with 300 sc fixed and free, then 300 sc are priced by the fixation, 260,01 sc stay unpriced on that allocation, the sale stays `Pending` and the ticket can't be invoiced until 040's next fixation.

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

## Decisions (2026-12-01 17:40)

| # | Decision | Rejected |
|---|---|---|
| Q-9 | (b) A `ToBeFixed` allocation may change while its fixation receivable stays at or above what was settled on it; refused below (AC-31a) | (a) locked by any settlement |
| Q-10 | (a) After an authorized NF-e the installments (due date, amount) must not change either: `sale_invoiced_terms_change` (AC-32a) | (b) receivables differing from the duplicatas |
| QP-1 | Exemplagro 045 and Nutrimel 036 are not option (a): their tickets stay the producers' withdrawals, not converted (AC-34) | converting them |
| (a) | Option (a) stays for future cases where the company really buys from the producer and sells to the buyer; QP-2, QP-3 (plus: drying and cleaning fees charged at receipt neither refunded nor charged again), QP-5, QP-6 as recommended; QP-4 the company issues the NF-e, direct sale vs venda à ordem to the accountant (AC-35 to AC-39) | — |
| 045/036 | (18:20) Partner-contract cases (Magno and Magno Filho are sócios); reclassification "Reclassificar como venda do produtor" approved, also for the two production contracts, built by ADR 0038; not closed meanwhile; the Nutrimel settlement a manual title linked to the partner contract, its form with the accountant (AC-34). Widening the partner contract to any producer ("Venda do produtor") is backlog #122, not now | widening the partner contract now |
| Texts | "Alocada", "Parcialmente alocada", "Não alocada", "Acima do contrato"; "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão."; the rest as designed (AC-6a, AC-31) | — |

## Open questions

- **Q-1 (rest)** Decided 2026-12-01 18:20 (Decisions, AC-34); the design and its slices are ADR 0038's.
- The accountant's answer on one NF-e per ticket (decision 13, revisitable).
