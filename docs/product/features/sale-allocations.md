# Sale allocated across several contracts (one ticket, several sale contracts)

**Status:** **ready** for the rules the user decided on 2026-12-01 12:12 ([decisions](../../delivery/decisions.md), entries "sale allocated across several contracts" and "numbering note"); Q-9 (b), Q-10 (a), the screen texts, and Q-1 in part decided on 2026-12-01 17:40 (AC-6a, AC-31a, AC-32a, AC-34 to AC-39); contracts 015 and 006 decided 18:20 as partner-contract cases, reclassified out of the company contracts by [ADR 0038](../../adr/0038-producer-own-sales.md) (built later; AC-34); nothing open blocks B1 to B4; on 2026-12-11 the user added the suggestion in contract order (AC-27a), the note basis per part (AC-21 to AC-21c, which need the Architect in `fiscal` before B5, F-1 below), kept AC-11 (#127 Q-14) and removed the Marco Filho settlement (AC-34); on 2026-12-12 the user decided the titles filter "Venda" (AC-24a), the producer sales out of "Com saldo não alocado" (AC-7), the suggestion's permission (AC-27c), no automatic flow of freed fixation quantity (AC-41, backlog #132) and the price edit that undoes splits (AC-40); the commission follows its part's receivable (AC-33a, Q-19), and in the evening the "Estornado" receivable, the broker debit proposed for confirmation, the audited broker payable, one active title per origin and the list "Vendas estornadas com recebimento" (AC-33a to AC-33e; backlog #135 right after B4, #136 append-only settlement reversals) · **Part 1 / part 2:** part 1 is ADR 0037 B1 (schema, shared code, backfill; no behaviour) and S0-D, on main; part 2 is B2 to B6 and F1 to F3 · **Purchase side:** [purchase-split](purchase-split.md) (#130), right after part 2 · **Backlog:** #121 · **Design:** [ADR 0037](../../adr/0037-sale-allocations.md) (the Software Architect; schema, migration, title and commission origins, API shape, slices) · **Track:** Full (money, titles, commissions, migration) · **Modules:** `finance` (sales, contracts, fixations, titles, commissions, barter offsets, reports, export, audit), `fiscal` (reads the sale and its receivables for the NF-e), `mcp` (assistant preview/apply), frontend (sale screen, contract screen, sales list) · **Company kinds:** both (sale contracts and sales are both kinds', see [company-kinds](../../../backend/crates/finance/docs/company-kinds.md)) · **Input:** the user's request of 2026-12-01 (points 1 to 10).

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
- **AC-6** Given A ≤ Q, then the sale carries `unallocated_quantity` = Q − A, shown "Não alocado: {kg} kg ({sc} sc)", or "Alocada" at 0 (also in the split editor's summary: Maestro, 2026-12-01, reversible, for consistency with AC-6a).
- **AC-6a** (screen texts, approved 2026-12-01 17:40) The sale's allocation status reads "Alocada" (`unallocated_quantity` 0), "Parcialmente alocada" (some allocation and a remainder above 0), "Não alocada" (no active allocation), and "Acima do contrato" (an allocation confirmed above its contract's quantity, AC-11); the rest of the texts as designed (agent/des121 8d9dfd5d).
- **AC-7** Given the sales list, when filtered by "Com saldo não alocado" (`unallocated=true`), then only sales with `unallocated_quantity > 0`, not `Canceled`, **and not sales to a producer** (`movement_kind` `transfer`, never split: AC-11b) are listed (user, 2026-12-12). Sales to producers stay reachable through their own filter, "Vendas a produtores" (`GET /sales?movement_kind=transfer`; name proposed, the filter **does not exist yet** in the module docs or the list's screen spec: [finance, Purchase and Sale](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#purchase-and-sale), F-4).
- **AC-8** (decision 1) Given a remainder above 0, then it has **no receivable** until it is allocated or priced by hand ("venda avulsa": `remainder_price_per_sack`), which makes one item and one receivable `Venda de {produto} em {dd/mm/aaaa}`, due on `sold_on`. While any part of the sale has no price the sale stays `Pending` and **the ticket can't be invoiced** on the "Por ticket" basis (AC-21); the screen says "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado." On the "Por sacas" basis a priced part may be invoiced alone (AC-21a).

### Point 3: what may be allocated

- **AC-9** Given a line whose contract isn't a sale contract of the sale's product, then `contract_mismatch`; of another harvest or a sale sem safra, `contract_harvest_mismatch`; closed, `contract_closed` (a line kept unchanged on a contract closed since is not re-checked); removed or of another company, 404. One failing line refuses the whole list.
- **AC-10** Given a line, when the sale's buyer is not a buyer of its contract (`Contract::is_buyer`), then `contract_mismatch`. A buyer change on a sale with allocations re-checks every allocated contract.
- **AC-11** (decision 4) Given a line above the contract's remaining quantity (`quantity − delivered` without this sale), then the screen warns "O contrato {número} fica {kg} kg ({sc} sc) acima da quantidade contratada." and saves only after the user confirms; the contract is marked "Acima do contrato". Without the confirmation the API refuses; the confirmation field is in ADR 0037's API. Kept by the user on 2026-12-11 (#127 Q-14); the split editor also suggests sending the excess to the next contract in order (AC-27a). The same warning and confirmation apply to the `PATCH /sales/{id}` shortcut with `contract_id` (one allocation of the whole quantity, AC-23): without the confirmation it is refused as the PUT is (user, 2026-12-11; applied by the Maestro in B4).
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
- **AC-41** (user, 2026-12-12; [stock and pricing, Later](../../../backend/crates/finance/docs/stock-and-pricing.md#later)) Given an allocation to a `ToBeFixed` contract that ends (replaced, corrected, or its sale reversed or canceled), then the fixation quantity its items took becomes that fixation's free quantity again and **stays free**: it never flows by itself to another sale's unpriced items; those are priced only by the events of "Later" (a new fixation, the user's own change). A suggestion with manual confirmation is backlog #132, not this feature.

### Point 6: commission

- **AC-19** Given an allocation to a contract with a current brokerage, then the commission is earned per allocation (`PerSack` on its quantity at once; `Percentage` on its value once priced; `Fixed` per brokerage, unchanged), `earned_on` = `sold_on`. Ending or changing the allocation cancels its commission and takes it off the payable; when that payable has a settlement the change is refused, `title_has_settlements` (decision 5, today's rule).

### Barter, fiscal, several buyers

- **AC-20** Given an allocation to a contract with a barter part, then the offset runs on that allocation's receivable only, up to that contract's barter left; ending the allocation reverses its offsets first.
- **AC-21** (decisions 12, 13; user 2026-12-11) Given a sale with several allocations, then its notes follow one of two bases, chosen per ticket: **"Por ticket"**: `fiscal` issues **one NF-e for the whole ticket** (the sale): one item per price, the duplicatas from every receivable of the sale; the note's recipient must be a buyer of **every** contract the sale is allocated to (`contract_buyer_ids` is the intersection); the ticket must be wholly priced (AC-8).
- **AC-21a** (user 2026-12-11) **"Por sacas"**: one NF-e per part (each allocation, and the priced remainder "venda avulsa" as its own part), with that part's quantity and price as its items, the duplicatas from that part's receivable (for a `ToBeFixed` part, only once priced, [fiscal Pending](../../../backend/crates/fiscal/docs/pending.md) 3), and a recipient who is a buyer of that part's contract (the sale's buyer for the remainder). A priced part may be invoiced while another is not.
- **AC-21b** (user 2026-12-11) Given any part of a split ticket, then the sale (ticket) screen and the contract screen show, per part, its note and its basis: "NF {número} · por sacas", "NF {número} · por ticket", or "Sem nota". No part is ever covered by two live notes, nor left ambiguous: a ticket has one basis (a note "por ticket" covers every part, so a part can't also have its own); the basis is set by the first note issued and is free again only when every note of the ticket is canceled. Example: ticket 832 "por sacas": 007/2026 "NF 1201 · por sacas", 008/2026 "Sem nota"; "por ticket": both "NF 1201 · por ticket".
- **AC-21c** (follows from AC-21b) Given an authorized note, then the locks of AC-30, AC-32 and AC-32a apply to the parts it covers: on "Por ticket", every part; on "Por sacas", only that part's allocation (the other parts change as AC-29). A change that would move quantity into or out of a part covered by an authorized note is refused as AC-32 says.

### Point 7: migration

- **AC-22** Given production, when the release runs, then every sale with `contract_id` becomes one allocation of its whole quantity to that contract, with its items, receivable, commission and offsets pointing to it, and **no figure changes**: each contract's `delivered`, `fixed`, `unpriced_delivered`, every title's amount, due date and settlements, every commission's value and the contracts totals are equal before and after (the migration's checks abort it otherwise; ADR 0037 D3). `sales.contract_id` stays as a mirror, written only from the allocations, read by no rule, and is dropped in a later release only with the user's explicit approval (decision 7).

### Point 8: API and assistant

- **AC-23** Given a sale, when the client sends the whole list (`PUT /sales/{id}/allocations` with the sale's `version`), then it replaces the active list atomically: all lines validated together (AC-1 to AC-11b), and either all apply with their pricing, titles, commissions and offsets, or nothing does. A stale version is 409 `conflict`; `[]` removes every allocation. Permission: owner or `sale:update` (decision 8). `PATCH /sales/{id}` with `contract_id` stays as "one allocation of the whole quantity", only while the sale is `Pending` (ADR 0037 D6), with AC-9 to AC-11b's checks, AC-11's confirmation included.
- **AC-24** Given a sale, when read, then it carries `allocations[]` (contract number, buyer, pricing, quantity, value, unpriced quantity, its receivable's `title_*`, its `commission` only with `commission:read`) and `unallocated_quantity`; `GET /sales?contract_id=` lists the sales with an active allocation to it.
- **AC-24a** (user, 2026-12-12; [finance, Titles routes](../../../backend/crates/finance/docs/titles-and-settlements.md#routes)) Given the titles list filtered by origin "Venda" (`origin=sale`), then it lists the receivables of origin `sale` **and** of the split parts (origin `sale_allocation`); each `sale_allocation` row shows its part's contract ("Contrato {número}") and the buyer it is charged to (the title's partner: the sale's buyer, or the note's recipient after ADR 0012 slice 2). Example: ticket 832 gives two rows, "Contrato 007/2026" and "Contrato 008/2026", both with the sale's buyer.
- **AC-25** Given the assistant with a member who has `sale:update`, when asked to split a ticket, then `preview_write` shows "Venda do ticket {código} ({sc} sc): contrato {nº} → {sc} sc a R$ {preço}; …; sem contrato: {sc} sc", the receivables created or removed, the commissions undone, the "Acima do contrato" warnings and, for a correction, its reason; `apply_confirmed` applies exactly that list or refuses when the sale changed since.

### Point 9: the screens

- **AC-26** Given a company export, then `financeiro/alocacoes_das_vendas.csv` lists every allocation, ended ones included; each save writes an audit record with the list before and after (a correction with its reason), subjects the sale's buyer and the contracts' buyers. A company purge deletes the rows; a partner purge keeps them. The export's label reads "Alocação de vendas" when it covers several sales, otherwise "Alocação de venda" (approved by the user, 2026-12-12; the screen that shows this label is not named in the docs, F-6).
- **AC-27** Given the sale screen, when the user opens "Dividir entre contratos", then each line has a contract (only those AC-9 to AC-10 allow, with number, price and free quantity) and a quantity in kg with the sacas beside; the screen shows live "Alocado {kg} kg ({sc} sc) de {kg} kg · Não alocado {kg} kg ({sc} sc)", and **Salvar** is disabled while the sum passes the ticket: "A soma passa do peso do ticket em {kg} kg."
- **AC-27a** (user 2026-12-11) Given a sale to split, when the split editor opens (or "Dividir ticket" from a contract), then it **suggests** filling the buyer's open sale contracts of the sale's product and harvest in order, oldest first: by `delivery_from`, ties by the contract's registration (`created_at`) (Q-17, user 2026-12-11), each up to its remaining quantity (`quantity − delivered`) before the next, the rest left "Não alocado" when no contract is left; the user may change every line before **Salvar**, and nothing is saved by the suggestion. Example [the user's]: contracts A (1.000 sc, 900 sc delivered) and B (1.000 sc, nothing delivered), a ticket of 400 sc → A 100 sc, B 300 sc.
- **AC-27b** (Q-18, user 2026-12-11) Given a contract whose `delivered` reaches its quantity, then it is flagged "Contrato completo" and stays open: closing it is the user's act (`close`, [contracts](../../../backend/crates/finance/docs/contracts.md#contract)). A "Contrato completo" contract is **never suggested** in a later split (AC-27a); it receives sacas only when the user deliberately sends an excess to it, under AC-11's warning and confirmation ("Acima do contrato"). In the example, A after the 400 sc ticket is "Contrato completo", and a next ticket's suggestion starts at B. A reversal or correction that brings `delivered` below the quantity removes the flag.
- **AC-27c** (user, 2026-12-12; [finance, Allocations](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md#allocations-of-a-sale)) Given `GET /sales/{id}/allocation-suggestion`, then it answers only to an owner or a member with **both** `sale:read` and `contract:read` (the candidates are sale contracts: number, price, terms, remaining quantity); a member with `sale:read` only gets 403, and the split editor opens without the suggestion (every line typed by hand).
- **AC-28** (decision 10) Given a contract screen, when the user chooses "Dividir ticket", then they pick an existing sale of the contract's product and harvest, of one of its buyers, and type this contract's quantity; it edits that sale's allocation list (the same PUT), never creates a sale.

### Point 10: no silent edit

- **AC-29** (decision 6) Given a priced sale with no settlement or offset on any receivable it feeds and no authorized NF-e, when its allocations change, then the changed allocations end (`replaced`), new ones start, their titles and commissions are redone, in one transaction, audited.
- **AC-30** Given a change touching an allocation whose receivable (or a fixation receivable its items feed) has a settlement or an offset, or a sale with an authorized NF-e, then the request must carry a reason (`correction.note`), else `sale_allocation_locked`, "Esta venda já tem nota ou recebimento: corrija a alocação informando o motivo."
- **AC-31** (decision 2) Given a touched receivable with a settlement, then the change is refused, `title_has_settlements`, until the user reverses the settlement; the split screen says "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão." (approved 2026-12-01 17:40).
- **AC-31a** (Q-9 (b), decided 2026-12-01 17:40) Given an allocation to a `ToBeFixed` contract whose items feed a fixation receivable with a settlement (possibly paid for another ticket), then the settlement alone doesn't refuse the change: it is accepted while that fixation receivable stays **at or above what was already settled on it**, and refused with `title_has_settlements` when it would fall below (the rule of the ticket reversal, [stock and pricing, step 5](../../../backend/crates/finance/docs/stock-and-pricing.md)). Example [illustrative]: fixation receivable R$ 100.000,00 with R$ 60.000,00 settled: a correction that takes it to R$ 70.000,00 is accepted; one that takes it to R$ 50.000,00 is refused. Rejected: (a) locked while the fixation receivable has any settlement.
- **AC-32** (decision 3) Given an authorized NF-e, then the correction is accepted only when the sale's total value doesn't change; otherwise `sale_invoiced_value_change`, "A nota desta venda já foi autorizada: cancele a nota ou faça a correção fiscal antes de mudar o valor." Accepted, the old allocations end `corrected` with the reason and the new ones start.
- **AC-32a** (Q-10 (a), decided 2026-12-01 17:40) Given an authorized NF-e and a correction that keeps the total value, when the set of installments `(due date, amount)` of the sale's receivables would change (e.g. the new contract has another due date or term), then it is refused, `sale_invoiced_terms_change`, "A nota desta venda já foi autorizada: as parcelas não podem mudar. Cancele a nota ou faça a correção fiscal antes."; the note's duplicatas and the receivables always agree. Rejected: (b) letting the receivables differ from the duplicatas.
- **AC-33** Given a ticket's reversal (estorno do movimento), then today's rule applies per allocation: unsettled titles removed, settled ones stay and the sale becomes `Reverted`; the allocations stay as history, and the sale's status decides what each contract counts.
- **AC-33a** (Q-19 and the evening answers, user 2026-12-12: a commission follows its part's receivable; [brokerage, Commissions](../../../backend/crates/finance/docs/brokerage.md#commissions), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md)) Given a part leaving a split (ended by a change of the split, AC-29, or losing its receivable in a ticket reversal, AC-33), then each part is judged alone:
  - its receivable becomes **"Estornado"** through a reversal that moves no account, never removed: the original stays visible with who and when;
  - its commission gets a **reversal entry** (the original stays as history), and leaves the broker's payable;
  - a part that keeps its receivable keeps its commission.
  Example [illustrative]: ticket 832 reversed with 007/2026's receivable settled and 008/2026's open: 008's receivable is "Estornado" and its R$ 98,17 commission reversed; 007's receivable and commission stay.
- **AC-33b** (user, 2026-12-12) Given a commission already paid to the broker (its brokerage payable settled), when its part loses its receivable in a ticket reversal, then the system **proposes** a debit of the broker of that amount, to offset his next payment; the debit exists only once the user confirms it, never applied automatically. A paid commission still **refuses** any change of the split (AC-19, `title_has_settlements`), so a change of the split never reaches this case.
- **AC-33c** (user, 2026-12-12; [brokerage, The payable](../../../backend/crates/finance/docs/brokerage.md#the-payable)) Given a broker's payable that grows or shrinks with its commissions, then it may be updated in place (it need not be insert-only), and every change is audited with who, when, the old value and the new value.
- **AC-33d** (user, 2026-12-12; [titles and settlements, Tables](../../../backend/crates/finance/docs/titles-and-settlements.md#tables)) Given any origin (a part, a sale's remainder, a fixation, a brokerage), then at most **one active title** (not reversed, not removed) exists for it at any time, enforced by the database (a partial unique index or equivalent): a part relaunched after its receivable was "Estornado" gets a new title only once the old one is reversed; no double billing.
- **AC-33e** (user, 2026-12-12; backlog #135, right after B4) Given sales reversed (estorno do movimento) with a part that kept a settled receivable, then an owner, or a member with `sale:update`, sees them in the list **"Vendas estornadas com recebimento"** (sale, part's contract, buyer, amount received), and resolves each one by choosing: **"Relançar a venda"** (the grain really went: the sale is registered again and the receivable stays with it), **"Deixar como crédito do comprador"**, or **"Devolver ao comprador"**; the last two reverse that part's commission (AC-33a, AC-33b for one already paid). Nothing is resolved automatically; each choice is audited. How many such sales exist today is answered by the dry run (DR-16). (List and option texts proposed; permission proposed.)
- **AC-40** (user, 2026-12-12) Given a sale with active allocations, when the user starts a price edit that would end them (the sale priced as a whole instead of by its contracts), then before anything is saved the screen warns and lists every split undone, one line per part: "Mudar o preço desfaz a divisão desta venda entre contratos:" then "Contrato {número}: {kg} kg ({sc} sc)" per part, and saves only after the user confirms ("Desfazer a divisão e mudar o preço"). When any part has a settlement (or offset) on a receivable it feeds, or is covered by an authorized NF-e (AC-21c), the edit is **blocked**, not warned: "Não é possível mudar o preço: a parte do contrato {número} já tem recebimento ou nota autorizada. Estorne as baixas ou cancele a nota antes." (texts proposed). The API refuses the same edit without the confirmation, and always when blocked. Which route makes such an edit is F-5.

### Point 11: a load out of a producer's balance delivered to a company contract's buyer (Q-1, decided in part 2026-12-01 17:40)

Design: [ADR 0037, section 6](../../adr/0037-sale-allocations.md) (option (a), back-to-back). The rules of the conversion live in the module docs once the Architect's design is approved.

- **AC-34** (the cases given, not option (a)) Given the outbound tickets delivered to Hiperagro under contract 015 and to Cevamix under contract 006, then they stay **withdrawals** of the producer (015: Marco; 006: Marco Filho), never converted, with no sale and no allocation; this feature changes neither them nor contracts 015 and 006. Facts given by the user: 015 was Marco's own sale (a sócio) to Hiperagro, his grain stored at the company, no fee charged to him (storage, cleaning, drying, withdrawal), not bought or sold by the company; 006 was sold in Marco Filho's name (contract and invoice) ~~with the company's money, the company's name not being usable~~; superseded 2026-12-11 (the user, confirming the decision of 2026-12-04): the Cevamix deal (CTR2610, which is the company's sale contract 006/2026 in production: Cevamix Nutrição Animal Ltda, milho safrinha 2026, 1.800 sc at R$ 63,00, delivery 26/10 to 25/11, open, 0 delivered, checked read-only) **belongs to Marco Filho, not the Cerealista**, and there is **no settlement** (acerto) between Marco Filho and the Cerealista for it; nothing in production is changed until the user decides. (18:20) Marco and Marco Filho are both sócios in Settings, so both sales are **partner contracts** (ADR 0019): 015 and 006 will be reclassified out of the company's sale contracts by "Reclassificar como venda do produtor" ([ADR 0038](../../adr/0038-producer-own-sales.md), built later; the user approved changing these two production contracts through it; they are not closed meanwhile), their withdrawals linked to the partner contract. ~~The Marco Filho / cerealista settlement for 006 is a manual title linked to that partner contract~~: removed 2026-12-11, no such title (ADR 0038 §3 and [fiscal Pending](../../../backend/crates/fiscal/docs/pending.md) 6 (c) to be updated by their owners, F-3).
- **AC-35** (option (a), kept for future cases) Given a withdrawal out of a producer's balance whose grain the company really bought from him and sold to the buyer of a company sale contract, when a user converts it, then the withdrawal is canceled, a purchase from the producer and a sale to the buyer of the same quantity and harvest are registered, and the sale is allocated by this feature's rules (AC-1 to AC-33). The usecase, its permission, and the `inventory` movements: ADR 0037 section 6 (a), to be designed.
- **AC-36** (QP-2) The purchase is priced as any purchase, chosen at conversion: the lousa of the load's day plus adicional, or the producer's purchase contract.
- **AC-37** (QP-3 and its addition) The converted load pays no withdrawal fee (it is a purchase, not a withdrawal); any discount goes into the purchase price. Drying and cleaning fees already charged at receipt are neither refunded nor charged again.
- **AC-38** (QP-4) The company issues the sale's NF-e to the buyer, as for any sale; direct sale or venda à ordem is the accountant's (see [fiscal Pending](../../../backend/crates/fiscal/docs/pending.md)).
- **AC-39** (QP-5, QP-6) Past loads of option (a) are converted one by one by the conversion, after checking the withdrawal fee was not paid (015 and 006 are not such loads, AC-34). Until the conversion is built, the clerks register the purchase before weighing and post such tickets out of the company's stock (no code).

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

- Purchases split across purchase contracts: its own item, [purchase-split](purchase-split.md) (#130, user 2026-12-11), right after part 2.
- One ticket carrying grain of several owners (#127 Q-15, user 2026-12-11): a separate backlog item, only when a real case shows up.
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
| QP-1 | Hiperagro 015 and Cevamix 006 are not option (a): their tickets stay the producers' withdrawals, not converted (AC-34) | converting them |
| (a) | Option (a) stays for future cases where the company really buys from the producer and sells to the buyer; QP-2, QP-3 (plus: drying and cleaning fees charged at receipt neither refunded nor charged again), QP-5, QP-6 as recommended; QP-4 the company issues the NF-e, direct sale vs venda à ordem to the accountant (AC-35 to AC-39) | — |
| 015/006 | (18:20) Partner-contract cases (Marco and Marco Filho are sócios); reclassification "Reclassificar como venda do produtor" approved, also for the two production contracts, built by ADR 0038; not closed meanwhile; the Cevamix settlement a manual title linked to the partner contract, its form with the accountant (AC-34). Widening the partner contract to any producer ("Venda do produtor") is backlog #122, not now | widening the partner contract now |
| Texts | "Alocada", "Parcialmente alocada", "Não alocada", "Acima do contrato"; "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão."; the rest as designed (AC-6a, AC-31) | — |

## Decisions (2026-12-11)

| # | Decision | Rejected |
|---|---|---|
| Order | The split editor suggests filling contracts in order, oldest first (delivery start, then registration), one up to its quantity before the next; editable before saving (AC-27a); a filled contract is flagged "Contrato completo", never suggested again, closed by the user (AC-27b); the same on the purchase side (#130) | no suggestion; ordering by number; closing automatically |
| Notes | A split ticket's notes are "Por ticket" (one NF-e for the whole ticket) or "Por sacas" (one NF-e per part); every part shows which note covers it and on which basis, never ambiguous (AC-21 to AC-21c); the same on the purchase side (#130). Replaces decision 13's "one note per ticket" as the only basis | one note per ticket only |
| #127 Q-14 | Above the contract: the 2026-12-01 rule stays (AC-11), and the editor suggests the excess to the next contract | refuse above the contract |
| #127 Q-15 | Several owners on one ticket: a separate item, only when a real case shows up | adding it to part 2 |
| 006 | The Cevamix CTR2610 (= 006/2026) deal is Marco Filho's; no settlement between him and the Cerealista (AC-34); the decision of 2026-12-04 wins | the manual settlement title of 2026-12-01 18:20 |

## Decisions (2026-12-12)

| # | Decision | Where |
|---|---|---|
| 3 | The titles filter "Venda" also lists the split parts' receivables (`sale_allocation`), each row with its contract and buyer | AC-24a |
| 6 | "Com saldo não alocado" leaves out sales to producers (never split); they keep their own filter | AC-7, F-4 |
| 7 | Freed fixation quantity never flows by itself to other sales; a suggestion with manual confirmation is a future item | AC-41, backlog #132 |
| 8 | The split suggestion needs `contract:read` besides `sale:read` | AC-27c |
| 9 | Rule (a): a commission follows its part's receivable; a part that loses its receivable in a ticket reversal has receivable and commission reversed (append-only) | AC-33a, F-7 |
| 9 (evening) | A part leaving a split: receivable "Estornado" by a reversal with no bank movement, commission reversal entry; a paid commission becomes a broker debit, always proposed for confirmation; a growing broker payable audited (who, when, old, new); a paid commission keeps blocking split changes; at most one active title per origin, enforced by the database; "Vendas estornadas com recebimento" with relaunch, buyer credit or refund (the last two reverse the commission), may ship right after B4; settlement reversals append-only in principle, planned separately | AC-33a to AC-33e, backlog #135, #136 |
| 10 | A price edit that undoes splits warns and lists them; blocked when a part has a settlement or an authorized note | AC-40, F-5 |
| Copy | Export label "Alocação de vendas" / "Alocação de venda" | AC-26 |
| (12-11) | AC-11's confirmation also on the `PATCH` shortcut | AC-11, AC-23 |

## Conflicts with module docs (2026-12-11, not settled here)

- **F-1** [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md): a note is issued for a `sale_id` (`POST /invoices/issue`), with a unique `sale_id` among notes processing or authorized; "Por sacas" (AC-21a) needs several live notes per sale, one per allocation: the Architect (ADR 0037 D10) before B5. [fiscal Pending](../../../backend/crates/fiscal/docs/pending.md) 6 (a) (one note per split ticket, for the accountant) is answered by the user as AC-21; the CFOP and taxes stay the accountant's.
- **F-2** AC-21c changes AC-32 and AC-32a from "the sale's note" to "the note covering the part".
- **F-3** ADR 0038 §3 and fiscal Pending 6 (c) still hold the Marco Filho settlement title removed in AC-34 (the Architect updates ADR 0038).
- **F-4** (2026-12-12) Decision 6 says producer sales "stay reachable through their own filter", but `GET /sales` has no such filter (filters: `buyer_id`, `product_id`, `harvest_id`, status, period, `contract_id`, `ticket_id`, `movement_id`, `unallocated`) and the sales list screen (`frontend/docs/design/screens/finance/sales.md`) offers none; only the row's origin says "Venda a produtor". Proposed: `movement_kind=transfer`, label "Vendas a produtores" (Architect for the API, designer for the screen).
- **F-5** (2026-12-12) AC-40 assumes a price edit that ends the allocations; ADR 0037 D6 has none: `PATCH /sales/{id}` works only on a `Pending` sale and its `price_per_sack` prices **only the remainder**, and a `Fixed` contract's price can't change while in use (`contract_in_use`). The Architect names the route (e.g. the "Definir o comprador e o preço" dialog's "Preço digitado" on a split sale) and the confirmation field; until then AC-40 binds any path that would end allocations through a price.
- **F-6** (2026-12-12) ADR 0037 §7.1 gives the suggestion "owner or `sale:read`"; AC-27c adds `contract:read` (the Architect updates the ADR; B4 changes if already built). The export label of AC-26 has no screen or file named in the docs.

## Open questions

- **Q-1 (rest)** Decided 2026-12-01 18:20 (Decisions, AC-34); the design and its slices are ADR 0038's.
- ~~The accountant's answer on one NF-e per ticket~~: the user decided both bases on 2026-12-11 (AC-21 to AC-21c); the CFOP and taxes stay the accountant's.
- **NF design approved as designed (user, 2026-12-11):** per sacas or per ticket, never mixed in one ticket; every part shows its NF or "Sem nota" (AC-21b); a sale without a split keeps one NF, as today. F-1 (`fiscal` issuing per allocation) stays with the Architect.
- ~~**Q-17** "Oldest first" by what?~~ Decided 2026-12-11: the delivery start date (`delivery_from`), ties by registration (`created_at`) (AC-27a). Rejected: the number.
- ~~**Q-19** The commission on a reversal that keeps the sale valid~~ Decided 2026-12-12, rule (a): a commission follows its part's receivable (AC-33a); the settled part's fate decided the same evening (AC-33e).
- **F-7** (2026-12-12, for the Architect, folding them into ADR 0037 R2 rev 2 on `agent/adr0037r2`) AC-33a to AC-33d against the docs: (a) AC-29, AC-33, ADR 0037 D7.f and [stock and pricing](../../../backend/crates/finance/docs/stock-and-pricing.md) step 5 **remove** an ended part's or a reversed sale's unsettled titles; AC-33a makes them "Estornado", append-only. (b) [brokerage](../../../backend/crates/finance/docs/brokerage.md#commissions) and ADR 0037 D8 keep a paid commission `Reverted` "for the user to settle by hand"; AC-33b proposes a broker debit. (c) The titles' uniqueness today excludes only removed titles; AC-33d also excludes reversed ones. (d) The commission's status after its reversal entry (`Canceled` today) is the Architect's.
- ~~**Q-18** A contract the split fills to its quantity~~ Decided 2026-12-11: only flagged "Contrato completo", closed by the user; never suggested again; it takes an excess only by the user's choice under AC-11 (AC-27b). Rejected: closed automatically.
