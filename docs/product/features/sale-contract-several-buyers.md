# Sale contract with several buyer CNPJs (one contract, notes to different CNPJs)

**Status:** user answers of 2026-11-03 recorded; slice 1 **ready**, slices 2 to 4 blocked (Q2 to Q6 and the Software Architect) · **Backlog:** #71 (proposed number; the Maestro confirms) · **Modules:** `finance` (contracts, sales), frontend; reads by `fiscal` (the note's recipient is the sale's buyer, unchanged) · **Company kinds:** those that have sale contracts · **Input:** the user's request of 2026-11-03: "no contrato de venda, tem que ser possível adicionar mais de uma empresa, porque existem empresas que têm mais de um CNPJ que vão pedir para fazer nota fiscal em diversos, mas é um contrato apenas. Exemplo: Frangos Pioneiro - 25000 / 01A - 10000 / 02B - 17000 / 03C - 8000" · **Rules linked, not copied:** [contracts](../../../backend/crates/finance/docs/contracts.md), [purchases, sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [issuing](../../../backend/crates/fiscal/docs/issuing.md), [contracts-totals](contracts-totals.md), [contract-and-partner-improvements](contract-and-partner-improvements.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Problem

A buyer group (the example: Frangos Pioneiro) buys under **one contract** (one number, one price, one total), but each of its CNPJs wants its own invoice for the part it receives. Today a sale contract has **one** partner (`partner_id`), a sale takes the contract "of the buyer", the invoice's recipient is the sale's buyer and the receivable is generated per sale to that buyer. So the clerk either opens one contract per CNPJ (the group's total, coverage and price are then split across contracts) or issues every note to the contract's CNPJ (the other CNPJs cannot book it).

**Numbers in the example do not add up:** 10.000 + 17.000 + 8.000 = 35.000, the header says 25.000 (Q1, still open). Units are not stated (I read sacas).

## What exists (grounded in the docs)

- A contract has one `partner_id` and one `quantity` ([contracts](../../../backend/crates/finance/docs/contracts.md)); totals (#70), coverage (#63) and the harvest position add up **per contract**.
- A sale carries `contract_id` ("a sale contract **of the buyer**") and its buyer; the receivable has the sale as origin (a `ToBeFixed` contract: one receivable per fixation); the NF-e is issued from the sale to the buyer; the assistant issues it through the preview (AC-36).
- A barter part only accepts input purchases whose supplier is the contract's buyer (`barter_supplier_not_buyer`).
- Each CNPJ is, in this system, **a partner** (a partner has one document). So "several companies on one contract" = several partners attached to the contract.

## User decisions (2026-11-03, relayed by the Maestro; logged in `docs/delivery/decisions.md`) [confirmed]

1. **The quantity per CNPJ is not a pre-set split:** it grows over time inside the contract, as each CNPJ receives. So there is **no reference quantity per CNPJ**; the per-CNPJ figure is what was delivered/invoiced to it so far.
2. **Group of CNPJs:** ideally an entity that holds the branches' CNPJs (a group); but **separate partners** (different CNPJ and name, same owner) must also work.
3. **The CNPJ is chosen only when the NF-e is issued**, not when the delivery or sale is registered.
4. **Payment goes through the CNPJ of the note** ("por roda, através daquele CNPJ"). *My reading, to confirm (Q-C): "roda" = one load/trip, so each load is invoiced to and paid by the CNPJ its note names.*
5. **Sale contracts only** for now.

## Recommended model (proposal, after the answers)

The contract keeps its **principal buyer** and gains the **buyers allowed to receive notes** (separate partners; later also a group, slice 4). A delivery/sale is registered under the contract as today, **without choosing a CNPJ**. At **issue** (screen or assistant preview, AC-36) the clerk chooses the note's recipient among the contract's buyers; the invoice, and the receivable that goes with it, belong to that CNPJ. Quantity, price, terms, fixations, coverage (#63), totals (#70) and the harvest position stay **per contract**. Per CNPJ the system only reports what has been invoiced/delivered.

**Open design point for the Software Architect [blocker for slice 2]:** today the receivable is generated when the sale is priced, to the sale's buyer, *before* any note; the user wants the payment to follow the CNPJ chosen at the note. The architect decides how (the receivable is created or re-pointed at issue; what happens if the sale already has settlements; a note canceled or rejected). I specify the outcome only (AC-12 to AC-15).

## Questions still open for the user (short, one line each)

Q1. **Which total is right in the example, 25.000 or 35.000** (10.000 + 17.000 + 8.000)? Sacas? *(still open; no longer affects the rules, since there is no split, but it sets the contract's quantity in the example)*
Q2. **(Q-C)** "Pagamento por roda": do you mean each **load/trip** (one weighing ticket) is invoiced to one CNPJ and paid through it? Can **one note cover several loads**, all to the same CNPJ? *(recommendation: one note per sale, as today)*
Q3. **Group:** when you add a group to the contract, may **any** branch of the group receive notes (recommended), or do you pick the branches one by one?
Q4. **Before the note** (grain delivered, note not issued yet): is it fine that the money owed shows against the **contract's main buyer** until the note names the CNPJ? *(recommendation: yes, and it moves to the CNPJ at issue)*
Q5. **Price a fixar** (fixation prices loads that go to different CNPJs): receivable by CNPJ of each note? *(recommendation: yes; or start with fixed-price contracts only)*
Q6. **Printed contract:** list all allowed CNPJs, or only the main one? *(recommendation: all, as a table, without quantities)*

Answered and no longer asked: any partner or only the same root (answered: both must work), quantity per CNPJ (answered: grows, not preset), when the CNPJ is chosen (answered: at the note), purchase contracts (answered: sale only).

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **Buyers allowed on a sale contract** (separate partners): the list on the contract, the per-CNPJ invoiced figure (AC-1 to AC-9) | a contract schema delta (Database Architect, through the Maestro) | **ready** (decided by the user; Q1 only sets the example) |
| 2 | **The note's recipient chosen at issue**, and the receivable following it (AC-10 to AC-15) | slice 1; the Software Architect's answer on the receivable; Q2, Q4, Q5 | specified; **blocked by Q2, Q4 and the architect** |
| 3 | **Printed contract and per-CNPJ view** (AC-16 to AC-19) | slices 1 and 2; #67 for the print; Q6 | specified; blocked by slices 1 and 2 |
| 4 | **Group of CNPJs** (an entity holding the branches; adding it to a contract allows its branches) (AC-20 to AC-22) | slice 1; a decision on where the group lives (`party`); Q3 | specified; blocked by Q3 and the architect |

## 1. Several buyers on a sale contract

- **AC-1.** Given a sale contract, then it has a **principal buyer** (today's partner) and zero to nine **allowed buyers**, each a distinct existing partner of the company; any partner may be added, whether or not the CNPJ roots match (the screen notes a different root only as information). *(the cap of nine is my proposal)*
- **AC-2.** Given a purchase contract, then it has no additional buyers (Q4 proposal): adding one answers 422 "Só o contrato de venda aceita mais de um comprador."
- **AC-3.** Given additional buyers, then the contract screen and the list show the principal and "+ N" others; the list's partner filter finds the contract by the principal **or** any allowed buyer.
- **AC-4.** Given the contract, then **no quantity is typed per buyer**: the contract's quantity is the only quantity, and each buyer's figure is computed (below, AC-16).
- **AC-5.** Given a buyer removed from the contract, then it is refused while a note not canceled was issued to that buyer under the contract: "Este comprador já tem entregas neste contrato." The principal cannot be removed this way; changing the principal follows the existing rule for the contract's partner.
- **AC-6.** Given a contract that has a **barter part**, then additional buyers are refused for now (422 "A troca ainda não aceita mais de um comprador."): the barter offsets receivables and payables of one partner ([contracts, Barter](../../../backend/crates/finance/docs/contracts.md)). *(proposal; a later slice if the user needs both)*
- **AC-7.** Given permissions and isolation, then only a member who may change the contract edits the list; every buyer belongs to the contract's company; another company gets 404.
- **AC-8.** Given the audit and personal data, then adding or removing a buyer is audited with the contract, naming the partner ids, never copying the partner's data.
- **AC-9.** Given the existing contracts, then none changes: they have no additional buyers (nothing is lost, no migration of values).

## 2. The note's recipient is chosen at issue

- **AC-10.** Given a sale (delivery) under a contract with allowed buyers, then **registering it asks for no CNPJ** and works as today; the CNPJ is asked **only when the note is issued** (screen, or the assistant's preview, AC-36), where the clerk chooses among the principal and the allowed buyers, the principal by default. A buyer outside the contract is refused: "Este comprador não está no contrato." Given a contract with only the principal, nothing is asked.
- **AC-11.** Given the note issued to a chosen CNPJ, then the invoice's recipient is that partner (name, document, inscrição estadual and address of that CNPJ; the recipient rules of [issuing](../../../backend/crates/fiscal/docs/issuing.md) apply to it: an incomplete registry answers `recipient_incomplete` for that CNPJ), and the assistant's preview shows the chosen CNPJ before the confirmation.
- **AC-12.** Given the payment, then the money owed for that sale **belongs to the CNPJ named by its note** (user decision 4): the title, its settlements and that CNPJ's account statement follow it. Until a note is issued, it shows against the contract's principal buyer (Q4, proposal). *(How is for the Software Architect, including a sale that already has settlements, and a note rejected or canceled: the receivable goes back to the principal; nothing is paid twice.)*
- **AC-13.** Given a sale whose note was canceled or rejected, then the clerk may issue again to **another** allowed CNPJ; given a note `Authorized`, the recipient cannot be changed (cancel first, by the existing rules).
- **AC-14.** Given the contract's figures, then `delivered`, `fixed`, coverage, margin, the totals (#70) and the harvest position keep adding **per contract**, across all buyers; nothing is added or duplicated per CNPJ.
- **AC-15.** Given fixations of a `ToBeFixed` contract, then they stay on the contract (one price); the receivable of a fixation follows the CNPJ of the notes of the loads it prices (Q5); until the user answers, additional buyers are refused on a `ToBeFixed` contract.

## 3. Per-CNPJ view and printing

- **AC-16.** Given the contract screen with several buyers, then it shows for each buyer how much was **invoiced** to it so far (sacas, from the notes not canceled) and, separately, "Sem nota" for what was delivered with no note yet; the buyers' figures plus "Sem nota" equal the contract's `delivered`. The figure grows over time, with no target.
- **AC-17.** Given the printed contract (#67), then it lists the principal and the additional buyers with name, document, inscrição estadual and address, without quantities (Q6 proposal); the principal's phone is the only phone printed (as AC-30 of the print).
- **AC-18.** Given a sale contract printed with a single buyer, then the print is unchanged.
- **AC-19.** Given the signed copy (#68), then it is attached to the contract, once, regardless of the number of buyers.

## 4. Group of CNPJs

- **AC-20.** *(proposal)* Given the partners, then a **group** (name only) may hold several partners as its branches; a partner is in at most one group. Separate partners with no group keep working everywhere (decision 2).
- **AC-21.** Given a group added to a contract, then every branch of it may receive notes (Q3, recommended); a branch added to the group later also may, and the contract shows the group and its branches. Removing a branch that already has a note on the contract is refused.
- **AC-22.** Given company isolation, permissions and personal data, then a group belongs to one company and follows the partner rules (audit, purge, export).

## Out of scope (this round)
- Purchase contracts with several producers' CNPJs; splitting the **price** per CNPJ; one contract-level receivable split across CNPJs by percentage; barter with several buyers; credit limits per CNPJ.
