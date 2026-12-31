# Producer balance may go negative on a weighing ticket (with a warning to transfer)

**Extended 2026-11-19:** a manual `Correction` transfer and a decrease adjustment of a partner may also take the balance below zero, with confirmation; assistant stock batches are all-or-nothing; the preview runs the write's checks. See [negative-manual-movements](negative-manual-movements.md) (#82). It overrides AC-3 and AC-4b below for those two movements only.

**Status:** **amended 2026-11-15** (production hotfix): a partner's balance of **any product** may go negative, not only grain; see [Amendment 2026-11-15](#amendment-2026-11-15-any-product-of-a-partner-may-go-negative), which overrides AC-4 and the "only grain" parts below; hotfix slice H1 **ready** on the recommended defaults while the user answers q1 to q6. Earlier: user answers of 2026-11-04 00:35 recorded; slice 1 **ready** for tickets and hand-registered purchases and withdrawals; the rest waits for Q-A to Q-D · **Backlog:** #72 (proposed number; the Maestro confirms) · **Modules:** `inventory` (balances, movements), `weighing` (the ticket's stock answer and repost), `finance` (reads), frontend · **Company kinds:** those that store third parties' grain (grain merchant) · **Input:** the user's request of 2026-11-04, about the refusal "Recusado pelo estoque: O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket.": "não gostei que isso aconteça, eu prefiro que a entidade fique negativa no caso e avise para que seja feito uma transferência" · **Rules linked, not copied:** [stock balances](../../../backend/crates/inventory/docs/stock-balances.md), [movements](../../../backend/crates/inventory/docs/movements.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), [weighing, Stock](../../../backend/crates/weighing/docs/stock.md), [harvest position](../../../backend/crates/finance/docs/harvest-position.md), [stock-final-weight](stock-final-weight.md), [harvest-close](harvest-close.md)

Labels: **[confirmed]** the user said it · **[proposal]** my recommendation · **[assumption]** unchecked · **[blocker]** stops marking the slice ready.

## Amendment 2026-12-30: the company's own stock may also go below zero (EST-10)

**[confirmed]** (user, 2026-12-29 and 2026-12-30). The company's own stock of **grain** may go below zero, a load on the scale included; it is corrected with a transfer. Inputs never do, so a field application never does. A residue goes below zero only when the ticket it came from is undone after the residue was sold. It overrides AC-2, AC-4b, "keep the company's own stock as is" and the texts of AC-19 and AC-20 (see [the screen spec](../../../frontend/docs/design/screens/inventory/negative-balance.md)).

**[confirmed]** (user, 2026-12-30, "Não é pra recusar"): a loss, a sale by transfer and the undoing of a purchase may also take the company's own grain below zero, with the confirmation a manual exit has; the recommendation to refuse was not taken. Partners' balances and inputs were not asked and do not change. Undoing an inbound ticket whose grain was already used is refused only until someone accepts it (next amendment).

## Amendment 2026-12-30: undoing an entry whose grain was already used (EST-12)

**[confirmed]** (user, 2026-12-29): it can be undone, with steps: someone who has the permission, and a screen that explains what will happen, with a button to accept. It overrides the refusal of an undo above the balance for partners' balances; for the company's own grain too. Built. Rules: [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md), Undoing an entry already used.

**[proposal]** Who may accept: the owner, or a member with `ticket:update` (who undoes a ticket today), `movement:create` and `stock_balance:read`. Whoever undoes tickets today keeps doing it where the grain is still there.

- **AC-D1.** Given an entry of 500 sc with 450 sc bought, when a member opens the undo, then it says the balance will be −450 sc and names the purchase.
- **AC-D2.** Without the acceptance, or without the reason of the undo, nothing is written.
- **AC-D3.** Given a balance that changed since the page was opened, when the member accepts or undoes, then nothing is written and it asks again.
- **AC-D4.** The purchase and its payment are not touched.
- **AC-D5.** An automatic process never undoes such an entry: a ticket changed or deleted at the scale, a job and an integration key are refused as before. The assistant can't accept; undoing the ticket for a person, it passes only with what that same person accepted in the last 10 minutes.
- **AC-D6.** A closed month and a harvest that is closed refuse it, and the page says which one to reopen. One closed between the acceptance and the undo refuses the undo.

## Amendment 2026-12-30: a purchase never passes the balance (CVR-13 and question 3)

**[confirmed]** (user, 2026-12-29 and 2026-12-30). A purchase or a fixação above what the producer has is refused, and no confirmation gets past it: see [purchase-above-balance](purchase-above-balance.md) (#157). It overrides, for purchases only, decision 1, AC-3, AC-3a, the last sentence of AC-5 and slice H4 below. Withdrawals, tickets and corrections typed by hand stay as they are.

It was built in two steps and goes out on in one release (2026-12-30), whose version to go back to reads what the second step writes:

1. **Read:** the database accepts such a balance; the list, its filter, the notice, the dashboard's count, sums and charts and the export show it with its sign.
2. **Write:** `COMPANY_NEGATIVE_ACTIVE` in `inventory` is on, with the warnings on the ticket, the confirmation texts for the company's stock, the assistant and the harvest closing.

- **AC-E1.** Given an own balance of grain below zero, when a member opens the stock balances, then the row shows its minus sign and "Saldo negativo", the notice counts it, and "Ver saldos negativos" lists it.
- **AC-E2.** *(only while the switch is off)* When an own load or a manual exit asks for more than there is, then it is refused as before, also when a balance is already below zero.
- **AC-E3.** Given an own balance below zero, when a `Correction` brings grain from another harvest or from a partner, then the balance rises by that quantity and the warning goes away at 0.
- **AC-E5.** Given an own balance of 20 kg of grain, when a person registers a loss or a sale by transfer of 25 kg, or undoes a purchase of 100 kg, then the system first says the balance goes below zero; without the confirmation nothing is written, and with it the balance is −5 kg or −80 kg. An integration key or the assistant is refused, and so is a closed month. Undoing the loss or the sale brings the quantity back.
- **AC-E4.** Given any other product of the company, then the database itself refuses a balance below zero.
- **AC-E6.** (the loads refused until today, slice E3; built: `frontend/docs/design/screens/weighing/refused-loads.md`; several can be sent at once) Given loads the stock refused, when a member with `ticket:read` opens their list, then each shows its ticket, date, product, owner, weight, the refusal, the balance today, the balance it alone would leave and the harvests they are in (these only with `stock_balance:read`), and why posting it now can't work, when it can't; the ones of a closed month are set apart, and the ones whose deletion at the scale was accepted are left out. Nothing is posted by the release or by opening the list: a person sends each one again with "Relançar". An own load of a product that isn't grain, beyond the balance, would be refused again, and its line says so. Rules: [weighing stock](../../../backend/crates/weighing/docs/stock.md), Refused loads.
- **AC-E7.** (question 16; user, 2026-12-30: the scale's ticket enters a closed harvest with a warning) Given a harvest with a closing in force, when an own load asks for more than there is, then it enters below zero and the balance is in the notice "N saldos negativos", in its list and in the dashboard's count, until it is covered or the person marks "Estou ciente". A partner's balance of a closed harvest still raises no warning. A load refused before, which the closing left out or "Cobrir com entrada" left refused, waits until a person posts it again, and then does the same.

## Amendment 2026-12-30: no withdrawal fee on the grain the partner did not have (EST-18, EST-P4)

**[confirmed]** (user, 2026-12-29 and 2026-12-30). A partner who withdraws more than his balance pays the withdrawal fee only on the grain that was his. The rest is a grain debt: he has to buy it, and it pays no fee. Withdrawals already stored do not change.

`inventory` says in `MovementRegistered.covered_quantity` how much of the exit the balance covered (built). `finance` charges on it and shows the rest as "Grão a comprar" (built).

- **AC-T1.** Given a balance of 400 sc and a fee of R$ 2,00, when he withdraws 500 sc, then the receivable is R$ 800,00 and 100 sc are left as a grain debt.
- **AC-T2.** Given a balance at or below zero, when he withdraws, then no fee is charged and the whole quantity is a grain debt.
- **AC-T3.** Given a load split over harvests, then each covered part is charged once, and only the last part can be uncovered.
- **AC-T4.** Given a service contract that waives the fee, then its waiver is used only by the covered sacks.
- **AC-T5.** Given an event written before the field, then the whole quantity is charged, as before.

**[pending, the user]** When the grain debt is covered later (by a delivery, by "Abater com o saldo", or because a ticket is corrected and posted again), is the fee charged then? Until he answers, it is not charged and the quantity is shown.

## Problem

A producer drives out more grain than his balance holds (the scale measured it; the grain has left). Today `inventory` refuses the exit (`insufficient_stock`), the ticket waits in `weighing` as "Recusado pelo estoque", and the clerk must register a sale to the producer and relaunch the ticket. The user prefers that **the producer's balance goes negative** and the system **warns** that a transfer is needed.

## What exists (checked in the docs and the code paths)

| Where | Today | Source |
|---|---|---|
| The rule | a balance is never negative: a movement that would make it so is rejected and nothing is written; the table has `CHECK (quantity >= 0)` | inventory `CLAUDE.md`; [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) |
| **Flows that refuse (`insufficient_stock`)** | every line that takes quantity out: manual `Exit`, `Loss`, `Adjustment` decrease, `Transfer` origin; a **ticket exit** (outbound); the **reversal** of an entry (the stock no longer has it); the reversal of an input purchase; the **field application** (inputs from the company's stock, fields AC-13); the purchase por fixação of a producer (contract-payment-modalities AC-8) | [movements](../../../backend/crates/inventory/docs/movements.md), [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md), [tickets and purchases](../../../backend/crates/inventory/docs/tickets-and-purchases.md) |
| The producer's withdrawal beyond his balance | the ticket is `Rejected`; he "buys the difference" (a `Sale` transfer from the company's stock, which `finance` turns into a sale at the lousa plus the withdrawal markup, R$ 10,00 per saca by default); then `repost` | [weighing, Stock](../../../backend/crates/weighing/docs/stock.md); stock-final-weight AC-11 |
| The company's **own** stock beyond its balance | the ticket is `Rejected` and becomes the harvest's **sobra técnica** when the owner closes the harvest; this depends on the refusal | [harvest-close](harvest-close.md); [harvest position](../../../backend/crates/finance/docs/harvest-position.md) |
| Reads of balances | the harvest position lists the owners' balances **above 0** only; the stock screen hides zero balances; the farm reads its balance at a cerealista | [harvest position](../../../backend/crates/finance/docs/harvest-position.md); [farm-balance-at-grain-merchant](farm-balance-at-grain-merchant.md) |
| Non-grain products | the balance carries a `value` for the average cost, never negative | [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) |

**Important:** the refusal is also what produces the **sobra técnica** of the company's own stock, so allowing a negative there would silently change the harvest closing. The user spoke of "a entidade" (the producer); I scope the change to the **producer's (third party's) balance** and keep the company's own stock as is (Q2).

## User decisions (2026-11-04 00:35, relayed by the Maestro; logged in `docs/delivery/decisions.md`) [confirmed]

1. **Both**: weighing tickets **and** purchases/withdrawals registered by hand may take the producer's balance below zero.
2. **Warning** on the ticket and a **"Saldo negativo" badge** on the producer's stock screen. ~~A home card until resolved~~: removed by the user on 2026-11-26 (AC-7).
3. The way out: a transfer **from another producer or from the company's own stock** (a sale to the producer), either.
4. **No limit**, only the warning.
5. Tickets **already refused** by the stock are **re-sent automatically**.

## Amendment 2026-11-15: any product of a partner may go negative

**Input [confirmed]** (user, 2026-11-15 evening, at the scale in production). The ticket showed "Recusado pelo estoque — O estoque não registrou este ticket. O produtor não tem essa quantidade deste produto no estoque, e só grão pode ficar com saldo negativo. Registre a entrada do produto para ele, ou a venda se ele comprou da empresa, e depois relance o ticket." The user's answer: "a questão é que pode sim ficar negativo, apenas precisa ter um aviso no estoque, mas a entidade pode sim ficar negativo".

That refusal is ADR 0013 D1 working as written ("only `Grain`"; R7 in the SRE diagnosis `inbox/reports/farol-ticket-stock-refusal.md`). The user overrules it. This section overrides **AC-4** and every "only grain" / "non-grain keeps refusing" statement in this spec. Everything else in this spec still holds and now applies to every product.

### The new rule

- **AC-4 (replaced).** Given an outbound ticket of a **partner** (producer or sócio) of **any product** (grain, seed, feed, fertilizer, fuel, firewood, other) with a final weight above the partner's balance, when the stock answers, then the ticket becomes `Posted` ("No estoque"), the exit is recorded in full, and the balance goes below zero by the difference, as AC-1 says for grain. "Recusado pelo estoque" with `insufficient_stock` no longer happens for a partner's ticket. *[confirmed for tickets of partners; the other cases are q1 to q3]*
- **AC-4a.** Given a **withdrawal typed by hand** (a manual `Exit`) of a partner's non-grain product beyond the balance, then it behaves as for grain: the form asks for confirmation first (AC-3a; the backend's `negative_balance_unconfirmed`), and with the confirmation the balance goes negative. *(q3 default)*
- **AC-4b.** Given the **company's own stock** (any product), and the flows that already keep refusing for grain (loss, adjustment to less, `Correction` and `Sale` origin lines, field application, every reversal, including the undoing of an inbound ticket), then nothing changes: they still refuse with `insufficient_stock`. *(q1 and q3 defaults; the user's decision of 2026-11-04 01:05, Q-B, is kept)*
- **AC-4c. Cost of a non-grain balance below zero** (grain has no cost here). While a balance is negative, its value is R$ 0,00 and the stock screen shows no average cost ("—"). An exit that goes past zero takes out only the value that was left. When an entry brings the balance back above zero, only the part above zero keeps a value, at the entry's cost per unit. The exact formula is the Software Architect's call (ADR 0013 amendment). The outcome must hold: no value is ever negative, and the company's own stock is unaffected, so harvest costs and field applications do not change. *(proposal)*

### The warning in Estoque (the user's "aviso no estoque")

Where: **Estoque › Saldos** (`/estoque`, the balances screen). Who: whoever can already read balances (owner or `stock_balance:read`).

- **AC-18. Row.** A negative balance shows with its minus sign in the product's unit (sc for grain; kg, L or un otherwise), the badge **"Saldo negativo"** (warning style), and "—" as its average cost. Its **Valor** is "R$ 0,00" for a non-grain product (the value is really zero, AC-4c, and the column still adds up); grain keeps "—", as grain has no cost here. The "zerados" switch never hides it. *(AC-6, now for every product; Valor decided by the PO on 2026-11-15, S3 review point 4)*
- **AC-19. Notice at the top of the screen.** While the company has at least one negative balance, a warning notice shows above the filters:
  "**{n} saldo(s) negativo(s).** Algum parceiro tirou mais do que tinha no estoque. Para cobrir, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro."
  It has the action **"Ver saldos negativos"**, which applies the filter of AC-20. The count is of balances (partner × product × harvest), company-wide, whatever filter is on.
- **AC-20. Filter.** The filter **"Saldo negativo"** (chip, in the URL as the other filters) keeps only the negative balances. With only this filter on and nothing negative, the screen says **"Nenhum saldo negativo"** and "Nenhum parceiro está com saldo negativo agora.", with the action "Limpar filtros"; combined with other filters, the usual "Nada encontrado" applies. *(text approved by the PO on 2026-11-15, S3 review point 8; it replaces the grain-only "Nenhum produtor está devendo grão agora.")*
- **AC-20a. Negative filter and harvest.** *(PO, 2026-11-15, Peneira's C1)* Turning the negative filter on, from the notice's action or from the filter control itself, also clears the harvest filter (all harvests, including the member's default harvest), so the list shows every negative balance the notice counts: grain of any harvest and products with no harvest. After that, the member may choose a harvest again; the list then keeps only the negatives of that harvest, and "Nada encontrado" applies as in AC-20.
  - Given a member with a default harvest and a partner negative in a non-grain product, when the member presses "Ver saldos negativos", then the list shows that balance (no harvest filter in the request).
  - The same when the member turns the filter on directly.
  - Given the negative filter on, when the member then picks a harvest, then the list narrows to that harvest; the negative filter stays on.
- **AC-21. When it disappears.** The badge, the notice and the count clear **by themselves** as soon as the balance is back to 0 or above (an entry, a sale from the company, or a `Correction` from another partner). The notice disappears when no balance is negative. There is no "dismiss" button: the notice is the control that grain or a product left without cover.
- The home card (AC-7) was removed on 2026-11-26 (producers' negative balances are normal; the count is an informational card of the custom dashboard, #80). The ticket warning (AC-5) and the home card (AC-7) were decided on 2026-11-04 for grain but are **not built** at `a3b35297` (the frontend reads no `stock_negative_balance` and no `negative` field). They apply to every product and ship after the hotfix (slice H2; q5). The ticket warning was built on 2026-12-31, for the company's own grain too, with the texts of [the screen spec](../../../frontend/docs/design/screens/inventory/negative-balance.md), section 1; the mark "Saldo negativo" in [the tickets list](../../../frontend/docs/design/screens/weighing/tickets.md) and its filter, on the same day. For a non-grain product, AC-5's text reads "O saldo de {produtor} em {produto} ficou negativo em {x} {unidade}. Registre a entrada do produto ou a venda para ele para cobrir a diferença." It never says "sem safra" for a non-grain product.
- **Confirmation texts (H2, proposal of the PO, 2026-11-15; the hotfix keeps the texts as built).** The confirmation (AC-4a dialog and the API's `negative_balance_unconfirmed` message, `inventory` and `finance`) says "parceiro", not "produtor", as the notice and the empty state do: a sócio is also a partner. Its last sentence names the same ways to cover as the AC-19 notice ("Para cobrir, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro."), not only "faça uma transferência para ele". The dialog title and the backend message change together, in H2.

### Tickets already refused

- **AC-22. Relançar works.** Given a ticket `Rejected` with `insufficient_stock` of a partner (any product), when the clerk presses "Relançar" after the fix is deployed, then it follows AC-4 and becomes `Posted`, with the balance negative if it lacks stock. Nothing else is needed from the clerk. No entry or sale has to be registered first.
- **AC-23. Re-sent automatically, once.** Given the release, then the partner tickets still `Rejected` with `insufficient_stock` (any product) are re-sent once, oldest weighing first, as the 2026-11-04 rollout did (decision 5; closed harvests included, Q-C). This includes the non-grain ones that the 2026-11-04 rollout re-sent and that were refused again. Tickets of the company's own stock are never included (AC-2). *(q4 default; the hotfix may ship before this, since AC-22 already unblocks the clerk)*
- **AC-24. Text while one is still refused.** Until a ticket of this kind is relaunched, its "Recusado pelo estoque" block says:
  "O estoque recusou este ticket pela regra antiga, quando o saldo do parceiro não podia ficar negativo. Relance o ticket: ele entra no estoque e, se faltar saldo, o saldo fica negativo com um aviso em Estoque."
  Short form (what the stock said then; 2026-12-30): "o saldo do parceiro não podia ficar negativo (regra antiga)."
  The own-stock text (`OWN_STOCK_REFUSAL`, "O estoque da companhia não tem essa quantidade…") stays as it is.

### Texts that change or go (checked at `a3b35297`)

| Where | Today | After |
|---|---|---|
| `frontend/src/features/weighing/lib/ticket-view.ts:55-59` `NON_GRAIN_REFUSAL` | "O produtor não tem essa quantidade deste produto no estoque, e só grão pode ficar com saldo negativo. Registre a entrada…" | **goes**; the partner case uses the AC-24 text |
| `ticket-view.ts:17-21` `REJECTIONS.insufficient_stock` (partner, grain) | "O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket." | **replaced** by the AC-24 text (wrong since 2026-11-04 too) |
| `ticket-view.ts` `rejectionCause` | branches on own stock, then on `isGrainTicket` | own stock → `OWN_STOCK_REFUSAL`; every other `insufficient_stock` → AC-24 |
| `frontend/.../weighing-lib.test.ts:76`, `components/ticket-refusal-text-qa.test.tsx:20` | assert "só grão pode ficar com saldo negativo" | updated to AC-24 |
| `backend/crates/inventory/src/enterprise/entities/stock_balance.rs:31` | "Só o saldo de grão de um parceiro fica negativo." | "Só o saldo de um parceiro fica negativo." |
| `backend/crates/inventory/src/application/usecases/movement/register.rs:423` (`negative_balance_unconfirmed`) | "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo." | grain: unchanged; non-grain (no harvest): "O produtor não tem essa quantidade deste produto. Se lançar assim, o saldo dele fica negativo." |
| inventory docs `stock-balances.md` (Negative balances, quantity row), `tickets-and-purchases.md:11`, `movements.md:96`; OpenAPI descriptions (`movement.rs:315`, `GET /stock-balances`, tickets `negative_balance` / `stock_negative_balance`) | "a partner's grain", "a product outside grain" refuses | "a partner's balance (any product)"; the Software Architect owns the exact list (ADR 0013 amendment) |
| `register.rs:472` "Só grãos são guardados por safra." | about harvests, not balances | **unchanged** |

### Questions for the user (the team builds on the default meanwhile)

| # | Question (one line) | Default I recommend | Why |
|---|---|---|---|
| q1 | Does the **company's own stock** (Estoque da companhia) also go negative, or only producers and sócios? | **Only partners**; the company's own stock keeps refusing | "a entidade" is the producer, as on 2026-11-04 (Q-A). The sobra técnica of the closing is built from the refused own-stock loads, and the company's inputs feed harvest costs and field applications, which have no meaning below zero. |
| q2 | **Every kind of product** (insumos, lenha, sementes, ração, combustível...) or any exception? | **Every kind, no exception**, for partners | the user's sentence has no exception; a ticket only takes products in kg anyway (`product_unit_not_kilogram` stays). |
| q3 | **Which movements**: only ticket exits, or also hand withdrawals, losses, adjustments, transfers, sales, corrections? | **The same as grain today**: ticket exits and hand withdrawals (with confirmation) go negative. Loss, adjustment to less, transfer/correction out of a partner, sale from the company, field application and reversals keep refusing. | one rule for every product; the 2026-11-04 01:05 Q-B decision kept the others refusing so that covering one partner never pushes another below zero. |
| q4 | Tickets **already refused** for this reason: re-send them automatically once, or the clerk relaunches each one? | **Automatic, once**, at release (AC-23); "Relançar" by hand works anyway (AC-22) | same as decision 5 of 2026-11-04. |
| q5 | "Aviso no estoque": is the notice on Estoque › Saldos enough, or also on the ticket and a home card (as decided for grain on 2026-11-04)? | **Estoque first** (hotfix, AC-18 to AC-21); ticket warning and home card right after (H2), as already decided | the user asked for Estoque now; the rest is already decided but not built. |
| q6 | Product cost: while a partner's product is negative, its value is R$ 0,00 and the average cost "—" (AC-4c). Is that fine? | **Yes** | a partner's stock is not the company's cost; the company's own stock does not change (q1). |

### Slices (hotfix line, base `build/first-round` `a3b35297`)

| # | Slice | Contents | State |
|---|---|---|---|
| **H1** | **Hotfix: the rule + the Estoque warning + texts** | backend: AC-4, AC-4a, AC-4b, AC-4c (and the DB constraint the Architect names: it only widens, no data changes); frontend: AC-18 to AC-21 on Estoque › Saldos, AC-24 and the texts table on the ticket | **ready** on the defaults |
| H2 | Ticket warning (AC-5), every product (the home card AC-7 was removed on 2026-11-26) | after H1 | ticket warning built 2026-12-31, with the shortcut to the transfer that covers the balance (AC-8), also on the row of Estoque › Saldos; the withdrawal typed by hand says the balance before and after it, 2026-12-31 |
| H3 | Automatic re-send of the tickets already refused (AC-23) | after H1; q4 | ready on the default; may ship with H1 if it fits |
| H4 | Confirmation on the **grain purchase form** (AC-3, AC-3a): the form answers `negative_balance_unconfirmed` with the same confirm dialog as AC-4a and resends with `confirm_negative_balance: true` | pre-existing gap since 2026-11-04 (not widened by the hotfix: a purchase is grain-only); design already in `negative-balance.md` §4; needs the S4 dialog reusable outside `inventory` (ownership: Architect/Maestro) | **proposed**, recommended right after H1, not in the hotfix; **the user decides** if it joins the hotfix |

Minimal hotfix if time is short: the backend part of H1 plus the AC-24 text. The clerk can relaunch the refused tickets at once (AC-22). The Estoque badge and notice follow in the next deploy. That cut leaves negatives with no warning in Estoque, which is not the user's rule, so it is a stopgap of hours, not a release.

### Existing data

No non-grain balance is negative today, so no data changes. The change only **widens** what a balance may hold. The Database Architect confirms this in the ADR 0013 amendment (Prancheta, `build/arch-negative-any-product`).

## Recommended behavior (proposal, after the answers)

A third-party owner's (producer's) balance may go **below zero** when the exit comes from an **outbound weighing ticket** or from a **purchase or withdrawal registered by hand**; the movement is recorded in full and the system warns. The company's own stock, non-grain products, and the other hand movements keep refusing until the user says otherwise (Q-A, Q-B). One risk the user should know: by hand, a typing mistake (a purchase of 1.000 sc instead of 100) now registers silently as "grain the producer does not have"; I propose a confirmation in the form (AC-3a) in addition to the warning afterwards.

## Questions still open for the user (short, one line each)

Q-A. **The company's own stock** (not a producer): keep refusing when it would go below zero, because those refused loads become the "sobra técnica" of the harvest closing? *(recommendation: yes, keep; you did not say otherwise)*
Q-B. **Other hand movements** that take grain out of a producer's balance: a loss, an adjustment to less, a transfer out, a fixation. Which may also go negative? *(recommendation: fixation yes, as it is a purchase; loss, adjustment and transfer out no, so the transfer that covers one producer cannot push the other below zero)*
Q-C. **Tickets already refused, sent again automatically:** once, when this goes live, in order of weighing, only for producers (never the company's own stock), and leaving out tickets of a **harvest already closed** (you decide those one by one)? *(recommendation: yes to all)*
Q-D. **Reports:** the harvest position lists the negative balances in a group "Devendo", not netted against the positives; and the farm sees a negative at the cerealista as negative? *(recommendation: yes to both; shown as proposed until you answer)*

Answered and no longer asked: tickets only or also by hand (answered: both), where to warn (answered), where the transfer comes from (answered: either), limit (answered: none), what to do with refused tickets (answered: automatic).

## Slices

| # | Slice | Depends on | State |
|---|---|---|---|
| 1 | **A producer's balance may go below zero** on an outbound ticket and on a purchase or withdrawal registered by hand (AC-1, AC-3, AC-3a, AC-4, AC-13, AC-14) | a schema delta of the balance rule (Database Architect, via the Maestro); the Software Architect for the hand flows | **ready** (decided by the user) |
| 2 | **The warning and the way out**: ticket, producer's stock screen badge (AC-5, AC-6, AC-8, AC-9; AC-7 removed 2026-11-26) | slice 1 | **ready** (decided by the user); starts with slice 1 |
| 3 | **Tickets already refused sent again automatically** (AC-12) | slice 1; Q-C | specified; blocked by Q-C |
| 4 | **Reports and reads** (harvest position, the farm's view, export, assistant) (AC-10, AC-11, AC-15, AC-16) | slice 1; Q-D | specified; blocked by Q-D (proposed meanwhile) |

## 1. The ticket posts below zero

- **AC-1.** Given an outbound weighing ticket of a **third-party owner** (a producer) with a final weight above his balance of that product and harvest, when the stock answers, then the ticket becomes `Posted` ("No estoque"), the exit is recorded in full, and the owner's balance is negative by the difference. No "Recusado pelo estoque" for this reason.
- **AC-2.** Given an outbound ticket of the **company's own stock** beyond its balance, then it is still refused (`insufficient_stock`) and becomes the sobra técnica at the harvest closing, unchanged ([harvest-close](harvest-close.md)). *(Q-A, kept until the user says otherwise)*
- **AC-3.** Given a **purchase from a producer** or a **withdrawal** (an exit of a producer's grain) registered by hand, or a fixation of his purchase contract, beyond his balance, then it is recorded in full and his balance goes negative, as a ticket does (AC-1). Given a loss, an adjustment to less, a transfer out of a balance, a field application or the reversal of an entry, beyond the balance, then it is still refused with 422 `insufficient_stock` ("Saldo insuficiente."); when the owner is already negative the message adds "O saldo de {nome} está negativo." *(Q-B; the second half is a proposal)*
- **AC-3a.** *(proposal)* Given a purchase or withdrawal typed by hand that will take the producer below zero, then before saving the form says "Este lançamento deixa o saldo de {nome} negativo em {x} sc. Confirmar?" and saves only after the clerk confirms; the same through the assistant's preview (AC-24 of the assistant spec). A ticket (the scale measured it) has no such step.
- **AC-4.** *(superseded on 2026-11-15 by the Amendment: a partner's balance of any product may go negative)* Given a product that is not grain (fuel, fertilizer, seed), then nothing changes: the balance and its average cost never go negative.
- **AC-5.** Given the ticket posted below zero, then its screen says, in pt-BR: "O estoque de {produtor} ficou negativo em {x} sc. Registre uma transferência para cobrir a diferença." with the actions of AC-8, and the ticket list marks it "Saldo negativo". The same warning appears on the form of a purchase or withdrawal after saving.

## 2. The warning and the way out

- **AC-6.** Given the producer's stock screen, then a negative balance is **shown** (with the minus sign and the badge "Saldo negativo"), is **never hidden** by the "hide zero" filter, and the screen has a filter "Saldo negativo". *(decided)*
- **AC-7.** ~~Given a member who can read stock balances, then the home page shows the card "Saldos negativos" … until resolved.~~ **Removed (user, 2026-11-26):** producers' negative balances are normal, so the home has **no** "Saldos negativos" alert card, in "Avisos" or anywhere else; the producer's negative balance is shown by the ticket warning (AC-5) and the stock screen's badge and filter. A member who wants the count adds the informational card "Saldos negativos (quantidade)" of the custom dashboard ([custom-dashboard](custom-dashboard.md), #80, Q-A). *(decided)*
- **AC-8.** Given a negative balance, then the clerk covers it with a transfer that already exists: a **sale** from the company's own stock to the producer (which `finance` bills at the lousa plus the markup) or a **correction** from another producer's balance; either (decided); the screen offers both from the warning. No new kind of movement is created, and the source of a correction must hold the quantity (AC-3).
- **AC-9.** Given the balance back to 0 or more, then the warning, the mark and the card count clear **by themselves**; the ticket stays "No estoque". Given a balance still negative, the warning stays, however many tickets contributed.

## 3. Reads, reports, tickets already refused

- **AC-10.** Given a producer with a negative balance, then he cannot sell, be bought from (a purchase, a fixation) or withdraw more until it is covered (AC-3); a **sale** to him from the company's stock, the way out, is allowed.
- **AC-11.** Given the harvest position, then the owners' balances list the negative ones too, in a separate group "Devendo", **not netted** against the other balances; the totals of positives do not change, and a new line shows the sacas owed in total. *(Q-D)*
- **AC-12.** Given the release, then the tickets already `Rejected` with `insufficient_stock` of third-party owners are **sent again automatically**, **once**, in order of weighing, each following AC-1; tickets of the company's own stock are never part of it (AC-2), and tickets of a harvest already **closed** are left out and listed for the clerk to decide one by one *(Q-C; the exclusion is a proposal)*. The result is recorded (how many sent, how many left out) and visible to the owner; a ticket that fails for another reason stays `Rejected` with that reason. Afterwards nothing is refused for this reason, so nothing waits any more.
- **AC-13.** Given two tickets of the same producer arriving at once, then both are recorded and the balance is the exact sum (no lost update, no double warning); the order of arrival decides nothing.
- **AC-14.** Given audit and permissions, then the ticket's stock answer and the transfer are audited as today; seeing the warning needs the permission to read stock balances; every figure belongs to one company (another company's producer never shows).
- **AC-15.** Given the stock export and the assistant, then the balances list negative values as they are (the assistant reads them with the permission of the member).
- **AC-16.** Given the farm's read of its balance at a cerealista, then a negative balance is shown as negative with the note "Saldo negativo: o cerealista tem grão retirado a mais." *(Q-D; proposal)*

## Existing data and risk (for the Database Architect)

No balance is negative today, so no data changes. The rule "a balance is never negative" is a database `CHECK` and a domain rule; relaxing it only for third-party grain balances is a **widening**, not a loss of data, but it touches the foundation of the ledger. The Database Architect and the Software Architect decide how to keep the company's own stock and non-grain products strictly non-negative; I specify the outcome only.

## Not part of this (noted)
- The board line "Review #32 Q1/Q2" (a refused ticket corrected after the closing; the sobra entering stock at cost 0) is a different question and is unchanged.
- Charging a fee or interest on a negative balance; notifying the producer by WhatsApp.
