# Sale contract with several buyer CNPJs (one contract, notes to different CNPJs)

**Status:** specified; **blocked** by questions Q1 to Q6 below (the first slice is marked ready only when Q1 to Q3 are answered) · **Backlog:** #71 (proposed number; the Maestro confirms) · **Modules:** `finance` (contracts, sales), frontend; reads by `fiscal` (the note's recipient is the sale's buyer, unchanged) · **Company kinds:** those that have sale contracts · **Input:** the user's request of 2026-11-03: "no contrato de venda, tem que ser possível adicionar mais de uma empresa, porque existem empresas que têm mais de um CNPJ que vão pedir para fazer nota fiscal em diversos, mas é um contrato apenas. Exemplo: Frangos Pioneiro - 25000 / 01A - 10000 / 02B - 17000 / 03C - 8000" · **Rules linked, not copied:** [contracts](../../../backend/crates/finance/docs/contracts.md), [purchases, sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [issuing](../../../backend/crates/fiscal/docs/issuing.md), [contracts-totals](contracts-totals.md), [contract-and-partner-improvements](contract-and-partner-improvements.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Problem

A buyer group (the example: Frangos Pioneiro) buys under **one contract** (one number, one price, one total), but each of its CNPJs wants its own invoice for the part it receives. Today a sale contract has **one** partner (`partner_id`), a sale takes the contract "of the buyer", the invoice's recipient is the sale's buyer and the receivable is generated per sale to that buyer. So the clerk either opens one contract per CNPJ (the group's total, coverage and price are then split across contracts) or issues every note to the contract's CNPJ (the other CNPJs cannot book it).

**Numbers in the example do not add up:** 10.000 + 17.000 + 8.000 = 35.000, the header says 25.000. The Maestro asked the user which is right (Q1). Units are not stated either (I read sacas, as the system's quantity unit).

## What exists (grounded in the docs)

- A contract has one `partner_id` and one `quantity` ([contracts](../../../backend/crates/finance/docs/contracts.md)); totals (#70), coverage (#63) and the harvest position add up **per contract**.
- A sale carries `contract_id` ("a sale contract **of the buyer**") and its buyer; the receivable has the sale as origin (a `ToBeFixed` contract: one receivable per fixation); the NF-e is issued from the sale to the buyer; the assistant issues it through the preview (AC-36).
- A barter part only accepts input purchases whose supplier is the contract's buyer (`barter_supplier_not_buyer`).
- Each CNPJ is, in this system, **a partner** (a partner has one document). So "several companies on one contract" = several partners attached to the contract.

## Recommended model (proposal)

The contract keeps its **principal buyer** (today's `partner_id`: the one on the contract and its number) and gains a list of **additional buyers**, each an existing partner of the company. When a sale under the contract is registered, the clerk **chooses which of the contract's buyers receives it**; from there nothing changes: the note goes to that CNPJ, the receivable is of that CNPJ. The contract's quantity, price, payment terms, fixations, coverage and totals stay **per contract**, so #63, #70 and the harvest position need no change. A per-buyer quantity is an optional **reference split**, not a hard split (Q2).

## Questions to the user (each answerable in one line; recommendation first)

1. **Which total is right in the example: 25.000 or 35.000** (10.000 + 17.000 + 8.000)? And is the unit sacas? *(asked by the Maestro; the spec uses "total = the sum of the parts" if the parts are filled)*
2. **The quantity of each CNPJ: a fixed share, a ceiling, or only information?** Options: (A) information only, the contract total is the only limit, with a warning when a CNPJ receives more than its share **(recommended)**; (B) a hard ceiling per CNPJ (the system refuses to go over); (C) no quantity per CNPJ, only who may receive notes. Trade-off: A fits real life (buyers swap volume among their CNPJs); B is rigid and forces the clerk to edit the contract each time they swap.
3. **Which CNPJs can be on the contract: only ones of the same group (same first 8 digits, the "raiz"), or any partner?** Recommendation: **any partner of the company**, with a note when the root differs ("este CNPJ não é da mesma raiz"), because groups also have unrelated roots (cooperatives, relatives) and the clerk knows who is who.
4. **Sale contracts only, or purchase contracts too?** Recommendation: **sale only** (your request); a producer with several CNPJs on a purchase is a separate case, and the purchase's Funrural/withholding rules depend on the producer.
5. **The invoice: should the system suggest the CNPJ with the largest remaining share, or always ask?** Recommendation: **always ask**; with one buyer on the contract nothing changes and nothing is asked.
6. **The paper contract: print all the CNPJs on the contract (a table with each CNPJ and its quantity), or only the principal?** Recommendation: **all, as a table**, because they all take part in the agreement.

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **Several buyers on a sale contract**, with a list and optional reference quantities (AC-1 to AC-9) | Q1, Q2, Q3; a contract schema delta (Database Architect, through the Maestro) | specified; **blocked by Q1 to Q3** |
| 2 | **A sale under the contract chooses its buyer among the contract's** (registration and update), with receivable and note following the chosen CNPJ (AC-10 to AC-15) | slice 1; Q5 | specified; blocked by slice 1 |
| 3 | **Per-CNPJ view and print**: the contract screen's delivered per CNPJ, and the printed contract's table (AC-16 to AC-19) | slices 1 and 2; #67 for the print; Q6 | specified; blocked by slices 1 and 2 |

## 1. Several buyers on a sale contract

- **AC-1.** Given a sale contract, then it has a **principal buyer** (today's partner) and zero to nine **additional buyers**, each a distinct existing partner of the company; the principal cannot be repeated among them. *(the cap of nine and the wording are my proposal; Q3 decides which partners are allowed)*
- **AC-2.** Given a purchase contract, then it has no additional buyers (Q4 proposal): adding one answers 422 "Só o contrato de venda aceita mais de um comprador."
- **AC-3.** Given additional buyers, then the contract screen and the list show the principal and "+ N" others; the list's partner filter finds the contract by the principal **or** any additional buyer.
- **AC-4.** *(proposal, option A of Q2)* Given a reference quantity typed for a buyer, then it is a positive number of sacas; buyers without one are allowed; when quantities are typed for **all** buyers, their sum must equal the contract's quantity, else 422 "A soma das quantidades dos compradores deve ser igual à quantidade do contrato." (the numbers in the user's example do not satisfy this: Q1).
- **AC-5.** Given a buyer removed from the contract, then it is refused while a not-canceled sale of that buyer is allocated to the contract: "Este comprador já tem entregas neste contrato." The principal cannot be removed this way; changing the principal follows the existing rule for the contract's partner.
- **AC-6.** Given a contract that has a **barter part**, then additional buyers are refused for now (422 "A troca ainda não aceita mais de um comprador."): the barter offsets receivables and payables of one partner ([contracts, Barter](../../../backend/crates/finance/docs/contracts.md)). *(proposal; a later slice if the user needs both)*
- **AC-7.** Given permissions and isolation, then only a member who may change the contract edits the list; every buyer belongs to the contract's company; another company gets 404.
- **AC-8.** Given the audit and personal data, then adding or removing a buyer is audited with the contract, naming the partner ids, never copying the partner's data.
- **AC-9.** Given the existing contracts, then none changes: they have no additional buyers (nothing is lost, no migration of values).

## 2. A sale chooses its buyer among the contract's buyers

- **AC-10.** Given a sale allocated to a contract with additional buyers, then the clerk chooses the buyer among the contract's buyers (the principal by default); a buyer outside the list is refused: "Este comprador não está no contrato." Given a contract with only the principal, then nothing is asked (today's behavior).
- **AC-11.** Given the sale's buyer, then the **invoice recipient** is that buyer, the **receivable** is that buyer's, and the title, the settlement and the buyer's account statement follow it; no title is generated for the principal "on behalf of" another CNPJ. (unchanged rules; the assistant's issue preview shows the chosen buyer: AC-36.)
- **AC-12.** Given the contract's figures, then `delivered`, `fixed`, coverage, margin, the totals (#70) and the harvest position keep adding **per contract**, across all its buyers; nothing is added or duplicated per CNPJ.
- **AC-13.** Given fixations of a `ToBeFixed` sale contract, then they stay on the contract (one price for the group, as the contract has one price); the receivable of a fixation goes to the buyer of the sale items it prices, which is a known gap if a fixation prices items of several CNPJs: **[blocker for ToBeFixed]** Q7 below. *(proposal: slice 2 starts with `Fixed` contracts only and refuses additional buyers on a `ToBeFixed` contract until the user decides.)*
- **AC-14.** Given option A of Q2, then a sale that takes a CNPJ over its reference quantity is accepted and the screen says "Este comprador passou da quantidade prevista." (a warning, not a block); the contract total remains the only hard limit, as today.
- **AC-15.** Given a sale already registered under the contract, then changing its buyer to another of the contract's buyers is allowed only while it is `Pending` (the existing sale rule), never after a note was issued: "Esta venda já tem nota. Cancele a nota antes de trocar o comprador."

## 3. Per-CNPJ view and printing

- **AC-16.** Given the contract screen with several buyers, then it shows for each buyer how much was delivered (sacas) and, when a reference was typed, the reference and the difference; the sum of the buyers' deliveries equals the contract's `delivered`.
- **AC-17.** Given the printed contract (#67), then it lists the principal and the additional buyers with name, document, inscrição estadual and address, and the reference quantity when typed (Q6 proposal); the principal's phone is the only phone printed (as AC-30 of the print).
- **AC-18.** Given a sale contract printed with a single buyer, then the print is unchanged.
- **AC-19.** Given the signed copy (#68), then it is attached to the contract, once, regardless of the number of buyers.

## Out of scope (this round)
- Purchase contracts with several producers' CNPJs; splitting the **price** per CNPJ; one contract-level receivable split across CNPJs by percentage; barter with several buyers; credit limits per CNPJ.

## Pending question for the user (blocks the slice 2 on `ToBeFixed` only)
7. On a contract with the price **a fixar**, a fixation prices deliveries that may go to different CNPJs: should the receivable of each fixation be split by the CNPJ that received the grain? Recommendation: **yes, by the sale's buyer**; to be confirmed with the Software Architect before it is built (the fixation today generates one receivable).
