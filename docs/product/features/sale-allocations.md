# Sale allocated across several contracts (one ticket, several sale contracts)

**Status:** specified, blocked by the questions below and by the Software Architect's design (alarch, in parallel) · **Backlog:** #89 (proposed number; the Maestro confirms) · **Track:** Full (money, titles, commissions, migration) · **Modules:** `finance` (sales, contracts, fixations, titles, commissions, barter offsets, reports, export, audit), `fiscal` (reads a sale's receivable installments for the NF-e), `mcp` (assistant preview/apply), frontend (sale screen, contract screen) · **Company kinds:** both (sale contracts and sales are both kinds', see [company-kinds](../../../backend/crates/finance/docs/company-kinds.md)) · **Input:** the user's request of 2026-12-01 (points 1 to 10 below).

Labels: **[request]** the user said it in the request · **[proposal]** my recommendation, not decided · **[illustrative]** numbers I made up to make an example concrete · **[architect]** decided by the Software Architect's proposal, not here.

## Problem

A sale (an exit of the company's own stock, usually one outbound ticket) is allocated to **one** sale contract through `sale.contract_id` ([purchases-sales-withdrawals, Sale](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#sale)). Real trucks are split between contracts: ticket 832 carried 78.720 kg, of which 19.819,8 kg belong to contract 007 and 58.900,2 kg to contract 008; ticket 876 was split across three contracts. Today the clerk must put the whole truck on one contract, so that contract's `delivered` is too high, the other's too low, and every figure built on it (the remainder to deliver, the contracts totals, the harvest position's "a entregar", the receiving capacity, the commission, the receivable's price and due date) is wrong for both. The user (grain merchant's commercial and finance staff) has the problem on every split load.

**Goal [request]:** one sale allocated across several sale contracts by quantity, with each contract's figures and money following only its own part.

## What exists (grounded in the docs)

- A `Sale` has `contract_id` **or** a typed `price_per_sack`, set by `sale update` only while `Pending` (`sale_not_pending`); it is never created through the API, only by `MovementRegistered` ([stock-and-pricing, Applying a movement](../../../backend/crates/finance/docs/stock-and-pricing.md#applying-a-movement)).
- Allocation checks: the contract is a sale contract of the sale's product (`contract_mismatch`), of the sale's harvest (`contract_harvest_mismatch`), open (`contract_closed`), and the sale's buyer is a buyer of the contract (`Contract::is_buyer`, [contracts, Several buyers](../../../backend/crates/finance/docs/contracts.md#several-buyers)).
- Pricing: `Fixed` contract → one item at its price; `ToBeFixed` → items that take quantity from the contract's fixations, oldest `fixed_on` first, the rest one unpriced item ([stock-and-pricing, Items](../../../backend/crates/finance/docs/stock-and-pricing.md#items)).
- Titles: a sale under a `Fixed` contract has **one** receivable, due by the contract's modality; under `ToBeFixed`, no receivable of its own: its items' values join their fixations' receivables ([stock-and-pricing, Titles](../../../backend/crates/finance/docs/stock-and-pricing.md#titles)).
- Commission: one per delivery (`CommissionOrigin::Sale(id)`), unique `(origin, origin_id)` among those not canceled ([brokerage](../../../backend/crates/finance/docs/brokerage.md)).
- Barter: a sale's own receivable under a contract with a barter part is offset against the inputs' payables (`finance.offsets` carries `contract_id` and `sale_id`) ([contracts, Barter](../../../backend/crates/finance/docs/contracts.md#barter)).
- `fiscal` issues **one NF-e per sale**, only for a `Priced` sale, with one item per sale item and the payment section from the installments of the sale's receivable ([fiscal issuing](../../../backend/crates/fiscal/docs/issuing.md); `find_sales` in [finance integration](../../../backend/crates/finance/docs/integration.md)).

### Where the sale's contract is read today (business figures)

The code inventory of every query is the Architect's [architect]; this is the list of figures that must follow the allocations, each checked by an AC below.

| Figure / behaviour | Rule today | After |
|---|---|---|
| contract `delivered` | sales with `contract_id` = it, not `Canceled` ([contracts, Contract](../../../backend/crates/finance/docs/contracts.md#contract)) | sum of its allocations of sales not `Canceled` (AC-12) |
| contract `unpriced_delivered` (sale a fixar) | its sales' unpriced items | its allocations' unpriced items (AC-12) |
| `contract_quantity_below_used`, `contract_in_use`, contract `remove`, `contract_buyer_in_use` | "has a sale" | "has an allocation" (AC-13) |
| contracts totals `to_move`, harvest position `to_deliver`, receiving capacity `contracts_to_deliver` | `delivered` through `ContractRepository::aggregate` | unchanged formula, new `delivered` (AC-14) |
| fixation free quantity, fixation receivable | items of sales not canceled taking from the fixation | items of allocations (AC-17) |
| receivable of the sale | one per sale (or per fixation) | one per allocation of a `Fixed` contract; fixations as today (AC-16) |
| commission | one per sale on a brokered contract | one per allocation (AC-19) |
| barter offset | per sale receivable | per allocation receivable (AC-20) |
| `GET /sales?contract_id=`, `GET /commissions`, sale's `contract_*` fields | the sale's contract | sales with an allocation to it; the allocations' contracts (AC-24) |
| `find_sales` for `fiscal` (`contract_buyer_ids`, installments) | the sale's contract | every allocation's contract and receivable (AC-21) |
| export `vendas.csv`, audit subjects | `contract_id` on the sale | an allocations file and records (AC-26) |
| covered, uncovered, margin, margin after commission | **not** the sales: the links and the contract's price ([contracts, ContractLink](../../../backend/crates/finance/docs/contracts.md#contractlink)) | unchanged; only a `ToBeFixed` sale contract's price for the margin (its fixations) is untouched too (see Contradictions, C-1) |
| harvest position `sold`, average sale price | the sales and their items, not the contract | unchanged in total; the items now come from the allocations (AC-15) |

## User stories

- **US-1** As a commercial clerk, I want to split one ticket's sale across several sale contracts by quantity, so that each contract shows exactly what was delivered on it.
- **US-2** As a commercial clerk, I want to see how much of a sale is still unallocated, so that no load is forgotten off a contract.
- **US-3** As a commercial clerk working from a contract, I want to take part of a ticket into this contract from the contract screen, so that I settle the contract's deliveries without leaving it.
- **US-4** As a finance clerk, I want each contract's part of a ticket to have its own price and receivable with that contract's due date, so that what I charge the buyer matches each contract.
- **US-5** As the owner, I want a broker's commission to follow only the part delivered on his contract, so that I don't pay commission on grain of another contract.
- **US-6** As the owner, I want a change of allocation after the sale was invoiced or paid to leave a trail (no silent edit), so that the books stay auditable.
- **US-7** As a user of the assistant, I want to ask it to split a ticket and confirm a preview before it applies, as for other writes.
- **US-8** As the owner, I want every existing sale to keep its contract after the release, so that no figure changes on the day of the update.

## Acceptance criteria

Texts users read are pt-BR. Quantities are grams in the API ([finance CLAUDE.md, Money, prices, and quantities](../../../backend/crates/finance/CLAUDE.md)); the screen's unit is Q-1.

### Point 1: the allocation

- **AC-1** Given a sale, when the user saves its allocations, then the sale holds 0..N allocations, each with a sale contract and a quantity in grams greater than 0; a sale with no allocation is a sale without contract, as today. Where the allocation is stored (a table `sale_allocations (sale_id, contract_id, quantity)` or on the items) is [architect]. Rule home: new section "Allocations" in [purchases-sales-withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), written once the user decides.
- **AC-2** Given a sale's allocations, when two lines name the same contract, then the save is refused: `invalid` on `allocations`, "O mesmo contrato aparece em mais de uma linha." [proposal]
- **AC-3** Given a sale's allocations, when a line has quantity 0 or less, then `invalid` on that line, "Informe uma quantidade maior que zero."
- **AC-4** Given a sale, when the user saves more lines than the limit (Q-12), then `invalid` on `allocations`.

### Point 2: the unallocated remainder

- **AC-5** Given a sale of quantity Q and allocations summing A, when A > Q, then the whole save is refused, nothing changes: `DomainError::Rule` code `allocation_exceeds_sale`, "A soma das alocações ({A} kg) passa da quantidade da venda ({Q} kg)." (unit per Q-1).
- **AC-6** Given A ≤ Q, when the sale is read, then it carries `unallocated_quantity` = Q − A, shown on the sale as "Não alocado: {x} kg ({y} sc)", also 0 ("Totalmente alocada").
- **AC-7** Given sales with an unallocated remainder, when the user filters the sales list by "Com saldo não alocado", then only sales with `unallocated_quantity > 0`, not `Canceled`, are listed. [proposal]
- **AC-8** How the remainder is priced, and whether a partly allocated sale may be `Priced`, is Q-3. Until decided, nothing in this spec prices the remainder.

### Point 3: what may be allocated

- **AC-9** Given an allocation line, when its contract isn't a sale contract of the sale's product, then `contract_mismatch` (existing message); of another harvest or the sale is sem safra, `contract_harvest_mismatch`; closed, `contract_closed`; removed or of another company, 404. The whole list is refused when one line fails, and the answer names the line (index) [architect for the error shape].
- **AC-10** Given an allocation line, when the sale's buyer is not a buyer of the line's contract (the principal or an additional buyer, `Contract::is_buyer`), then `contract_mismatch`. Two lines may name contracts with different principal buyers as long as the sale's buyer is a buyer of each. See C-2 for #71's equal buyers.
- **AC-11** Given an allocation line whose quantity exceeds the contract's free quantity (`quantity − delivered` without this sale), when saving, then Q-5 decides (refuse, or allow with the "Acima do contrato" mark of #71 Q8).

### Point 4: figures read the allocations

- **AC-12** Given contract 007 with allocations from several sales, when the contract is read, then `delivered` = the sum of its allocations of sales not `Canceled` (`Pending`, `Priced`, `Reverted` count, as today), and a sale contract a fixar's `unpriced_delivered` = its allocations' unpriced quantity. Ticket 832: 007 counts 19.819,8 kg, 008 counts 58.900,2 kg, never 78.720 kg on either.
- **AC-13** Given a contract with at least one allocation, then the contract's terms don't change (`contract_in_use`), it can't be removed, its quantity can't go below `delivered` (`contract_quantity_below_used`), and an additional buyer named by a sale allocated to it can't be removed (`contract_buyer_in_use`), as today with "a sale of the contract".
- **AC-14** Given split sales, when the contracts totals ([contracts, Contracts totals](../../../backend/crates/finance/docs/contracts.md#contracts-totals)), the harvest position's `to_deliver` ([harvest-position](../../../backend/crates/finance/docs/harvest-position.md)) and the receiving capacity's `contracts_to_deliver` ([receiving-capacity](../../../backend/crates/finance/docs/receiving-capacity.md)) are read, then each uses the new `delivered`, through the single `ContractRepository::aggregate`; an equivalence test proves that for sales with one allocation of the whole quantity the figures equal today's.
- **AC-15** Given the harvest position, then `sold` and the average sale price are unchanged by a split (the same grain, the same items' values): the total of a sale's items equals the sum of its allocations' items plus the remainder's.

### Point 5: pricing and titles per allocation

- **AC-16** Given an allocation to a `Fixed` contract, when it is priced, then its item is at the contract's price and it has **its own receivable** to the sale's buyer, due by that contract's modality ([stock-and-pricing, Titles](../../../backend/crates/finance/docs/stock-and-pricing.md#titles): `Term` by its `payment_due_on` or the sale's date plus its `payment_term_days`; `OnDelivery` the sale's date), described `Venda de {produto} em {dd/mm/aaaa} – contrato {número}` [proposal; the description is Q-9], category `GrainSale`. The title's origin (a new `TitleOrigin::SaleAllocation(id)` or the sale with a discriminator) is [architect].
- **AC-17** Given an allocation to a `ToBeFixed` contract, when it is priced, then its items take quantity from **that contract's** fixations, oldest `fixed_on` first, and their values join those fixations' receivables, as today; what no fixation covers stays unpriced and is priced by a later fixation of that contract, oldest sale first. A fixation's free quantity counts the items of allocations of sales not canceled.
- **AC-18** Given a sale with allocations to contracts with different terms, then each allocation's receivable keeps its own due date and price; nothing is averaged. Ticket 832 [illustrative terms]: see Examples.

### Point 6: commission

- **AC-19** Given an allocation to a contract with a current brokerage, when it is saved, then the commission is earned **per allocation** (`PerSack` on the allocation's quantity; `Percentage` on its value, `Pending` until priced; `Fixed` unchanged, per brokerage), `earned_on` = the sale's `sold_on`. When an allocation is removed or its quantity changes, its commission is `Canceled` (or revalued) and leaves the brokerage's payable; when that payable has a settlement, the change is refused (`title_has_settlements`), the same rule as "a pending sale moved off a brokered contract" ([brokerage, Commissions](../../../backend/crates/finance/docs/brokerage.md#commissions)). The commission's origin (allocation id) and the unique index are [architect].

### Barter, fiscal, and several buyers (follow the allocation)

- **AC-20** Given an allocation to a contract with a barter part, when its receivable is generated, then the offset runs on **that receivable** up to the barter left of that contract (same `Offset::plan`); reversing the allocation reverses its offsets first.
- **AC-21** Given a sale with several allocations, when `fiscal` reads it (`find_sales`), then the items are the allocations' items, the installments are those of all its allocations' receivables (or fixations), and `contract_buyer_ids` is the buyers common to every allocated contract [proposal]; the NF-e stays **one per sale** (Q-8).

### Point 7: migration

- **AC-22** Given production, when the release runs, then every sale with `contract_id` set becomes one allocation to that contract for the sale's whole quantity, with its items, receivable, commission and offsets linked to it, and **no figure changes**: every contract's `delivered`, `fixed`, `unpriced_delivered`, every title's amount and due date, every commission's value and the contracts totals are equal before and after (a dry-run report compares them and is shown to the user before "pode aplicar", per the directive of 2026-11-26). Whether `sales.contract_id` stays readable during a transition or goes is [architect]; dropping it is a narrowing of production data and needs the user's explicit approval ([production-data](../../../backend/docs/production-data.md)).

### Point 8: API and assistant

- **AC-23** Given a sale, when the client sends the whole list of allocations (`PUT /sales/{id}/allocations` or equivalent, [architect]), then it replaces the set **atomically**: every line is validated together (AC-2 to AC-11), and either all apply, with their pricing, titles, commissions and offsets, or nothing does. The request carries the sale's `version`; a stale one is 409 `conflict`. An empty list removes every allocation. Permission: Q-2.
- **AC-24** Given a sale, when read, then it carries `allocations[]` (`id`, `contract_id`, `contract_number`, `contract_pricing`, `contract_price_per_sack`, `contract_payment_modality`, `quantity`, `value`, its receivable's `title_*` and its `commission` only with `commission:read`) and `unallocated_quantity`. `GET /sales?contract_id=` lists the sales with an allocation to that contract. The fate of the flat `contract_*` fields is [architect].
- **AC-25** Given the assistant with a member who has the permission, when asked to split a ticket, then it builds a `preview_write` showing per line the contract number, the quantity (kg and sc), the price, the due date, the unallocated remainder, and the warnings (AC-11); `apply_confirmed` applies exactly the previewed list, or refuses when the sale changed since (its version). Its class is the same as the existing sale update tool's.

### Point 9: the screens

- **AC-26** (Export and audit) Given a company export, then `financeiro/alocacoes_das_vendas.csv` lists the allocations (ids only for partners); every allocation save writes one audit record `finance.sale.allocations` with the list before and after, subjects the sale's buyer and each contract's buyers. A company purge deletes the rows; a partner purge keeps them (ids, history).
- **AC-27** Given the sale screen, when the user opens "Dividir entre contratos", then each line has the contract (only those AC-9/AC-10 allow, showing number, price, free quantity) and the quantity; the screen shows live "Alocado {a} de {q} · Não alocado {r}" in the unit of Q-1, and **Salvar** is disabled while the sum passes the ticket ("A soma passa do peso do ticket em {x} kg."). The ux-ui-designer specifies the screen.
- **AC-28** Given a contract screen, when the user chooses "Alocar ticket", then they pick an existing sale of the contract's product and harvest, of one of its buyers, with an unallocated remainder (or already partly in this contract), and type the quantity for this contract; it **edits** that sale's allocation list (AC-23), never creates a sale (sales come only from stock exits) [proposal, Q-4].

### Point 10: no silent edit

- **AC-29** Given a sale none of whose allocations' receivables (and fixations' receivables it feeds) has a settlement or an offset, and with no NF-e `Processing` or `Authorized`, when its allocations change, then the old allocations end and the new ones start in one transaction; the ended ones are kept as history (who, when, before/after), titles and commissions are rebuilt. This changes today's rule that a priced sale's contract never changes (`sale_not_pending`): Q-6.
- **AC-30** Given a sale with a settlement or offset on a receivable it feeds, or with an NF-e `Processing` or `Authorized`, when its allocations are changed directly, then the change is refused: code `sale_allocation_locked`, "Esta venda já tem nota emitida ou recebimento baixado. Use a correção de alocação." and the change goes through the correction flow of Q-7.

## Examples

**Ticket 832** [request for the quantities; illustrative prices and terms]. Buyer Cerealista X, Soja 2025/26. Contract 007: `Fixed` R$ 120,00, `OnDelivery`, no broker. Contract 008: `Fixed` R$ 122,00, `Term` 30 days, broker at R$ 0,10 per saca. Ticket 832, sold on 05/03/2026, 78.720 kg (1.312 sc).

| Line | Contract | kg | sc | Value | Receivable due | Commission |
|---|---|---|---|---|---|---|
| 1 | 007 | 19.819,8 | 330,33 | R$ 39.639,60 | 05/03/2026 | – |
| 2 | 008 | 58.900,2 | 981,67 | R$ 119.763,74 | 04/04/2026 | R$ 98,17 |
| | not allocated | 0 | 0 | | | |

Contract 007 `delivered` +19.819,8 kg, 008 +58.900,2 kg; two receivables, one NF-e for the ticket with the two items and the two due dates (Q-8). Saving 007 = 19.819,8 and 008 = 60.000 is refused (79.819,8 > 78.720, AC-5).

**Ticket 876** [request: three contracts; all numbers illustrative, the real split is asked in Q-13]. 60.000 kg (1.000 sc). Contract 008 has 12.000 kg free, 009 is `Fixed` R$ 121,00, 010 is `ToBeFixed` with one fixation of 300 sc at R$ 125,00 with 200 sc free.

| Line | Contract | kg | sc | Priced |
|---|---|---|---|---|
| 1 | 008 | 12.000 | 200 | R$ 122,00, own receivable |
| 2 | 009 | 30.000 | 500 | R$ 121,00, own receivable |
| 3 | 010 | 18.000 | 300 | 200 sc at R$ 125,00 into the fixation's receivable; 100 sc unpriced until 010's next fixation |

The sale is not fully priced while 100 sc wait for a fixation, so no NF-e yet ([fiscal pending](../../../backend/crates/fiscal/docs/pending.md), item 3, unchanged).

**Unallocated remainder** [illustrative]. Ticket of 30.000 kg; 20.000 kg to contract 008; the screen shows "Não alocado: 10.000 kg (166,67 sc)"; the remainder's price is Q-3.

## Out of scope

- Purchases split across purchase contracts (a purchase is registered against one contract; the user asked sales only).
- Splitting a sale between buyers (one sale keeps one buyer; the NF-e recipient choice is #71).
- Changing how contract links, coverage and margin are computed (they never read sales).
- The NF-e correction itself (complementary or return note): fiscal, with the accountant.
- Schema, migration mechanics, title and commission origins: the Architect's proposal.

## Proposed slices [proposal]

1. Backend: allocations model, migration (AC-22), figures (AC-12 to AC-15), atomic replace for sales without settlements or notes (AC-1 to AC-11, AC-23, AC-24, AC-29), titles and commissions per allocation (AC-16 to AC-19), export and audit (AC-26). AC-30 refuses the locked case.
2. Frontend: the split on the sale screen and on the contract screen (AC-27, AC-28).
3. Barter and fiscal follow-ups (AC-20, AC-21) and the assistant (AC-25).
4. The correction flow (Q-7), once decided.

Each is more than a day; the Maestro splits slice 1 by the Architect's plan.

## Contradictions

- **C-1 (request vs docs):** point 4 says covered/uncovered and margins read `sale.contract_id`. They don't: they come from the contract links and the contract's price ([contracts, ContractLink](../../../backend/crates/finance/docs/contracts.md#contractlink)); a split changes none of them. Only `delivered`, `unpriced_delivered`, the remainders built on them, commissions, receivables and offsets follow the sales.
- **C-2 (request vs #71 decisions):** point 3 speaks of "additional buyers"; the built slice 1 of #71 has a principal plus additional buyers, but the user decided on 2026-11-10 that every buyer of a contract is equal and that a fixed-price multi-buyer contract's receivable is "CNPJ a definir" until the NF-e ([decisions](../../delivery/decisions.md), 2026-11-10; [sale-contract-several-buyers](sale-contract-several-buyers.md)). With several allocations, one sale may feed receivables of several contracts, each "CNPJ a definir"; the NF-e then names one CNPJ for all of them. Q-10.
- **C-3 (with #71 PO reading of Q8):** "moving a PRICED sale to another contract does not exist today and is not promised". AC-29 makes it exist. Q-6.
- **C-4 (with the directive's R5, FIFO by safra):** R5 splits an outbound withdrawal into one movement line per safra. If it ever applies to the company's own exits, one ticket could carry two harvests, while a sale has one `harvest_id` and each allocation must match its contract's harvest. To confirm with the Architect: today a sale is one harvest.
- **C-5 (contracts doc):** "A contract's remainder ... a sale whose grain left from another harvest is fixed in inventory": unchanged, but the doc's sentence "Only purchases and sales of the contract's harvest are allocated to it" must later say "allocations".

## Questions for the user

Each with options and my recommendation.

- **Q-1 Unit on the split screen.** (a) kg, with the sacas shown beside each line and in the totals; (b) sacas with 2 decimals. Recommendation **(a)**: the ticket's weight is in kg and ticket 832's split (19.819,8 / 58.900,2) is given in kg; sacas to 2 places can't express every 0,1 kg, so the sum would miss the ticket by grams.
- **Q-2 Who may split.** (a) the existing `sale:update` (already sets a sale's contract); (b) a new permission "Alocar vendas em contratos". Recommendation **(a)** for the direct split; the correction after a note or a payment (Q-7) only for the owner or `sale:update` together with `settlement:delete` [proposal]. From the contract screen the user also needs `contract:read`.
- **Q-3 The unallocated remainder.** (a) the remainder needs a typed price ("preço avulso") to be priced; until then the sale stays `Pending`, the allocated lines already priced get their receivables; (b) the remainder stays unpriced and the sale can't be `Priced` (no NF-e) until it is allocated or priced; (c) the remainder is ignored for the status. Recommendation **(a)**: each allocation has its own receivable as soon as it is priced, the remainder is priced like a sale without contract today, the sale is `Priced` (NF-e allowed) only when every kg has a price. Visible as "Não alocado" on the sale, a filter in the sales list (AC-7) and a "Vendas sem contrato" figure per safra.
- **Q-4 The contract screen.** (a) it edits an existing sale's allocations (picks the ticket, types this contract's quantity); (b) it creates a sale. Recommendation **(a)**: sales come only from stock exits; creating one would duplicate the grain.
- **Q-5 An allocation above the contract's free quantity.** (a) allowed with a warning and the "Acima do contrato" mark (as #71 Q8, "no tolerance, any excess is marked"); (b) refused. Recommendation **(a)**, consistent with Q8; the screen warns before saving.
- **Q-6 Changing allocations of a priced sale without note or payment.** Today a priced sale's contract never changes. (a) allowed directly, the titles and commissions rebuilt, the old allocations kept as history (AC-29); (b) only through the correction flow. Recommendation **(a)**: before a note or payment nothing has left the company; the history keeps the trail.
- **Q-7 The correction flow (note issued or receivable paid).** (a) refused until the user reverses the payments (estorno) and cancels the note, then a direct change (AC-29); no new record type; (b) a "Correção de alocação" record that ends the old allocations, keeps their paid receivables as `Reverted` for manual settlement and opens new ones, without cancelling the note; (c) as (b), allowed only when the note's total doesn't change (contracts at the same price). Recommendation **(a)** now, simple and fully auditable with what exists; (b) later if real cases need it. Note: an NF-e can be cancelled at SEFAZ only within its window; after it, the accountant decides (complementary or return note).
- **Q-8 NF-e for a split ticket.** (a) one NF-e per sale (per ticket), with one item per allocation and the duplicatas of every allocation's receivable; (b) one NF-e per allocation. Recommendation **(a)**: one truck, one note; to confirm with the accountant whether the note's additional info should name the contracts.
- **Q-9 Receivable description.** (a) `Venda de {produto} em {dd/mm/aaaa} – contrato {número}`; (b) keep today's text. Recommendation **(a)**: two receivables of the same ticket and date must be told apart.
- **Q-10 Several buyers (#71).** A sale is allocated to a contract when its buyer is one of the contract's buyers; with equal buyers and "CNPJ a definir", the NF-e's chosen CNPJ owns every receivable of that sale. (a) the NF-e may only name a CNPJ that is a buyer of every contract the sale is allocated to; (b) any buyer of any of them. Recommendation **(a)**.
- **Q-11 Sales to a producer** (the grain he buys to withdraw, a `Sale` transfer at the lousa). (a) never allocated to contracts; (b) as any sale. Recommendation **(a)**: they are priced at the lousa plus the markup, not by contract.
- **Q-12 Line limit.** At most how many contracts per sale? Recommendation **10**.
- **Q-13 Ticket 876.** Please give its real split (contracts and kg), to replace the illustrative example and to use as an acceptance test with ticket 832.

## Depends on

- The Software Architect's proposal (alarch): schema, migration, `contract_id`'s transition, title and commission origins, the `find_sales` change for `fiscal`, the error shape per line. This spec doesn't decide them.
- #71 (sale contract with several buyers): C-2, Q-10.
- The accountant for Q-7 (after the cancel window) and Q-8.
