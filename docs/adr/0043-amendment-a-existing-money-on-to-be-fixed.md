# ADR 0043, amendment A: existing money on contracts "a fixar", and loads posted as a producer's withdrawal

**Status:** design approved by the user on 2026-12-27 with corrections, included here (revision 2): the price complement on a fixation (A1.11), the partner merge (A1.12) and grouped corrections (A2). Nothing is built. Track **Full** (money, stock).
**Changes:** replaces decision U-9 (section 13), D1's bullet "`ToBeFixed` contracts", section 12.9's first item, and AC-6 of the contract-reconciliation spec. Everything else of ADR 0043 stands.
**Data:** every name, number, price and quantity below is fictitious.

**Amendment 2026-12-30 (EST-10):** the company's own grain may go below zero, so in A2.3 step 4 is no longer refused without step 2: the load enters and the balance stays below zero, with a notice, until step 2. The order stays as written, because it never warns. See Negative balances in [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md).

## A1. Existing money on a `ToBeFixed` contract

### A1.1 Decision

A **load's** money hangs on its **part** (the load's share of the contract), never on the fixation. The one link a fixation holds is a **price complement**: a receivable with no load, such as an invoice for a price difference (A1.11). A `ToBeFixed` part accepts the three money sources of D1. What a fixation "received" is derived.

| Where the link could hang | Verdict | Why |
|---|---|---|
| **The part** | **chosen** | D2's table, guards, ends and history serve as they are. Taking a load off ends exactly its own money. A title that paid a whole fixation is shared among the parts that fixation priced |
| The fixation, for a load's money | rejected | a second link table with its own guards; a load priced by two fixations has no clear money; taking a load off leaves money on a fixation that no longer prices it |
| Both, for the same money | rejected | it could count twice. The complement avoids this: one Σ per title over both kinds of link |

For the parts, D4.1's guard never looked at the contract's pricing; only the use case refused. The complement changes D4.1's table **before it is first created** (slice 1-A1), so there is no separate migration.

### A1.2 The rule that avoids the second receivable

A fixation's receivable is worth **only the items of parts whose source is `generate_title`**:

- pricing an item of a part with existing money sets its price and value and adds nothing to the fixation's receivable; with no `generate_title` item, the fixation has no receivable;
- releasing such an item takes nothing off that receivable. Today `FixationPool::allocate` always adds and `release_fixation_items` always takes off: **both** must ask the part's source, or a receivable of other loads would shrink;
- one fixation may price both kinds of part: past loads with existing money and future loads that generate.

`existing_transactions` works as D3 says: the part's own title is Σ of its uses, whatever the part's value, and does not depend on the fixation. On a `ToBeFixed` part it is due on `sold_on`.

### A1.3 When the money is chosen

Every order gives the same result:

1. **Fixations first, loads later:** the PUT of each load carries its money; the pool prices it, oldest fixation first.
2. **Loads first, price later:** a part may get its money while unpriced. See "Unpriced grams" in A1.5.
3. **At the fixation (slice 1-T2):** the fixation dialog lists the loads it will price and lets the user choose the money of each. `POST /fixations` gains the optional `parts_money: [{ sale_id, version, allocation_id, money }]`, `money` as in the PUT, with the same `expected_*` checks, saved in the fixation's transaction. Without it, the dialog says before saving which loads will generate a receivable and for how much.

A money-only change of a `ToBeFixed` part ends the allocation and creates a new one (D1), and the new one **keeps the same items** (fixation, quantity, price). It never goes through the pool again, so the load does not change price.

While its receivable has no settlement, a part that already generated one may change to existing money: that receivable is reduced or fully reversed ("Estornado"), as R2 says.

### A1.4 Sharing a title

- A title is shared among **parts**, with an amount per link; Σ of its active links ≤ its amount (INV-3). A fixation holds a share only as a price complement (A1.11).
- **Suggested amounts:** in the order of `sold_on`, then `created_at`, then `id`, each part takes from the chosen titles up to its value. The user may change them. With an unpriced part, the suggestion is the title's whole free amount.
- **Money of a fixation (derived, never stored):** a part's money fills its items by the fixations' order (`fixed_on`, `created_at`, `id`), each up to the item's value. Money above the part's value stays on the part and belongs to no fixation. "Recebido" uses the same order, over D2's settled share.

### A1.5 The difference stays visible

The contract page and `GET /reconciliation-differences` show three figures, never netted into one, and never written to a title:

1. "Diferença das cargas": Σ of the parts' differences **plus** Σ of the contract's active complements, with both amounts shown ("cargas −R$ 200,00; complementos +R$ 150,00");
2. "Não alocado" of the titles linked to the contract's parts **or fixations**;
3. receivables of the contract's partner that D2 allows and that no part **and no fixation** uses. These are the partner's, not the contract's: the screen says so, and they may belong to another contract.

When all of a partner's receivables belong to one contract, 1 + 2 + 3 = Σ receivables − Σ value of the parts (INV-21).

**Unpriced grams.** A part's value is Σ of its priced items, so a few grams left without a price never hide the load's money. The part shows "sem preço" with the quantity, and figure 1 says how many loads are in that state. A part with nothing priced has value 0 here and shows "sem preço" in place of a difference. This replaces a `null` difference, which would drop the load from INV-21. The sale itself stays `Pending`.

**Cents:** the value is Σ of the items, each rounded half up, so it may differ by some cents from sacas × price of the whole fixation. The screen shows the system's value.

### A1.6 Undoing

| Action | Result |
|---|---|
| Take a load off the contract (PUT) | the part ends; its links end; the titles are untouched and their amount is free again; its quantity returns to the fixation. The other loads keep their price: nothing moves up by itself (2026-12-03) |
| Undo a fixation | as today: refused with `fixation_in_use` while it prices a load. Take its loads off, then remove it. Also refused while it has an active complement: unlink it first. A fixation with neither is removed freely |
| Unlink a complement | the link ends; the receivable is untouched and its amount is free again |
| Reverse the ticket | 12.5: with money received, the sale becomes `Reverted` and keeps the part, the links **and the fixation's quantity**, in "Vendas estornadas com recebimento". So the reposted ticket finds that quantity taken and waits without a price. Until slice W exists, take the load off the contract **before** reversing the ticket. The screen warns; the reversal is never refused |
| Settle or reverse a settlement of the linked title | as any title; only "Recebido" changes |
| Merge partners | A1.12 |

Slice W gains one outcome: "Soltar a carga", which ends the part and its links and frees the fixation's quantity.

### A1.7 Still refused

- a title of another partner than the sale's buyer; the buyer must also be the contract's partner (`additional_buyer_ids` stays refused on `ToBeFixed`);
- origins outside D2's list, `fixation` included: a receivable **generated by** a fixation is never linked to a part or to a fixation;
- Σ links above the title, Σ uses above the lançamento, a lançamento of a closed account (section 15);
- "Gerar conta a receber da diferença" on a part with existing money (U-2 (a));
- two money sources on one part. If part of a load is still to be received, register that receivable and link it too;
- fixations above the contract's quantity (`fixation_exceeds_contract`).

A purchase contract "a fixar" has no fixations: each one is a purchase, priced when registered. It gets existing money with slice 1-G1, like any purchase.

### A1.8 Example

Contract 900/2030, 1,000 sc a fixar. Fixation F1: 600 sc at R$ 60,00. F2: 400 sc at R$ 61,00. Three receivables, all settled.

| Load | Sacas | Priced by | Value | Receivable | Linked | Part's difference | Left on the receivable |
|---|---|---|---|---|---|---|---|
| L1 | 500 | F1 500 | R$ 30.000,00 | R$ 30.000,00 | R$ 30.000,00 | 0 | 0 |
| L2 | 300 | F1 100 + F2 200 | R$ 18.200,00 | R$ 18.250,00 | R$ 18.200,00 | 0 | R$ 50,00 |
| L3 | 200 | F2 200 | R$ 12.200,00 | R$ 12.000,00 | R$ 12.000,00 | R$ 200,00 a menos | 0 |
| Total | 1,000 | | R$ 60.400,00 | R$ 60.250,00 | R$ 60.200,00 | −R$ 200,00 | R$ 50,00 |

F1 has R$ 36.000,00 of R$ 36.000,00; F2 has R$ 24.200,00 of R$ 24.400,00. −200 + 50 = −150 = 60.250 − 60.400. No receivable is created and no account balance changes.

### A1.9 Invariants (each a test)

- **INV-17** A fixation's active receivable = Σ value of its items in active parts with `generate_title`; none when that sum is 0.
- **INV-18** Pricing, releasing or re-linking a part with existing money changes no fixation's receivable.
- **INV-19** A money-only change keeps the part's items: same fixations, quantities and prices.
- **INV-20** Loads first or fixations first, for the same loads in the same order: same prices, links and difference.
- **INV-21** The three figures of A1.5 add up as stated.

INV-1, INV-3 and INV-4 run again on a `ToBeFixed` contract. Concurrency: two PUTs, and a PUT against `POST /fixations`, on the same contract. Lock order: contracts by id, sales by id, then 12.1's order, with the fixations' receivables among the titles by id.

### A1.10 Slices

| Slice | What this amendment adds | Size |
|---|---|---|
| 1-A1 | the `fixation` kind in D4.1's table, its trigger branch, the readers of the three kinds, purge and export; INV-22, INV-24 | ½ d |
| 1-A2 | nothing: it keeps `money_source_unsupported` for `ToBeFixed` | 0 |
| 1-B1 | nothing: it keeps the same refusal | 0 |
| **1-T1** (new, after 1-A2 and 2-D) | lifts the refusal for `existing_titles`; A1.2 in the pool, the release and the undo; the complement's two routes; INV-17 to 21, INV-23 | 1½ d |
| **1-T1b** (new, after 1-B2) | the same for `existing_transactions` | ½ d |
| **1-T2** (new, after 1-T1) | `parts_money` on `POST /fixations`, its assistant preview | 1 d |
| 3-E, 3-F (ADR 0044) | A1.12: the check, no stamping of fixations, INV-25 | inside each |
| 1-C, 1-E, 1-F | A1.5's three figures; the complement on the fixation; the money in the fixation dialog and in the previews | inside each |

So the behaviour **can come after** 1-A1, 1-A2 and 1-B1. Only the two columns go into 1-A1's own migration.

**Open for 1-A2's review (a gap of ADR 0043, not only of "a fixar"):** `find_sales` builds a new NF-e's duplicatas from the sale's own and fixation receivables. A part with existing money has none of them. Proposal: no duplicata for that part, since its money is already registered; `fiscal`'s owner confirms before 1-A2.

### A1.11 Price complement: a receivable with no load, linked to a fixation

**Case.** A fixation was closed at a higher price than the first receipts. The buyer paid the rest against an invoice with no load. That receivable belongs to the price of the fixation, not to a load.

**Storage: the same table.** D4.1's `part_title_links`, not yet created, gains a third kind:

```sql
fixation_id UUID,
contract_id UUID,
-- part_title_links_part_check gains, and the two existing branches require both columns NULL:
OR (part_kind = 'fixation' AND fixation_id IS NOT NULL AND contract_id IS NOT NULL
    AND sale_id IS NULL AND allocation_id IS NULL AND purchase_id IS NULL)
CONSTRAINT part_title_links_contract_fkey FOREIGN KEY (contract_id, company_id) REFERENCES finance.contracts (id, company_id)
CREATE INDEX part_title_links_fixation_idx ON finance.part_title_links (fixation_id) WHERE fixation_id IS NOT NULL;
```

- `part_title_link_ends.reason_code` gains `complement_unlinked`.
- **No foreign key on `fixation_id`:** a fixation is hard-deleted and the links are insert-only, so a key would keep an unlinked fixation from ever being removed. In its place, `check_part_title_link` locks the fixation (`FOR KEY SHARE`) and requires that it exists in that contract and company, and a `BEFORE DELETE` trigger on `finance.fixations` refuses while an active complement exists (company purge excepted).
- `contracts_id_company_key` already exists (`20261201100000`).
- A separate table was rejected: two tables would need a Σ across both, and a missed reader would count the title twice.

**Migration:** none of its own if the columns enter 1-A1. If 1-A1 ships without them, a later migration has to widen the CHECK by content. **Release rule:** 1-A1 already reads the three kinds; only 1-T1, a later release, writes `fixation`.

**Rules.**

- Title: the same allow-list as D2. Its partner = the **contract's partner**. Σ active links of the title ≤ its amount, parts and complements together, under the same title lock.
- A title may be split between loads and a complement. One active link per `(fixation, title)`.
- A complement changes no price, no item, no receivable, no commission and no delivered quantity. It may be linked before or after the loads. If loads are taken off, it stays with the fixation.
- A complement larger than what is missing is accepted, and the surplus shows in figure 1.
- **Received:** the contract's "Recebido" = Σ of the parts + Σ of the complements' settled share. The fixation shows them on two lines: "das cargas" (derived, A1.4) and "complemento de preço". It is never written on a load.

**Routes.** `POST /fixations/{id}/price-complements` `{ title_id, amount, expected_version, expected_free_amount }` and `DELETE /fixations/{id}/price-complements/{link_id}`, which inserts the end row. Both need `sale:update` and `title:read`, are audited, and are `write_s` for the assistant (preview, then apply). Errors: `title_linked`, 409 `preview_stale`, and `fixation_in_use` with "Esta fixação tem um complemento de preço vinculado. Desvincule antes de apagar."

**Example.** Fixation F: 300 sc at R$ 61,00 = R$ 18.300,00. One load of 300 sc, first received at R$ 60,50 = R$ 18.150,00. An invoice with no load brought R$ 148,00.

| Figure | Before the link | After |
|---|---|---|
| 1. Diferença das cargas | −R$ 150,00 | cargas −R$ 150,00; complementos +R$ 148,00 = **−R$ 2,00** |
| 2. Não alocado | 0 | 0 |
| 3. Contas sem uso | R$ 148,00 | 0 |
| Sum | −R$ 2,00 | −R$ 2,00 |

The link moves money between the figures and never changes their sum.

**Invariants.**

- **INV-22** For every title, Σ active links (parts + complements) ≤ its amount, with a part and a complement racing for the last free amount (50 runs).
- **INV-23** Linking or unlinking a complement changes no price, title, settlement or account balance, and the sum of the three figures stays the same.
- **INV-24** Removing a fixation races with linking a complement: exactly one wins, and no active link names a missing fixation.

### A1.12 The partner merge keeps the links (ADR 0044 D7)

A link holds no partner, so the merge **writes no link row**. It must move, in `finance`'s one transaction and under 12.1's exception, every partner the links depend on:

| Row | Column |
|---|---|
| linked titles, and all others of the source | `titles.partner_id` |
| sales | `sales.buyer_id` |
| purchases | `purchases.producer_id` |
| contracts | `contracts.partner_id`; `contract_buyers` as D7.4 |

- **The gap to close:** the deferred re-check of 12.1 runs only when a **title** changes partner. If the handler forgot the contracts, a merge with no linked title would pass unnoticed. So the handler also ends with one check over the merged group (INV-25) and raises on any row, as D7.5 does for totals.
- **The undo** restores the logged rows. A link made **after** the merge that would join two partners again goes to `later_records` as `money_link`, complements included, and the owner decides before the undo completes.
- **Fixations are not stamped (narrows D-17).** The merge would give a source's rows the source's only document. A contract may have fixations closed by several establishments, so that would record a CNPJ nobody chose. `finance.fixations` stays "Não informado" and the user fills it in.
- **Which record survives:** when one record already holds the contract and its receivables, making it the target means none of its linked rows change partner.

**INV-25** For every active link, before and after a merge and its undo: the same id, amount and part or fixation; `titles.partner_id` = the sale's `buyer_id` (part), the purchase's `producer_id` (purchase) or the contract's `partner_id` (complement). The contract's delivered, "Recebido" and three figures are equal.

**Test (3-E, and again in 3-F).** Sources A and B, target C. On A: a contract a fixar with two fixations, two loads linked to receivables, one receivable shared by both loads, one complement. On B: a sale still pending. Merge into C and compare INV-25. Then, on C, link a new complement with a receivable that came from B to a fixation that came from A; the undo must list it, change nothing until it is decided, and then restore A and B. Repeat with A as the target. Negative test: a handler that skips `contracts.partner_id` must fail INV-25's check.

## A2. A load posted as a producer's withdrawal that was a company sale

### A2.1 The case

An outbound ticket was posted with the buyer in the producer's place. `inventory` took the grain from that partner's balance and `finance` created a withdrawal. Later someone registered a `Correction` from the company's own stock to that partner, often **one movement for several tickets**. The stock ended right, but there is no sale to allocate.

### A2.2 Options

| | (a) Redo the ticket, with today's routes | (b) Create a sale in `finance` over the existing exit |
|---|---|---|
| Stock | reversed and posted again; ends where it was | no movement |
| Code | none | a new route, and a sale whose exit left a producer's balance |
| Later | behaves like any sale | reversing that ticket would return the grain to the partner; the ticket, the stock and the sale would disagree for good |

**Recommended: (a).** (b) breaks the rule that a sale is an exit of the company's own stock. A button that runs (a) in one go is not proposed: the cases are few.

### A2.3 The steps of (a)

Q is **this ticket's** weight, never the group's. O is the owner the ticket was posted to.

Before starting, read again, for this ticket: its movement, owner, quantity and harvest; the correction; the withdrawal and its fee receivable; every owner's balance of the product, per harvest. **Stop** if:

- the correction does not exist, its harvest is not the ticket's, or the group's tickets do not add up to it;
- the correction did not go **from the company to O**. If the grain came from another partner, its true opposite gives the grain back to that partner, and step 4 then lowers the company: the balances cannot all end equal, so the user decides;
- the ticket's `stock_weight_kg` differs from its `final_weight_kg`: the repost uses the final weight;
- the fee was paid, a contract is linked to the withdrawal, or the harvest is closed.

| # | Step | Route (exists) | Date | Partner | Company |
|---|---|---|---|---|---|
| 0 | today's state | — | — | P | S |
| 1 | reverse the ticket; wait for `Reverted` | `POST /tickets/{id}/revert` | now | P + Q | S |
| 2 | opposite `Correction`, O → company, only Q, same harvest | `POST /movements` | today | P | S + Q |
| 3 | correct the ticket: producer = the scale's own-stock code, customer = the buyer, with a reason | `PATCH /tickets/{id}` | — | P | S + Q |
| 4 | post it again, naming the same harvest | `POST /tickets/{id}/repost` | the load's own date | P | S |

- **Order:** 2 before 4, because the company's own stock never goes below zero. No balance is ever below today's, so the order is the same whatever P and S are:
  - **P = 0:** step 1 gives +Q and step 2 takes exactly Q. No confirmation is asked.
  - **P < 0:** step 2 brings the partner back to the same negative balance, and the stock asks for confirmation (`negative_balance_unconfirmed`). It is given only if the resulting number is P.
  - **S = 0:** step 2 gives the company the Q that step 4 takes. Without step 2, step 4 is refused (`insufficient_stock`).
- **Between 2 and 4** the company holds Q that is not there. Another own-stock exit could take it, and step 4 would be refused. Run the four steps in a row, with no weighing in progress.
- **Reversed:** the ticket's exit, by step 1. `finance` then cancels the withdrawal and removes its fee receivable.
- **The old correction** stays in the history. A `Correction` can't be reversed (`movement_not_reversible`), so a group is never undone for one ticket: step 2 is the opposite of this ticket's share. After the last ticket of a group, Σ of the opposite corrections = the group.
- **Created:** the exit of the company's own stock and its `Pending` sale to the buyer, on the load's date. No receivable until it is allocated, and then with existing money.
- **If the correction never happened**, skip step 2: step 1 already clears the partner's negative balance. The company's stock then falls by Q, as it should have.
- **History:** between the load's date and today, the movements show the load twice, with its reversal today. No report reads a past balance by date; current balances are right.

### A2.4 Closed month

- **Today** closing a month does not lock the stock (#129 slice 2b is not built), and cancelling a withdrawal without a settlement is free. (a) works.
- **Once 2b exists**, steps 1 and 2 are dated today and pass, but step 4 is dated on the load's day and would be refused (`period_closed`) until the owner reopens the month. So check that month **before step 1**. Never change the load's date to get around it.
- A paid fee receivable makes the withdrawal `Reverted` and keeps the receivable: stop and ask.

### A2.5 Check

Before = after, per harvest, for **every** owner of that product and for every account, leaving out other movements registered meanwhile. One exit of the ticket not reversed, one sale, the withdrawal `Canceled`, no new receivable. Rehearse on a restored copy, then one ticket at a time in production, only after the user's "pode aplicar".

## A3. Acceptance case added

**A split typed in rounded sacas.** Ticket of 40,000 kg (666.6667 sc), typed as 600.00 + 66.67 sc = 40,000.2 kg, is 0.2 kg above the ticket and is refused (`allocation_exceeds_sale`). The last part takes the ticket's remaining **kilograms** (4,000 kg), not the rounded sacas. The suggestion already works this way; the screen and the assistant must do the same.
