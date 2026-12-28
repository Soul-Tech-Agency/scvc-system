# Sale contract with several buyer CNPJs (one contract, notes to different CNPJs)

**Status:** user answers of 2026-11-03 recorded; slice 1 **ready**, slices 2 to 4 blocked (Q2 to Q6 and the Software Architect) · **Backlog:** #71 (proposed number; the Maestro confirms) · **Modules:** `finance` (contracts, sales), frontend; reads by `fiscal` (the note's recipient is the sale's buyer, unchanged) · **Company kinds:** those that have sale contracts · **Input:** the user's request of 2026-11-03: "no contrato de venda, tem que ser possível adicionar mais de uma empresa, porque existem empresas que têm mais de um CNPJ que vão pedir para fazer nota fiscal em diversos, mas é um contrato apenas. Exemplo: Frangos Horizonte - 25000 / 01A - 10000 / 02B - 17000 / 03C - 8000" · **Rules linked, not copied:** [contracts](../../../backend/crates/finance/docs/contracts.md), [purchases, sales and withdrawals](../../../backend/crates/finance/docs/purchases-sales-withdrawals.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [issuing](../../../backend/crates/fiscal/docs/issuing.md), [contracts-totals](contracts-totals.md), [contract-and-partner-improvements](contract-and-partner-improvements.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Problem

A buyer group (the example: Frangos Horizonte) buys under **one contract** (one number, one price, one total), but each of its CNPJs wants its own invoice for the part it receives. Today a sale contract has **one** partner (`partner_id`), a sale takes the contract "of the buyer", the invoice's recipient is the sale's buyer and the receivable is generated per sale to that buyer. So the clerk either opens one contract per CNPJ (the group's total, coverage and price are then split across contracts) or issues every note to the contract's CNPJ (the other CNPJs cannot book it).

**The example (answered 2026-11-03 23:00):** the contract total (24.000) is the limit; the CNPJ figures (9.000, 18.000, 7.000) are not a split: they accumulate as notes are issued. If they pass the total (34.000 > 24.000) the excess rule of section 5 applies (AC-25). Units: sacas (my reading).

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
6. **(clarification 2026-11-03 22:55)** Sale notes are issued **per load (ticket)**; the payment is **not per note**: it is at the end of the delivery or on a specific date, and goes through the invoiced CNPJ.
7. **Purchase and sale differ on quantity.** *Purchase:* notes on the transfer or when the agreed quantity is reached; the quantity **can be exceeded**: "Compra 300 sc a R$ 100; Ticket 1: 200 sc; Ticket 2: 200 sc: os 100 sc que passam ficam no valor da lousa ou podem ser vinculados a outro contrato do produtor". *Sale:* **must be precise** ("Venda 300 sc a R$ 100 = R$ 3.000; Ticket 1: 100 sc; Ticket 2: 200 sc"); it may go slightly over only **with the buyer's knowledge**. *(Confirmed by the user at 23:00: the money was missing a zero: 300 sc × R$ 100 = R$ 30.000; Ticket 1 R$ 10.000, Ticket 2 R$ 20.000.)*

## Recommended model (proposal, after the answers)

The contract keeps its **principal buyer** and gains the **buyers allowed to receive notes** (separate partners; later also a group, slice 4). A delivery/sale is registered under the contract as today, **without choosing a CNPJ**. At **issue** (screen or assistant preview, AC-36) the clerk chooses the note's recipient among the contract's buyers; the invoice, and the receivable that goes with it, belong to that CNPJ. Quantity, price, terms, fixations, coverage (#63), totals (#70) and the harvest position stay **per contract**. Per CNPJ the system only reports what has been invoiced/delivered.

**Open design point for the Software Architect [blocker for slice 2]:** today the receivable is generated when the sale is priced, to the sale's buyer, *before* any note; the user wants the payment to follow the CNPJ chosen at the note. The architect decides how (the receivable is created or re-pointed at issue; what happens if the sale already has settlements; a note canceled or rejected). I specify the outcome only (AC-12 to AC-15).

## Questions still open for the user (short, one line each)

Q1. *(answered 2026-11-03 23:00: the contract total is the limit and the CNPJ figures accumulate; no longer asked.)*
Q2. **When is the sale paid?** The system already has *a prazo* (days after each delivery, or **one fixed date** for the whole contract) and *sobre rodas* (each load on its own date). Is "no fim da entrega ou em data específica" the same as *a prazo with a fixed date*? For "end of the delivery": may the system suggest the contract's delivery end date as that date? *(recommendation: yes, reuse; nothing new to build)*
Q3. **Group:** when you add a group to the contract, may **any** branch of the group receive notes (recommended), or do you pick the branches one by one?
Q4. **Before the note** (grain delivered, note not issued yet): is it fine that the money owed shows against the **contract's main buyer** until the note names the CNPJ? *(recommendation: yes, and it moves to the CNPJ at issue)*
Q5. **Price a fixar** (fixation prices loads that go to different CNPJs): receivable by CNPJ of each note? *(recommendation: yes; or start with fixed-price contracts only)*
Q6. **Printed contract:** list all allowed CNPJs, or only the main one? *(recommendation: all, as a table, without quantities)*
Q7. **Purchase beyond the agreed quantity:** the system lets a purchase pass the contract's quantity today, all at the contract's price, without any warning. Do you want a **warning** on the excess, with the excess then registered as a separate purchase at the lousa or allocated to another contract of the producer (works with what exists)? Or should the system split a ticket in two by itself? *(recommendation: warning plus the existing separate purchase)*
Q8. **Sale beyond the contract:** the grain has already left when the load is weighed, so the system cannot refuse the delivery. Recommendation: the excess is **flagged** ("Acima do contrato: X sc") and cannot be forgotten; it is solved by raising the contract's quantity with the buyer's knowledge (the contract's quantity can already be changed, and the buyer's written agreement can be attached as the signed copy), or by moving that load to another contract. Do you accept a small tolerance (for example 1%) before the flag, or none?

Answered and no longer asked: any partner or only the same root (answered: both must work), quantity per CNPJ (answered: grows, not preset), when the CNPJ is chosen (answered: at the note), purchase contracts (answered: sale only).

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **Buyers allowed on a sale contract** (separate partners): the list on the contract, the per-CNPJ invoiced figure (AC-1 to AC-9) | a contract schema delta (Database Architect, through the Maestro) | **ready** (decided by the user) |
| 2 | **The note's recipient chosen at issue**, and the receivable following it (AC-10 to AC-15) | slice 1; the Software Architect's answer on the receivable; Q2, Q4, Q5 | specified; **blocked by Q4 and the architect** |
| 5 | **Quantity beyond the contract**: warning on a purchase, mark on a sale, payment on a fixed date (AC-23 to AC-29); independent of the several-CNPJs slices | Q2, Q7, Q8; the Software Architect confirms where the warning lives | specified; blocked by Q2, Q7, Q8 |
| 3 | **Printed contract and per-CNPJ view** (AC-16 to AC-19) | slices 1 and 2; #67 for the print; Q6 | specified; blocked by slices 1 and 2 |
| 4 | **Group of CNPJs** (an entity holding the branches; adding it to a contract allows its branches) (AC-20 to AC-22) | slice 1; a decision on where the group lives (`party`); Q3 | specified; blocked by Q3 and the architect |

## 1. Several buyers on a sale contract

- **AC-1.** Given a sale contract, then it has a **principal buyer** (today's partner) and zero to nine **allowed buyers**, each a distinct existing partner of the company; any partner may be added, whether or not the CNPJ roots match (the screen notes a different root only as information). *(the cap of nine is my proposal)*
- **AC-2.** Given a purchase contract, then it has no additional buyers (Q4 proposal): adding one answers 422 "Só o contrato de venda aceita mais de um comprador."
- **AC-3.** Given additional buyers, then the contract screen and the list show the principal and "+ N" others; the list's partner filter finds the contract by the principal **or** any allowed buyer.
- **AC-4.** Given the contract, then **no quantity is typed per buyer**: the contract's quantity is the only quantity, and each buyer's figure is computed (below, AC-16).
- **AC-5.** Given a buyer removed from the contract, then it is refused while a note **with fiscal effect** (authorized, or sent and still processing) was issued to that buyer under the contract; the block follows the **note**, not the sale's status, so a reverted sale whose note was not canceled still blocks, and a sale with no live note (note canceled, rejected or denied, or never issued) does not: "Este comprador já tem entregas neste contrato." The principal cannot be removed this way; changing the principal follows the existing rule for the contract's partner.
- **AC-6.** Given a contract that has a **barter part**, then additional buyers are refused for now (422 "A troca ainda não aceita mais de um comprador."): the barter offsets receivables and payables of one partner ([contracts, Barter](../../../backend/crates/finance/docs/contracts.md)). *(proposal; a later slice if the user needs both)*
- **AC-7.** Given permissions and isolation, then only a member who may change the contract edits the list; every buyer belongs to the contract's company; another company gets 404.
- **AC-7a.** *(PO decision 2026-11-04, QA Security LOW-1 of #71 slice 1)* Given the detail of a contract (screen, API and assistant `get`), then the **document (CPF or CNPJ) of the principal and of each additional buyer is shown only to the owner and to a member who also has `partner:read`**; for a member with `contract:read` alone, `document` comes `null` and the screen shows the name without the document (the name stays: the contract is unusable without it). Reason: before this feature no contract answer carried a partner document, a CPF is personal data, and the check costs one permission test; the member who registers contracts normally also reads partners. The same applies to the MCP single read (the list never carries it). *Rejected: keep it for everyone with `contract:read`.* The printed contract (#67) is a separate decision: a contract printed without the buyers' documents is incomplete, so I propose the print shows them to whoever may print it; the Software Architect names the print's permission (a member with `contract:read` alone should then not get the print, or the print asks `partner:read` too); recorded as an open point of #67.
- **AC-8.** Given the audit and personal data, then adding or removing a buyer is audited with the contract, naming the partner ids, never copying the partner's data.
- **AC-9.** Given the existing contracts, then none changes: they have no additional buyers (nothing is lost, no migration of values).

## 2. The note's recipient is chosen at issue

- **AC-10.** Given a sale (delivery) under a contract with allowed buyers, then **registering it asks for no CNPJ** and works as today; the CNPJ is asked **only when the note is issued** (screen, or the assistant's preview, AC-36), where the clerk chooses among the principal and the allowed buyers, the principal by default. A buyer outside the contract is refused: "Este comprador não está no contrato." Given a contract with only the principal, nothing is asked.
- **AC-11.** Given the note issued to a chosen CNPJ, then the invoice's recipient is that partner (name, document, inscrição estadual and address of that CNPJ; the recipient rules of [issuing](../../../backend/crates/fiscal/docs/issuing.md) apply to it: an incomplete registry answers `recipient_incomplete` for that CNPJ), and the assistant's preview shows the chosen CNPJ before the confirmation.
- **AC-12.** Given the payment, then the money owed for that sale **belongs to the CNPJ named by its note** (decisions 4 and 6): the title, its settlements and that CNPJ's account statement follow it, while **when** it is due stays the contract's payment rule (below, section 5), never the note's date. Until a note is issued, it shows against the contract's principal buyer (Q4, proposal). *(How is for the Software Architect, including a sale that already has settlements, and a note rejected or canceled: the receivable goes back to the principal; nothing is paid twice.)*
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

## 5. Notes, payment, and quantity beyond the contract (what exists, what is new)

**Checked in the docs and in `finance` (2026-11-03).** Nothing in the purchase or sale usecases compares an allocation with the contract's remaining quantity: only fixations (`fixation_exceeds_contract`), contract links (`link_exceeds_contract`) and the barter part are capped. So **an over-delivered contract is possible today and silent**; the reports already handle it (`max(quantity − delivered, 0)`, "over-delivered … add nothing", #70 and the harvest position) and the quantity cannot be lowered under what is delivered (`contract_quantity_below_used`). A purchase takes the contract's price for its **whole** quantity (a `Fixed` contract) or the lousa plus premium (a `ToBeFixed`), or a spot lousa price *instead of* a contract, never both; the producer's grain is a balance, so a purchase is registered with its own quantity. The payment rule already exists on the contract (*a prazo*: days after each delivery or one fixed date; *sobre rodas*: each load on its date; *por fixação*). The signed copy (#68) can carry a written agreement.

What this means for the user's rules, **reusing what exists**:

- **AC-23.** Given a sale contract paid *a prazo with one fixed date* ("data específica", or the contract's delivery end date, Q2), then every sale under it is due that date whatever the CNPJ of its note and the date of the note; no new payment option is created. Notes per load (ticket) do not create payments per note.
- **AC-24.** *(proposal, Q7)* Given a **purchase** allocated to a contract that makes the contract's delivered pass its quantity, then the screen shows a warning "Esta compra passa {x} sc da quantidade do contrato." and lets the clerk continue; nothing is blocked (the user: it can be exceeded). The excess is then handled with what exists: that quantity is registered as another purchase at the lousa (a spot price) or allocated to another open purchase contract of the producer for the product and harvest. *(The first purchase keeps the contract's price for its whole quantity, so the clerk registers the excess as its own purchase; whether the system should split by itself is Q7, not proposed.)*
- **AC-25.** *(proposal, Q8)* Given a **sale** whose allocation makes the contract's delivered pass its quantity, then the delivery is **not refused** (the grain has left) and the sale is marked **"Acima do contrato: {x} sc"** on the sale, on the contract screen and on the contracts list, until the excess is solved by raising the contract's quantity or moving that sale to another contract; a tolerance before the mark is the user's answer to Q8 (none by default).
- **AC-26.** Given the excess of a sale solved by raising the contract's quantity, then the existing rule for the contract's quantity applies (not below delivered); the change is audited with who and when; **[assumption]** the buyer's written agreement is attached as the signed copy (#68), not a new field.
- **AC-27.** Given the totals (#70), coverage (#63) and the harvest position, then they keep their rules for over-delivered contracts (nothing to deliver, nothing extra counted); the mark of AC-25 is the only new figure. Given a contract with several buyers, the excess is judged on the contract's quantity, never per CNPJ.
- **AC-28.** Given the notes, then the sale note is issued per load as today; the purchase note rules are those of the purchase flow (on the transfer, or when the agreed quantity is reached) and do not change here. *(The purchase-side notes are outside the several-CNPJs scope: sale only.)*
- **AC-29.** Given existing contracts already over-delivered, then none is changed or blocked; the mark appears on them only for sales registered after the release. *(production data rule.)*

## Out of scope (this round)
- Purchase contracts with several producers' CNPJs; splitting the **price** per CNPJ; one contract-level receivable split across CNPJs by percentage; barter with several buyers; credit limits per CNPJ.
