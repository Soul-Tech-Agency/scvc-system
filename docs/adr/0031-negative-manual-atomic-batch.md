# ADR 0031: Manual movements on a partner's negative balance, atomic stock batches, validate-only preview

**Status:** **accepted** (2026-11-19; proposed and amended the same day). Not built.
- **User decisions (2026-11-19 ~02:15, "ok nas 5"; `docs/delivery/decisions.md`):** the spec's Q-1..Q-5 as the PO recommended, with one change to Q-3:
  - Q-1: only `Correction` transfers and decrease adjustments are added (D1);
  - Q-2: stock batches are always all-or-nothing, with no opt-out (D4);
  - Q-3: the wrong increase is undone by a decrease adjustment on the same partner, **whose reason cites the id of the wrong movement**, not only the date (D7); "Estornar" for manual adjustments is a new backlog item, outside this ADR;
  - Q-4: a preview mixing stock movements with other records is refused and must be split (D4);
  - Q-5: validate-only previews for every assistant write are the next step, S3 (D5).
- **Accepted after the reviews:** Ferrolho **Approved** (delta on 5e68ce48) and Alicerce **Approved** (confirmation on 0712ad84; "no migration" holds). **L-2 (integration keys) is recorded as "refuse", pending the user's confirmation** (D2); if the user chooses "allow", the D2/D4 integration-key rules change and Ferrolho checks that the audit actor shows the integration key.
- **Reviews:** Ferrolho (`inbox/reports/ferrolho-negative-manual.md`, Changes Required on d0b12947) folded on 2026-11-19: M-1, L-1, L-3 and I-1..I-6 resolved; **L-2 is written on "refuse" (recommended) and is pending the user's decision** (D2). Alicerce's review is still running.
- **Final amendment (2026-11-19):** Alicerce's review (`inbox/reports/alicerce-negative-manual.md`, Changes Required on 5e68ce48: M-1, M-2, L-1..L-4, I-1..I-3), Ferrolho's delta (Approved; D-1..D-3) and the PO's AC-24a (`build/po-negative-manual` @ 1dfcc1d7) folded. **L-2 stays "refuse", pending the user.** The changes that touch S1 (`POST /movements`) are marked **[S1]**.
- **Gates (build):** backend QA, Ferrolho's implementation gate (S1 and S2), frontend QA. **Pre-S2-merge QA gate:** a measured p95 of a 50-movement preview (`POST /movements/batch/preview`), reported by Bigorna/QA from the backend tests or a local run, with the lock-hold time; S2 does not merge without it (Alicerce L-2).
- **Base:** `build/first-round` @ 847bdbad (production line). It ships as a hotfix-style slice: S1 (screen and API) first, then S2 (assistant).

**Spec:** `docs/product/features/negative-manual-movements.md` (Bússola, `build/po-negative-manual` @ 41a25a90, backlog #82), cited as AC-n. Its "Notes for the team" are answered here: the 422 payload (D3), the atomic mechanism and the token (D4), the validate-only preview (D5), and the lock order (D4).
**Source:** `inbox/specs/negative-manual-movements-atomic-batch.md` (the user's request, verbatim); `docs/delivery/decisions.md` (2026-11-19 ~01:50).
**Related:** ADR 0013 (negative producer balance; one statement per line, key order; balance visibility D9); the hotfix "any product of a partner may go negative" (2026-11-16); ADR 0004 (assistant operations and classes); the purchase H4 confirmation (`negative-balance-confirm.tsx`, MCP AC-3b).
**Contract fragment:** `docs/adr/0031-negative-manual-atomic-batch.openapi.yaml`.

**Amendment 2026-12-30 (EST-10):** the company's own grain may go below zero too. In D1 and AC-4, `Never` holds only for its other products: own grain follows the partner's rows, with the same confirmation, plus a manual loss and the origin of a manual `Sale`. Only a person confirms: an integration key and the assistant still get `insufficient_stock`. See Negative balances in [inventory stock balances](../../backend/crates/inventory/docs/stock-balances.md).

## Context

- **The rule lives in one pure function.** `inventory::enterprise::stock_policy::may_go_negative(movement, line)` is true only for a decreasing line of a partner (`owner_id` set) whose flow is a ticket or manual exit, or a `Purchase` transfer. Two places call it:
  - the usecase pre-check `RegisterMovementUseCase::check_negative_balance`, which reads the balance **outside** the transaction and answers `negative_balance_unconfirmed` when the flag is missing;
  - the repository's `apply_lines`, which inside the transaction either calls `decrease_below_zero` (allowed) or `decrease` (refused: `Registration::InsufficientStock`).

  A `Correction` transfer or a decrease adjustment is not an allowed flow, so it always reaches `decrease` and fails with `insufficient_stock`, with or without `confirm_negative_balance` (Problem 1).
- **The error envelope** is `{ error: { code, message, field?, reason? } }` (`shared_kernel::http::ErrorDetail`). It carries no numbers today.
- **The assistant's batch is not one transaction.** `apply_confirmed` (MCP, `mcp/src/writes.rs`) sends each item as its own HTTP request, with the header `<confirmation>; item=<i>; batch=<sha>`, and continues after a failed item. Each request is its own database transaction, so a 2-item batch can be half applied (Problem 2).
- **The repository already registers a slice of movements in one transaction.** `MovementRepository::register(&[Movement], …)` locks every balance line of every movement in **key order** (`apply_lines` sorts by `(balance_key, movement index, line)`), one statement per line (ADR 0013). Audit actions and outbox events are written in the same transaction.
- **The preview does not run the write.** `preview_write` checks the JSON schema and some enrichers (for purchases, a balance read in the MCP itself), then issues the token. Domain rules such as the 200-character `reason` (`Movement::new`) and the balance rules run only at the write (Problem 3).
- **Reversal:** `POST /movements/{id}/reverse` takes only `Purchase`/`Sale` transfers and input purchases; an adjustment cannot be reversed there (spec fact 1).

## Decision drivers

- The company's own stock never goes below zero (AC-4).
- A partner goes below zero only on an explicit confirmation by a person, recorded in the audit (AC-1, AC-2, AC-13).
- One decision point for the balance rule, inside the transaction: no rule duplicated in the usecase, the MCP and the screen.
- All-or-nothing for stock batches (AC-14).
- The preview runs exactly the write's checks (AC-21), structurally, not by copying them.
- The smallest change on the production line.

## D1. The rule: a negative policy per line, decided inside the transaction

`stock_policy` returns a policy instead of a boolean:

```rust
pub enum NegativePolicy { Never, OnConfirmation, Always }

pub fn negative_policy(movement: &Movement, line: &MovementLine) -> NegativePolicy
```

| Line | Policy |
|---|---|
| any line of the company's own stock (`owner_id` null) | `Never` (AC-4) |
| ticket exit of a partner | `Always` (system flow, as today) |
| `Purchase` transfer origin of a partner | `Always` (finance confirmed it in its own usecase, H4) |
| manual exit of a partner | `OnConfirmation` (as today) |
| **manual `Correction` transfer origin of a partner, inside the active company** | **`OnConfirmation`** (new, AC-1) |
| **manual decrease adjustment of a partner** | **`OnConfirmation`** (new, AC-2) |
| loss, `Sale` transfer, a transfer to another company, reversal, field application | `Never` (AC-5; Q-1 *[decided by the user, 2026-11-19]*) |

- A `Correction` between harvests of the same partner, or to or from "sem safra", is a `Correction` transfer and follows the row above (AC-1). A line whose quantity increases is never checked.
- **`Movement` carries the confirmation.** `MovementDraft` gains `negative_balance_confirmed: bool`, set from the request's `confirm_negative_balance`. It is a registration-time value: it is not a column (D6) and a movement read back from the database has it false.
- **[S1] An unconfirmed line writes nothing (Alicerce I-1).** `decrease_below_zero` is an upsert. For an `OnConfirmation` line the repository locks and reads the balance row first (or runs `decrease` and falls back), and calls the upsert only when the line is allowed; a refused unconfirmed line leaves `stock_balances` identical, including no new zero row. The transaction is dropped on a refusal anyway; the test asserts it.
- **The preview's "assume confirmed" is a parameter, not draft state (Alicerce L-3, S2).** `apply_lines` takes `Confirmation::AsSent` (the write: the draft's flag) or `Confirmation::Assume` (the preview), and returns for each line left below zero whether it **would have needed** confirmation (`confirmation_required`). S1 passes `AsSent` and needs nothing else. A test runs one batch through both and asserts the same balances, and that `confirmation_required` equals "the write without the flag refuses".
- **One decision point.** `apply_lines` decides per line, inside the transaction, after locking the balance row:
  - `Always`: `decrease_below_zero` as today;
  - `OnConfirmation`: if the result stays ≥ 0, a normal decrease; if it goes below zero and the movement is confirmed, `decrease_below_zero` and a `NegativeBalance` in the answer; if not confirmed, `Registration::NegativeUnconfirmed(shortfall)`;
  - `Never`: `decrease`; below zero is `Registration::InsufficientStock(shortfall)`.
- **The usecase pre-check `check_negative_balance` is removed.** It read the balance outside the transaction and could disagree with the write under concurrency; its answer now comes from the repository, with the real numbers.
- **The flag covers the movement, not a number (AC-7).** If a ticket lands between the confirmation and the write, the confirmed movement is still written and the real resulting balance is reported in `negative_balances`. A flag that is not needed is ignored (AC-6).
- **Each harvest and "sem safra" is its own balance (AC-8);** the balance key is `(company, product, owner, harvest | null)` as today. The rule holds for any product of a partner (AC-9).

## D2. The single route `POST /movements` (S1)

- The request is unchanged; `confirm_negative_balance` now also applies to `kind = transfer` with `transfer_purpose = correction` and `kind = adjustment` with `direction = decrease`, for a partner's line.
- **201** as today, with `negative_balances` listing every balance the movement left below zero (quantities visible per ADR 0013 D9).
- **422 `negative_balance_unconfirmed`** with `error.balance` (D3) when an `OnConfirmation` line would go below zero without the flag. The screen shows the confirmation dialog (AC-11, AC-12) and resends with the flag.
- **422 `insufficient_stock`** with `error.balance` (D3) for a `Never` line: the company's stock with or without the flag (AC-4), and the other refused flows (AC-5). The company-stock message stays "Saldo insuficiente no estoque da companhia."
- **Integration keys (Ferrolho L-2, *[pending user decision; written on "refuse", recommended]*):** an integration key may still register movements, but it **cannot confirm a negative balance on the two new flows** (a `Correction` transfer and a decrease adjustment): with `confirm_negative_balance: true` from an integration key on such a line, the flag is not honoured and the answer is 422 `negative_balance_unconfirmed`, so a partner goes below zero there only on a person's confirmation (spec: "by a person"). Today's manual exit by an integration key is unchanged (no regression on the production line). The alternative, allowing it (the audit actor then shows the integration key), needs the user's yes.
- The OpenAPI text of `inventory_movement_register` is updated (fragment).

## D3. The 422 payload: the balance key, current and resulting

`ErrorDetail` gains one optional object, `balance`, filled only for `insufficient_stock` and `negative_balance_unconfirmed` from the stock routes:

```json
{ "error": {
    "code": "negative_balance_unconfirmed",
    "message": "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.",
    "field": "lines.0.quantity",
    "balance": {
      "index": 0, "line": 0,
      "product_id": "…", "owner_id": "…", "harvest_id": "…" | null,
      "unit": "kilogram",
      "current": -131234940, "resulting": -202460980
    } } }
```

- `index` is the movement's position in a batch (0 on the single route); `line` is the line (0 origin, 1 destination); `field` names the quantity as today.
- `harvest_id: null` means "sem safra" (AC-8). `unit` is the product's unit, from the product unit enum (`kilogram` | `liter` | `unit`, as `ProductData.unit`); quantities are in the product's smallest unit (grams for a grain in kg), like every quantity of the movement contract.
- **Visibility (AC-3, ADR 0013 D9):** `current` and `resulting` are numbers only for the owner or a member with `stock_balance:read`; otherwise both are `null`, and the key and the code still tell the screen which balance and why.
- `current` is the balance **as locked by the transaction**, after the earlier lines of the same batch on the same key (AC-22); `resulting = current + line quantity` (negative quantity for a decrease).
- **Kernel shape:** `shared_kernel` gets `StockShortfall { index, line, product_id, owner_id, harvest_id, unit, current, resulting }` and a `UseCaseError::StockShortfall { code, message, field, shortfall, shows_balances }` variant, rendered as 422 with `error.balance` (quantities nulled when `shows_balances` is false). It is additive; the compiler finds every exhaustive match. `Registration::InsufficientStock` and the new `Registration::NegativeUnconfirmed` carry the shortfall.
- Other routes that answer `insufficient_stock` (field application, ticket and purchase events) keep their answers in S1; they may adopt `balance` later.

## D4. Atomic stock batches: a batch route, one transaction (S2)

**Decision:** a new route **`POST /movements/batch`** registers 1 to 50 movements in **one database transaction**, all or nothing. The MCP turns the stock items of an assistant batch into **one** write to this route. No opt-out (AC-15, Q-2 *[decided by the user, 2026-11-19]*).

- **Body:** `{ "movements": [RegisterMovementBody, …] }`, each item exactly today's `POST /movements` body, `confirm_negative_balance` per item.
- **Who:** a session user or an assistant connection (with the confirmation token). Integration keys get 403 on both batch routes in S2 (Ferrolho L-2).
- **Answer:** 201 `{ data: [MovementData], negative_balances: [NegativeBalanceData + index] }`, in item order.
- **Failure:** the first refusal rejects the whole batch: nothing is written, no audit, no event (the audit actions and outbox rows are in the same transaction). The error is today's error of that item, with `error.index` for every code and `error.balance` for the two balance codes. Field names stay those of the single route (`lines.0.quantity`), qualified by `error.index`.
- **Why a route and not "one transaction across the batch's `POST /movements`":** an HTTP request is the unit of transaction in this backend; holding a database transaction open across several requests would need server-side transaction state, timeouts and a coordinator. The repository already registers a slice of movements in one transaction; the batch route only exposes it.
- **Usecase:** `RegisterMovementsUseCase` runs the per-item validation of today's usecase (shared code: the single route becomes a batch of one) and calls `MovementRepository::register(&movements, …)` once.
- **Lock order (spec note; ADR 0013):** `apply_lines` sorts every line of every movement of the batch by `(balance_key, movement index, line)` and locks each balance row with one statement per line. Two batches therefore lock in the same global key order and cannot deadlock each other **on balances**; lines of one batch on the same key apply in item order, so "two decreases of A in one preview" count in sequence (AC-22). The products and harvests read `FOR SHARE` are also sorted by id, as today. The batch adds no new lock. Deadlocks remain possible, as today, between a register (which holds products and harvests `FOR SHARE`) and a product or harvest removal or closing (`FOR UPDATE` on those rows); a batch holds more shared locks for longer, so the `40P01` mapping below matters (Alicerce I-2). `Registration::Overflow` carries the movement index as well as the line, like the shortfalls.
- **Which refusal is reported (Ferrolho I-2):** `apply_lines` works in balance-key order, not item order, so when two items would fail, the one reported in `error.index` is the first in **key** order. Tests must not assume item order.
- **Lock wait and request deadline (Ferrolho L-3; Alicerce M-2, L-1):**
  - the **new entry points only** (the batch write and `check_register`) start their transaction with `SET LOCAL lock_timeout`, value from configuration (default 3 s), never a literal in SQL. The shared `register` used by ticket posting, purchases, reversals and field application is **unchanged** (no timeout): their retry behaviour on a lock timeout was never exercised. So a ticket waits behind a preview without limit, while a preview gives up after 3 s;
  - `lock_timeout` bounds **each lock wait**, not the transaction (a batch takes up to ~100 balance locks plus reference locks). The batch and preview handlers therefore also run under an application deadline, `tokio::time::timeout`, configurable, default **10 s**; dropping the future drops the sqlx transaction, which rolls back. So each lock wait is at most 3 s and the whole request at most 10 s, with one pool connection held at most that long;
  - **the `contention` answer (Alicerce M-1, Ferrolho D-1):** it does not exist in inventory today (a lock timeout or deadlock in a movement write is a 500). A shared helper in `shared_kernel::postgres` recognizes SQLSTATE `55P03` (lock not available), `40P01` (deadlock) and `40001` (serialization failure); the new entry points map them, and the deadline, to `UseCaseError::Conflict { code: "contention", message: "Outra operação está usando estes saldos agora. Tente de novo em instantes." }`, **409 `contention`**. Finance may move its own mapping to the helper later. Nothing is written in any of these cases;
  - **MCP:** a 409 `contention` on the apply rejects the whole batch (nothing written); the confirmation is used (a resend answers the same error, see below), and the answer says "Outra operação estava usando os saldos. Gere uma nova prévia e confirme de novo." On the preview it makes the preview not ready with the same message and no token.
- **Limits:** 50 movements per batch (≤ 100 lines); the body limit of the JSON routes.
- **Mixed batches (AC-16, Q-4 *[decided by the user, 2026-11-19]*):** `preview_write` refuses a batch that mixes `inventory_movement_register` items with any other operation: "Movimentos de estoque vão numa prévia só deles. Faça uma prévia para os movimentos e outra para o resto." All-or-nothing across modules would need a cross-module transaction, which the module boundaries exclude. Batches without stock movements are unchanged (AC-19).
- **Token semantics (AC-17, AC-18):**
  - the preview stores **one** write (`POST /movements/batch` with the whole body) under the confirmation, plus the per-movement summary lines; the batch hash binds the whole body, including each item's flag;
  - `apply_confirmed` sends it as item 0 with the usual header. The confirmation gate marks item 0 used **whether the batch commits or is rejected**: a rejected batch wrote nothing, and the member makes a new preview (the answer's hint);
  - a timeout or a 5xx gives one "Não confirmado; confira na tela." for the whole batch (AC-18). Because the batch is atomic, the screen shows either every movement or none; a retry with the same token never applies twice (Ferrolho I-1). The stock batch is the confirmation's only item, so once it has finished, done or failed, the confirmation is used, and a resend answers its stored result, "Já gravado." per movement when it was written, and writes nothing (amended 2026-12-24; spec AC-17 with mcp-assistant AC-14; test `s2_ac17_a_refused_assistant_batch_sent_again_answers_the_same_and_never_writes`). While it is still running, a resend answers `confirmation_running`, or `confirmation_unconfirmed` once the lease is over. `Claim::Replay` (the stored status and the answer's summary) applies to every finished item, the only item of a stock confirmation included.
- **Stock writes only through the batch (Ferrolho I-4):** after S2, `apply_confirmed` never sends an `inventory_movement_register` item on its own; a stock item always travels inside the batch write. An MCP test asserts it, so splitting a preview cannot bring the half-applied batch back.
- **Swap hint (AC-20):** when one preview holds a decrease adjustment and an increase adjustment of the same product, harvest and quantity on two partners, the MCP adds the line "Isto parece uma troca entre parceiros. Uma transferência de correção registra as duas pontas num movimento só." It does not change the batch.

## D5. Validate-only preview: the same usecase, rolled back

**Decision:** a route **`POST /movements/batch/preview`** runs the batch usecase of D4 with the repository in **rollback mode**: the same validation, the same transaction, the same locks and the same balance decision, then `ROLLBACK` instead of `COMMIT`. It answers what the write would answer. `preview_write` calls it for stock items and issues a token only when it passes (AC-21, AC-24).

- **Who may preview (Ferrolho M-1, revised by the PO's AC-24a and Ferrolho D-2):** the preview route requires `movement:create`, like the write. For a caller **without `stock_balance:read`** it keeps **field-validation parity** and hides **only the balance result**:
  - every check that does not depend on a balance runs and answers as for any member: the schema, the `reason`'s length and control characters, existence, permission, the purpose (Problem 3 never depends on a permission);
  - a balance outcome (`insufficient_stock`, `negative_balance_unconfirmed`, an overflow) is **not reported**: the item is `ready` with `balance_checked: false`, no `balance`, no `negative_balances` entry and no `confirmation_required`; the MCP never sets the flag for such a caller and shows AC-24a's line "Não foi possível conferir o saldo de {parceiro} com a sua permissão. Se o lançamento deixar o saldo negativo, ele não será lançado.";
  - this is safe because every balance outcome comes from `apply_lines`, after all field validation has passed, so the hidden answer is the same whatever the balance: no oracle (Ferrolho D-2). The write then decides the balance, atomically (AC-24);
  - with `stock_balance:read` (or the owner) the preview reports everything, as before;
  - **Ferrolho D-3** (the MCP turning a 403 for a missing `stock_balance:read` into the fallback line) is superseded: the preview no longer answers 403 for that. A 403 for a missing `movement:create` stays a refusal of the preview. MCP tests cover both.
- **Parity is structural.** There is one code path: the preview handler calls `RegisterMovementsUseCase::check(actor, request)` and the write `RegisterMovementsUseCase::handle(actor, request)`; both run the same validation and differ only in the repository method they end with (`check_register` or `register`, below). Every check of the write (field limits such as the 200-character `reason`, existence, permission `movement:create`, purpose, the balance rules, overflow) runs because it is the write's code. Nothing is copied into the MCP.
- **"The preview can never commit" (Ferrolho I-3, structural):** the preview handler calls a repository method `MovementRepository::check_register` that has **no commit step** at all (it ends with `tx.rollback()`); the write calls `register`, which commits. Both share every step before the end through one private function. No request field, flag or runtime value selects the mode. Any future side effect added to `register` outside the transaction (a numbered document, a `NOTIFY`, an HTTP call) must be checked against the preview, and the D9 test that compares balances, movements, audit and outbox guards it. A test registers through the preview route and asserts that balances, movements, audit actions and outbox rows are unchanged.
- **Confirmation in the preview (AC-22):** the preview treats every `OnConfirmation` line as confirmed and lists, in `negative_balances`, each balance that would end below zero with `current`, `resulting` and `confirmation_required: true` when the item did not carry the flag. The MCP drops any flag the model sent (as for purchases, AC-3b), sets `confirm_negative_balance: true` exactly on the items with `confirmation_required`, and shows each balance line ("Saldo de {parceiro} em {produto}, {safra | sem safra}: {atual} → {resultado}"). Confirming the preview confirms those negatives; the flag is bound by the batch hash.
- **Every taking line in the preview (delta D5.1, 2026-11-19, Peneira S2 Q-1, AC-22):** besides `negative_balances`, the preview answer carries `balances`, which has one entry per line that takes from a balance: a transfer origin, a decrease adjustment, or an exit.
  - Each entry is the D3 balance plus `below_zero`, ordered by `(index, line)`.
  - `current` is the balance before that line, counting the earlier lines of the same batch on the same balance. `resulting` is the balance after the line. `apply_lines` already applies one balance's lines in batch order, so these are the values it computes; there is no second calculation.
  - `negative_balances` stays as it is (the subset that ends below zero, with `confirmation_required`), so S2 consumers of it are unchanged.
  - Without `stock_balance:read`, `balances` is empty and `balance_checked: false`, the same rule as `negative_balances` (AC-24a): there is no new oracle.
  - The size is bounded by the batch (at most about 100 lines).
  - The MCP shows the AC-22 line for every entry and marks the ones below zero.
  - This is additive to the S2 contract; the write route is unchanged.
- **Not ready (AC-23):** a `Never` line below zero, or any other refusal, makes the preview not ready: the item gets `ready: false` and `check: { code, message, balance? }`, and `apply` is null. No token is issued.
- **The write re-checks everything (AC-24).** If a balance moved between the preview and the apply and an unflagged line would now go below zero, the batch is rejected as a whole with `negative_balance_unconfirmed` and the hint "Os saldos mudaram. Gere uma nova prévia."
- **Assistant classes (Ferrolho L-1):** `inventory_movement_batch_register` is `write` (the confirmation gate requires the token); `inventory_movement_batch_preview` is **`full_read`**, so only a connection scope that can apply a stock write can call it (a read-only connection gets 403), and it is added to `READ_BY_POST` (`app/src/assistant_operations.rs`), with the label "Conferir movimentações de estoque".
- **Rate:** assistant connections keep their 60 requests/min; the preview is not a write for the 300 writes/h budget. Session users have no general per-user rate limit today; none is needed for the oracle, since a caller without `stock_balance:read` gets no balance outcome.
- **Cost of a preview (Alicerce L-2):** it holds the same row locks as a write for the call (milliseconds for a normal batch; at most the 10 s deadline) and, although rolled back, writes WAL and leaves dead tuples (movements, lines, outbox events, balance row versions, new zero rows) for up to ~100 lines per call. `pg_notify` is inside the transaction and dropped; inventory has no sequences, so no gaps. Small at the assistant's 60/min; SRE watches autovacuum on `inventory.movements`, `movement_lines`, `stock_balances` and `outbox.events` if previews become frequent. A read-only simulation without locks was rejected: it would copy the balance rules. **Not measured:** Bigorna/QA report one number, a 50-movement preview p95, before S2 merges.
- **S3 (Q-5 *[decided by the user, 2026-11-19]*):** the same check-without-commit pattern for the other assistant writes, one route at a time, is a later slice; nothing else changes now.

## D6. Audit and data (for Alicerce)

- **No migration.** `negative_balance_confirmed` is a registration-time value of the movement, not a column. The balance `CHECK` already allows a partner below zero.
- **[S1] Audit (AC-13; Alicerce L-4):** the movement's audit action (`movement_action`, payload `after`) already records the actor and `negative_balances`. It gains `negative_balance_confirmed: true` when the movement left a balance below zero on an `OnConfirmation` line (consistent with AC-6). **No `channel` key:** the channel is derived from the audit actor, which already carries the assistant connection (`assistant_connection_id`, null = screen), so it cannot disagree. Who confirmed is the audit's actor. **[S2]** Each `after` of a batch also carries `batch_id`, the confirmation id of the assistant batch (absent on the single route), so "who confirmed this negative, in which batch" is answerable. JSON only, no migration (Alicerce I-1: the `stock_balances_quantity_check` already allows every partner line and keeps the company's stock ≥ 0).
- Nothing stored today changes. The production fix of the user's case (D7) runs only on the user's explicit "pode aplicar".

## D7. Undoing a movement (AC-10, Q-3 *[decided by the user, 2026-11-19]*)

- A decrease adjustment is undone by an increase adjustment (always allowed).
- A `Correction` A → B is undone by a `Correction` B → A; B's side follows D1.
- Purchase and sale reversals keep today's rules (`Never` for the partner's side).
- No "reverse an adjustment" route is added. The user's planned fix (after deploy, only on "pode aplicar") is a decrease adjustment on B whose reason cites the wrong movement's id (for example "Desfaz o movimento {id} de {data}", within the 200-character limit) and the `Correction` A → B, sent together as one atomic batch from the assistant (D4) or one by one from the screen.

- **Production fix (Ferrolho I-6):** applied only after the user's explicit "pode aplicar", as one atomic batch, with the identifiers the Maestro passes on. Tests use no production data; a reproduction runs on a local copy only.

## D8. MCP text changes

- **`preview_write` description,** appended: "Movimentos de estoque de uma prévia são gravados juntos: todos ou nenhum. Não misture movimentos de estoque com outras operações na mesma prévia. A prévia confere cada movimento como a gravação confere (limites, permissões, saldos). Para tirar de um parceiro além do saldo (transferência de correção, ajuste para menos ou saída), a prévia mostra o saldo atual e o que fica; confirmar a prévia confirma o saldo negativo. O estoque da companhia nunca fica negativo."
- **`apply_confirmed` description,** appended: "Um lote de movimentos de estoque é gravado inteiro ou não é gravado; se for recusado, nada foi gravado e é preciso gerar uma nova prévia."
- **`inventory_movement_register` (OpenAPI description, read by the MCP catalog):** the 422 text names the two new flows and `error.balance` (fragment).
- **`assistant-operations.txt`:** two new lines, `inventory_movement_batch_register write - Registrar movimentações de estoque` and `inventory_movement_batch_preview full_read - Conferir movimentações de estoque` (also in `READ_BY_POST`).

## D9. Sequencing and parallel work

1. **S1 (hotfix line, `build/first-round`):**
   - (a) inventory: `NegativePolicy`, `negative_balance_confirmed` on the draft, `apply_lines` decision, `Registration` shortfalls, pre-check removed;
   - (b) shared_kernel: `StockShortfall`, the `UseCaseError` variant and `ErrorDetail.balance` (one small change, first, since (a) and (c) depend on it);
   - (c) frontend: the form stops blocking for a partner (AC-11) and shows the dialog from `error.balance` (AC-12), reusing the H4 component; MSW from the fragment.
2. **S2:** the batch usecase and the two routes (inventory), then the MCP changes (D4, D5, D8), `openapi.json`, `assistant-operations.txt`.
3. **Gates:** backend QA, Ferrolho, frontend QA. Alicerce only confirms "no migration" and the lock order.

**Validation expectations (Bigorna's tests first):**
- the user's two refused cases on a local copy (never production): refused without the flag with `balance`, written with it;
- company stock with the flag: `insufficient_stock` with `balance`;
- harvest vs "sem safra" as separate balances;
- the partial-batch case: a batch whose first, or last, item fails writes nothing (no movement, audit or event);
- a 201-character `reason` in a preview: not ready, no token;
- a ticket landing between the confirmation and the write (AC-7);
- two decreases of A in one batch counted in sequence (AC-22);
- the preview route leaves balances, movements, audit and outbox unchanged;
- `current`/`resulting` null without `stock_balance:read`;
- the preview route answers 403 without `movement:create` and to a read-scope assistant connection (L-1); without `stock_balance:read` it still refuses a 201-character `reason` but hides every balance outcome (`balance_checked: false`, no flag), and the MCP shows the AC-24a line (AC-24a, D-2, D-3);
- an integration key's flag on a `Correction` or a decrease adjustment is not honoured (422), and the batch routes answer 403 to it (L-2);
- holding a balance lock from a second connection: the preview and the batch answer **409 `contention`** (the mapping, not only the timeout) within the deadline and write nothing; the single route and the inbox flows keep today's behaviour (no `lock_timeout`) (Alicerce M-1, M-2, L-1; Ferrolho D-1);
- [S1] a refused unconfirmed line leaves `stock_balances` identical, with no new zero row (Alicerce I-1);
- one batch through `check` (assume) and `handle` (as sent) gives the same balances; `confirmation_required` equals "the write without the flag refuses" (Alicerce L-3);
- **pre-S2-merge QA gate:** a measured 50-movement preview p95, with the lock-hold time (Alicerce L-2);
- a retried apply answers its stored result (or `confirmation_running` / `confirmation_unconfirmed`) and never writes twice (I-1); a stock item never travels outside the batch write (I-4).

## Consequences

- (+) One balance decision, inside the transaction, with the real numbers; the usecase and the MCP no longer duplicate it.
- (+) Stock batches from the assistant are all-or-nothing; a half-applied batch cannot happen again.
- (+) The preview cannot drift from the write, because it is the write rolled back.
- (−) Two new routes and a kernel error variant. A preview takes the same balance locks as a write for a moment: each lock wait at most 3 s, the whole request at most 10 s; a rolled-back preview still writes WAL and dead tuples.
- (−) Members without `stock_balance:read` get the field checks but no balance check in the assistant's preview; the atomic write still protects them, and they confirm a negative without seeing numbers (spec AC-3 edge case, Ferrolho I-5: a product decision, the audit records the actor).
- (−) Mixed assistant batches must be split.
- **Reversibility:** additive routes; the single route keeps its request. Reverting S1 restores the old refusal.

### Amendment after Ferrolho (2026-11-19)

| Finding | Resolution |
|---|---|
| M-1: preview as a balance oracle | Preview route requires `stock_balance:read` (recommended fix); members without it use the write's confirmation path; assistant fallback line, no flag (D5). |
| L-1: `read` class reachable by read-only connections | `full_read` and `READ_BY_POST`; 403 test (D5, D8, D9). |
| L-2: integration keys confirming negatives | Written on "refuse" for the two new flows, batch routes closed to integration keys; **pending user decision** (D2, D4). |
| L-3: lock wait | `SET LOCAL lock_timeout = '3s'` in batch and preview transactions → `contention` (D4). |
| I-1: retry wording | Never applied twice; a resend of the finished stock batch answers its stored result (D4, amended 2026-12-24). |
| I-2: reported refusal | First in key order, stated (D4). |
| I-3: structural no-commit | Separate repository method `check_register` without a commit step (D5). |
| I-4: stock only through the batch | Stated, MCP test (D4, D9). |
| I-5: blind confirmation | Recorded as a product decision (Consequences). |
| I-6: production fix | Only on "pode aplicar", local copy for tests (D7). |

### Final amendment (2026-11-19: Alicerce, Ferrolho delta, PO AC-24a)

| Finding | Resolution |
|---|---|
| Alicerce M-1 / Ferrolho D-1: no `contention` in inventory | Shared SQLSTATE helper (`55P03`, `40P01`, `40001`); new entry points → 409 `contention`; MCP: batch rejected, item used, new preview (D4). |
| Alicerce M-2: `lock_timeout` is per lock | Application deadline 10 s (configurable) on batch and preview; wording corrected (D4, Consequences). |
| Alicerce L-1: where the timeout lives | Only the new entry points; shared `register` unchanged; asymmetry stated (D4). |
| Alicerce L-2: preview cost | Stated; one measured p95 before S2 merges (D5, D9). |
| Alicerce L-3: assume-confirmed as draft state | `Confirmation::{AsSent, Assume}` parameter of `apply_lines`, `confirmation_required` per line (D1). |
| Alicerce L-4: audit | No `channel` key (derived from the actor); `batch_id` per batch (D6). |
| Alicerce I-1 | No migration confirmed; unconfirmed line must not upsert (D1, D6). |
| Alicerce I-2 | "Cannot deadlock on balances"; `Overflow` carries the movement index (D4). |
| Alicerce I-3 | No index needed (no change). |
| Ferrolho D-2 / PO AC-24a | Preview for every `movement:create` member; balance result hidden without `stock_balance:read` (D5). |
| Ferrolho D-3 | Superseded by AC-24a; 403 for `movement:create` stays a refusal; MCP tests (D5). |
| L-2 | Unchanged: "refuse", pending the user (D2). |
