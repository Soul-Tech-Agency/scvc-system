# Manual movements on a partner's negative balance, atomic stock batches, preview parity

**Status:** **specified 2026-11-19**; the user answered Q-1 to Q-5 on 2026-11-19 ~02:15 (as recommended, Q-3 with a change; see [Answered questions](#answered-questions)). S1 **ready**. S2 **ready**; its mechanism is ADR 0031 (Prancheta). S3 **specified** (decided as a next step). Making "Estornar" work on manual adjustments is a separate item, [#83](reverse-manual-adjustment.md).
**Backlog:** #82 (number proposed; the Maestro confirms). Related: #83.
**Line:** hotfix-style, on `build/first-round` @ `847bdbad`.
**Modules:** `inventory` (the balance rule, `POST /movements`), `mcp` (`preview_write`, `apply_confirmed`), `auth` (assistant confirmations), `audit`, frontend (`/estoque/movimentos/novo`).
**Company kinds:** those that keep partners' stock (grain merchant).
**Input:** the user's request of 2026-11-19 ~01:50, verbatim in `inbox/specs/negative-manual-movements-atomic-batch.md`, logged in `docs/delivery/decisions.md`.
**Extends:** [negative-producer-balance](negative-producer-balance.md) (#72, ADR 0013 and its Amendment 1). This spec overrides #72's AC-3 and AC-4b only for the two movements named in AC-1. It also amends [mcp-assistant](mcp-assistant.md) AC-14 and AC-24 for stock movements (AC-14 to AC-24 below).
**Rules linked, not copied:**
- [stock balances, Negative balances](../../../backend/crates/inventory/docs/stock-balances.md)
- [movements](../../../backend/crates/inventory/docs/movements.md)
- [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md)
- [products and harvests, the `reason` guard](../../../backend/crates/inventory/docs/products-and-harvests.md)
- [assistant writes](../../../backend/mcp/CLAUDE.md)
- [ADR 0013](../../adr/0013-negative-producer-balance.md)

**Labels:**
- **[confirmed]**: the user said it.
- **[proposal]**: my recommendation; the user may change it.
- **[assumption]**: unchecked.
- **[blocker]**: stops a slice from being marked ready.

No production data and no production call is used in this spec or its tests.

## Problem [confirmed]

1. **A manual movement cannot take from a partner who is already negative.**
   - A `Correction` transfer and a decrease adjustment are refused with `insufficient_stock` ("Saldo insuficiente"), even with `confirm_negative_balance: true`. This happens through the API, the assistant and the form.
   - The form shows "Disponível: −139.634,94 kg" and blocks.
   - **Real case:** a corn swap between two partners, recorded in the operational spreadsheet. The source partner had loaded out more than he had.
2. **An assistant batch was applied in part.**
   - Two adjustments formed one logical swap: a decrease on A and an increase on B.
   - Only the increase was written, so the stock grew by 75.926,04 kg with no counterpart.
3. **The preview accepted what the write refused.**
   - It accepted a `reason` over 200 characters.
   - It accepted an adjustment that then failed with `insufficient_stock`.

## What exists today (checked in the docs and code on `847bdbad`)

| Where | Today | Source |
|---|---|---|
| Which lines may take a partner below zero | a ticket `Exit`, a manual `Exit` (a withdrawal, with `confirm_negative_balance`), and the origin of a `Purchase` transfer; one place decides (`stock_policy::may_go_negative`) | [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) |
| Which lines still refuse | the company's own stock (any movement; for grain, reversed 2026-12-17 for manual movements, see #145), losses, adjustments, the origin of `Correction` and `Sale`, every reversal | same |
| Reversal | `POST /movements/{id}/reverse` only for `Purchase`/`Sale` transfers and input-purchase entries; a `Correction` is undone with another `Correction`; **an adjustment has no reversal** (it is undone with an adjustment the other way) | [transfers and reversals](../../../backend/crates/inventory/docs/transfers-and-reversals.md) |
| Confirmation | `negative_balance_unconfirmed` (422) exists for the manual `Exit`; the form asks with the shared dialog "O saldo do produtor vai ficar negativo" and resends with the flag; the message carries no numbers | [movements, Errors](../../../backend/crates/inventory/docs/movements.md); `frontend/src/components/shared/negative-balance-confirm.tsx` |
| Balance key | owner × product × harvest; for grain the harvest may be "sem safra"; other products are always "sem safra"; each key is its own balance, never netted | [stock balances](../../../backend/crates/inventory/docs/stock-balances.md) |
| `reason` | trimmed; `invalid` over 200 characters or with a control character | [products and harvests](../../../backend/crates/inventory/docs/products-and-harvests.md) |
| Assistant batch | each item commits on its own; the ones created stay created (mcp-assistant AC-14); the rules are checked at the write, not in the preview (AC-24); only `finance_purchase_register` reads the balance in its preview (#72 AC-3b) | [mcp-assistant](mcp-assistant.md); [assistant writes](../../../backend/mcp/CLAUDE.md) |

## Principles (binding on every slice)

1. ~~**The company's own stock is never negative.** No flag, screen or assistant changes this. It is still the source of the harvest's sobra técnica. *[confirmed]*~~ **Reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md)): the company's own **grain** stock may go below zero by a confirmed manual movement, as a partner's; non-grain and scale tickets keep refusing.
2. **A partner goes below zero only by an explicit confirmation**, on the screen or through the assistant's preview, never by default. *[confirmed]*
3. **The ledger stays append-only.** A mistake is fixed by a new movement, never by an edit or SQL. *[confirmed]*
4. **A logical operation on stock is written whole or not at all.** *[confirmed preference: atomic by default for stock movements]*
5. **What the preview accepts is what the write accepts**, at the moment of the preview. *[confirmed]*

## Slices

| # | Slice | AC | State | Depends on |
|---|---|---|---|---|
| **S1** | Manual `Correction` transfer and decrease adjustment may take a partner below zero, with confirmation. The refusal carries the current and resulting balance. The form shows a confirmation step. Company stock unchanged. Audit. | AC-1 to AC-13 | **ready** | the Architect's contract for the error payload (AC-6) |
| **S2** | Assistant: stock-movement batches all-or-nothing; the stock-movement preview runs the write's validations, balances included, and shows current → resulting balance | AC-14 to AC-24 | **ready**; mechanism by ADR 0031 | S1 (the flag and the payload); ADR |
| S3 | Preview parity for field validations (length, format, required) of **every** assistant write, not only stock | AC-25, AC-26 | **specified** (decided as a next step, Q-5, 2026-11-19); after S2 | S2's mechanism |

**Recommendation:** S1 and S2 ship together on the hotfix line.
- S1 alone would let the user fix the case on the screen.
- But it leaves the assistant able to write half a swap again, as in problem 2.

## Acceptance criteria

Examples use the user's case:
- **partner A:** Milho, harvest "Milho safrinha 2026", balance −139.634,94 kg;
- **partner B:** any balance;
- **movement:** 75.926,04 kg, occurred_at 2026-09-29.

Numbers show in pt-BR, in the product's unit (kg in the movement form, as today).

### S1. Which movements may take a partner below zero

- **AC-1. Correction transfer from a partner.** *[confirmed]*
  - Given a `Transfer` with purpose `Correction` whose origin is a partner's balance, and the quantity is above that balance (whether the balance is positive, zero or already negative), when it is sent with `confirm_negative_balance: true`, then it is registered in full.
  - The origin balance becomes `current − quantity`; in the example, A goes from −139.634,94 kg to −215.560,98 kg, and B gains 75.926,04 kg.
  - This holds for a correction between two partners, between two harvests of the same partner (or to/from "sem safra"), or both.
- **AC-2. Decrease adjustment of a partner.** *[confirmed]*
  - Given an `Adjustment` with direction `decrease` on a partner's balance, above that balance, when it is sent with the flag, then it is registered and the balance goes below zero, or further below.
- **AC-3. Without the flag, refused, with the numbers.** *[confirmed]*
  - Given the same movement without the flag, then nothing is written. It answers 422 `negative_balance_unconfirmed` (the code already used by the manual `Exit`). The error carries:
    - the balance key: partner, product, harvest or "sem safra";
    - the **current** balance;
    - the **resulting** balance.
  - The form and the assistant use these to offer the confirmation.
  - This replaces today's `insufficient_stock` for these two movements on a partner's balance.
  - The quantities follow #72's visibility rule: only for the owner or a member with `stock_balance:read`; otherwise `null`, with the message still saying the balance will go negative (AC-11).
- **AC-4. Company stock never.** *[confirmed]* **Reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md) AC-1 to AC-5): below, it holds only for a product outside `Grain`.
  - Given either movement with the company's own stock (`owner_id` null) as the origin or the adjusted balance, beyond its balance, then it is refused with `insufficient_stock` ("Saldo insuficiente no estoque da companhia."), with or without the flag. Nothing is written.
  - The error also carries the current balance *[proposal]*, so the form shows what is available. No confirmation is offered.
- **AC-5. Other movements unchanged.** *(decided, Q-1, 2026-11-19)*
  - These keep their current rules (#72 AC-4b), whatever the flag:
    - loss;
    - `Sale` origin (always the company's stock);
    - field application;
    - `Purchase` reversal and `Sale` reversal;
    - a transfer to another company.
  - The manual `Exit` and the purchase keep their existing confirmation.
- **AC-6. The flag where it is not needed.**
  - Given the flag on a movement that leaves every balance at 0 or above, then it is registered normally. The flag is ignored and the audit does not mark a confirmation.
  - Given the flag on a movement kind or owner that may not go negative (AC-4, AC-5), then the usual refusal applies.
- **AC-7. The confirmation covers the movement, not a number.** *[proposal, as #72 today]*
  - Between the confirmation and the write, another movement (a ticket) may change the balance. The write still goes through with the flag.
  - The answer's `negative_balances` reports the real balance after it, as for every movement today.
  - The check before the write is advisory; the write itself is the authority.
- **AC-8. Harvest and "sem safra" are separate balances.**
  - Given A negative in "Milho safrinha 2026" and positive "sem safra", then a correction from the harvest balance asks for the confirmation on the harvest balance only. It never nets with the "sem safra" balance, and the reverse holds too.
  - The confirmation names the harvest, or "sem safra" for grain without harvest and for every non-grain product.
- **AC-9. Any product.**
  - The same rule holds for a partner's non-grain product (#72 Amendment 1). The text says "deste produto" instead of the harvest, as the manual `Exit`'s message does today.

### S1. Undoing a movement that took a partner below zero

- **AC-10. Undo by the opposite movement.**
  - The ledger is append-only, so each kind is undone by a new movement:
    - **a decrease adjustment** is undone by an increase adjustment of the same key and quantity. It is always allowed, since it adds.
    - **a Correction A → B** is undone by a Correction B → A. B's side follows AC-1: if B no longer holds the quantity and B is a partner, it needs the confirmation; if B is the company's stock, it is refused (AC-4).
    - **a Purchase or Sale** keeps its reversal route and today's rules (AC-5).
  - In every case, the original movement stays, the badge and notice of #72 AC-18 to AC-21 clear by themselves once the balance is back to 0 or above, and the reason of the new movement says what it undoes.
  - **The reason cites the id of the wrong movement**, not only its date. *(decided, Q-3, 2026-11-19)* The form and the assistant pre-fill it, as "Desfaz o movimento {id} de {data}.", and the member may add to it. The 200-character limit still applies. *[proposal: the pre-fill text]*
  - Making adjustments reversible through "Estornar" (`POST /movements/{id}/reverse`), linked to the original movement, is **not** part of this spec. It is backlog item [#83](reverse-manual-adjustment.md) (user, 2026-11-19).

### S1. What the user sees on the screen

- **AC-11. Before sending.**
  - Given the movement form (`/estoque/movimentos/novo`), a transfer with purpose Correção or a decrease adjustment, and an origin partner whose balance does not cover the quantity, the form **no longer blocks**.
  - Next to "Disponível: {saldo}" it shows a warning: "O saldo de {parceiro} vai ficar negativo." The submit button stays enabled.
  - Given the company's stock as the origin, the form still blocks, with "Disponível: {saldo}" and "Saldo insuficiente no estoque da companhia." as today. **Reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md) AC-11): it blocks only for a product outside `Grain`.
- **AC-12. The confirmation step.**
  - Given the 422 of AC-3, then the confirmation dialog opens (the shared dialog of the manual `Exit` and the purchase).
  - It shows, in the product's unit:
    - the partner;
    - the product;
    - the harvest, or "sem safra";
    - the **current** balance;
    - the quantity moved;
    - the **resulting** balance.
    - Example: "Saldo de {parceiro} em Milho, safra Milho safrinha 2026: hoje −139.634,94 kg; depois deste lançamento, −215.560,98 kg."
  - For a transfer it also names the destination and its resulting balance.
  - When the balance is already negative, the title says it **fica mais negativo**. The exact words are the Product Designer's; the meaning is binding.
  - "Lançar assim" resends with the flag. "Voltar" returns to the form with everything kept.
  - For a member without `stock_balance:read`, the dialog has no numbers and still lets them confirm, as the manual `Exit` does today.
- **AC-13. Audit.**
  - Given a movement registered with a confirmed negative balance, then its audit record says:
    - that the negative was **confirmed**;
    - by whom (the actor);
    - through which channel (screen or assistant);
    - the resulting balance (`after.negative_balances`, as today).
  - A movement where the flag was ignored (AC-6) is not marked.
  - Whether this needs a new column or fits the audit payload is the Database Architect's call *[proposal: the payload, no migration]*.

### S2. Assistant: atomic stock batches

- **AC-14. All or nothing.** *[confirmed preference; mechanism by ADR]*
  - Given a confirmed assistant batch of stock movements (`POST /movements` items), when any item fails at the write, then **no item of the batch is written**.
  - Each item answers either its own error or "Não aplicado: o lote foi desfeito porque o item {n} falhou."
  - The stock is never left with half an operation. In the user's case: neither B's increase nor A's decrease.
- **AC-15. Always atomic, no opt-out.** *(decided, Q-2, 2026-11-19)*
  - Stock-movement batches are always atomic.
  - A member who wants independent movements asks for separate previews.
- **AC-16. Mixed batches.** *(decided, Q-4, 2026-11-19)*
  - Given a preview that mixes stock movements with other operations (a title, a partner), then the preview is refused whole, with: "Movimentos de estoque vão numa prévia só deles. Separe os outros lançamentos." No token is issued.
- **AC-17. Token after a failed atomic batch.** *[proposal]*
  - Given an atomic batch that was undone, then its token is used. Sending it again answers the first result, as mcp-assistant AC-14 says.
  - The member corrects and asks for a new preview.
- **AC-18. Unknown outcome.**
  - Given a network failure or a server error during an atomic batch, then the whole batch is reported once as "Não confirmado; confira na tela."
  - The batch was all written or none of it, never part. It is never retried with that token.
- **AC-19. Other batches unchanged.**
  - Batches without stock movements keep mcp-assistant AC-14: each item on its own.
  - The 100-item and 300-writes-per-hour limits are unchanged, and each item counts as one write.
- **AC-20. Suggest a transfer for a swap.** *[proposal]*
  - Given a preview with a decrease adjustment on one partner and an increase adjustment on another, of the same product, harvest and quantity, then the preview adds a line: "Isso parece uma troca entre parceiros. Uma transferência de correção registra a troca num só movimento."
  - It does not block.

### S2. Assistant: the preview runs the write's checks

- **AC-21. Same validations.** *[confirmed]*
  - Given a stock-movement preview, then before any token is issued, each item goes through the same checks as the write:
    - the schema and required fields;
    - field limits: the `reason`'s 200 characters and control characters, a quantity ≠ 0, dates;
    - that the product, partner, harvest and company exist and are of this company;
    - the member's permission;
    - the purpose matching the lines;
    - the balance rule of AC-1 to AC-5.
  - Any failure makes the preview not ready, with no token, and the item's code and pt-BR message are the same as the write would give. For example, the `reason` is refused in the preview, not at the apply.
- **AC-22. Balances in the preview.**
  - Each item line that takes from a balance shows that balance's current → resulting value, read with the member's permissions (none without `stock_balance:read`, as AC-3).
  - Earlier items of the same batch count in sequence; for example, two items from A add up.
  - When a partner's balance ends below zero, the item adds: "Saldo negativo: este lançamento deixa o saldo de {parceiro} em {produto}, safra {safra} (or "sem safra"), em {resultante} (hoje: {atual}). Ao confirmar, ele é lançado mesmo assim."
  - Only then does the body carry `confirm_negative_balance: true`, bound by the batch hash, as the purchase enricher does (#72 AC-3b).
  - The model's own flag is always dropped.
- **AC-23. Company stock in the preview.**
  - Given an item that would take the company's stock below zero, then the preview is not ready, with "Saldo insuficiente no estoque da companhia." and the available quantity.
  - It never shows a confirmation for it.
  - **Reversed 2026-12-17 for manual grain movements, see #145** ([company-negative-grain-balance](company-negative-grain-balance.md) AC-12): this AC holds only for a product outside `Grain`; for grain the preview is ready, with the confirmation.
- **AC-24. The write still decides.**
  - The preview reflects the moment it was made. At the apply every check runs again. If one fails there (a ticket in between, a harvest removed), the atomic batch writes nothing (AC-14).
  - If a balance cannot be read in the preview, the preview says: "Não foi possível conferir o saldo de {parceiro} agora. Se o lançamento deixar o saldo negativo, ele não será lançado." It carries no flag, as #72 AC-3b does.
- **AC-24a. Member without `stock_balance:read`: field checks kept, balance hidden.** *(PO, 2026-11-19, ADR 0031 delta review D-2; team-level choice)*
  - Given a member who may register movements but not read balances, then the preview still runs every check of AC-21 that does not depend on a balance: the schema, the `reason`'s length and control characters, existence, permission, the purpose.
  - Such a failure makes the preview not ready, with the write's message, as for any member. Problem 3 never depends on a permission.
  - Only the balance result is hidden:
    - no current or resulting value;
    - no "Saldo negativo" line;
    - no refusal for a balance;
    - no confirmation flag.
  - The item shows: "Não foi possível conferir o saldo de {parceiro} com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado."
  - The write decides the balance (AC-24). A movement that needs a confirmation fails at the apply, and the atomic batch writes nothing (AC-14).
  - Such a member registers it on the screen, which asks for the confirmation without numbers (AC-12), or asks a member who can read balances.
  - **Rejected alternative:** dropping the whole preview check for these members. It would bring Problem 3 back (a 201-character `reason` failing only at the apply).

### S3 (decided as a next step). Preview parity for every assistant write

- **AC-25.** Given any assistant write (not only stock), then the preview applies the operation's field validations (length, format, required, control characters) and refuses the item with the write's message before any token.
- **AC-26.** The business rules of other modules stay checked at the write (mcp-assistant AC-24) until each is listed here.

## Edge cases (summary; each maps to an AC)

| Case | Outcome | AC |
|---|---|---|
| Partner positive, correction above the balance | confirmation; goes negative | AC-1, AC-3 |
| Partner already negative, correction or decrease | confirmation; more negative | AC-1, AC-2 |
| Company stock as origin, with or without the flag | refused, `insufficient_stock`, current balance shown | AC-4 |
| Negative in a harvest, positive "sem safra" | only the harvest balance is checked; never netted | AC-8 |
| Correction between two harvests of the same partner | origin follows AC-1 | AC-1 |
| Non-grain product of a partner | same rule, "deste produto" | AC-9 |
| Loss, field application, purchase or sale reversal | unchanged | AC-5 |
| Undo a decrease that took a partner negative | increase adjustment, always allowed | AC-10 |
| Undo a correction A → B after B used the grain | Correction B → A; B (a partner) needs the confirmation | AC-10 |
| Ticket lands between the confirmation and the write | written; real balance reported | AC-7 |
| Member without `stock_balance:read` | confirms without numbers | AC-3, AC-12 |
| Assistant batch: one item fails | nothing written | AC-14 |
| Assistant batch mixing stock and a title | preview refused | AC-16 |
| `reason` of 201 characters in a preview | preview not ready, same message as the write | AC-21 |
| Two decreases of A in one preview | the second counts after the first | AC-22 |

## Company isolation and permissions

- Every check, preview and write reads only the active company's balances. A partner, product or harvest of another company answers `not_found`, and the answer never tells whether it exists (as today).
- Registering needs `movement:create` (or owner), as today. The numbers in the error, the form and the preview need the owner or `stock_balance:read`, as in #72.
- The assistant acts with the member's permissions in that company. The consent `full` is still required for writes.

## Operational follow-up (not a slice) [confirmed]

The plan after the deploy (user, 2026-11-19 ~02:15) is applied in production **only after the user's explicit "pode aplicar"**, on a preview shown to them:

1. **Undo the increase on the receiving partner (B)** with a decrease adjustment of 75.926,04 kg on B, with the same product and harvest. Its reason cites the id of the wrong increase movement (AC-10).
2. **Register the correction transfer** from the source partner (A) to B: 75.926,04 kg, 2026-09-29, purpose correction. If A's balance does not cover it, this needs the confirmation of AC-1.

Steps 1 and 2 are two separate operations. Each is one movement, so each is whole by itself.

## Answered questions

The user answered on 2026-11-19 ~02:15 ("ok nas 5"; `docs/delivery/decisions.md`).

| # | Decision |
|---|---|
| Q-1 | (a) only the Correção transfer and the decrease adjustment may take a partner negative, on confirmation; everything else keeps refusing (AC-5) |
| Q-2 | (a) stock batches in the assistant are always all-or-nothing, with no opt-out (AC-15) |
| Q-3 | (a) **with a change**: the wrong increase is undone with a decrease adjustment on the same partner, and its reason must **cite the id of the wrong movement**, not only the date (AC-10). New backlog item: "Estornar" works on manual adjustments, linked to the original movement ([#83](reverse-manual-adjustment.md)) |
| Q-4 | (a) a preview that mixes stock with other records is refused and must be split (AC-16) |
| Q-5 | (a) field-limit parity for every assistant write, as a next step (S3) |

## Notes for the team (via the Maestro)

- **Architect (ADR):**
  - extend `may_go_negative` to a confirmed `Correction` origin and a decrease `Adjustment` of a partner;
  - the 422 payload (key, current, resulting; visibility per AC-3);
  - the atomic batch mechanism (one transaction across the batch's `POST /movements`, or a batch route) and how the confirmation token records an undone batch (AC-17);
  - the preview's validation mode (AC-21), for example a validate-only path in the API that runs the same usecase without committing;
  - the order of balance locks in an atomic batch (ADR 0013's one-statement-per-line rule and key order).
- **DBA:** a migration only if the audit cannot carry "confirmed by whom, channel" (AC-13). No balance data changes; the `CHECK` already allows a partner below zero.
- **Backend:** tests first:
  - the user's two rejected cases on a local copy, never production;
  - company stock with the flag;
  - harvest vs "sem safra";
  - the partial-batch case (it must write nothing);
  - the 201-character `reason` in a preview.
- **Product Designer:** the inline warning (AC-11) and the dialog's balance lines (AC-12), already-negative wording, the destination line of a transfer.
- **QA:** AC-14 with a failure injected on the first item **and** on the last; AC-7 with a ticket in between.
