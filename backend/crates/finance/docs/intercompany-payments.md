# Payments with another company's account (`IntercompanyPayment`)

ADR 0025 S1-B (Decision 3; Delta 1 D1.1, D1.4 to D1.6; Delta 2 D2.2, D2.3; Delta 3b as corrected by Delta 4). Company **B** (the expense's company, the active one) pays one of its payables with an account that company **A** offered to it (`docs/sharing-links.md`). Payments only: nothing is received into A's account (U-1).

## What one commit writes

| Row | Company | Content |
|---|---|---|
| `Settlement` | B | kind `intercompany`, `intercompany_payment_id`, no `account_id`; amount, interest, discount, settled_on. B's title is saved with its version |
| `Transaction` | A | `Out` of `net = amount + interest − discount` on the offered account, `occurred_on = settled_on`, origin `intercompany` (`origin_id` = the payment), description = B's title's description |
| `Title` receivable | A | origin `intercompany_receivable` (the payment id), one installment of `net` due `settled_on`, system category `intercompany_receivable`, no partner |
| `Title` payable | B | origin `intercompany_payable`, the same shape, system category `intercompany_payable`, no partner |
| `IntercompanyPayment` | both | `finance.intercompany_payments`: each side's ids, the link, `net_amount`, `settled_on`, the snapshots `expense_company_name`, `account_company_name`, `account_name`, `description` (as they were at creation, Q-5) |

The inter-company titles are ordinary titles otherwise: each company settles its own with an ordinary settlement (OQ-1/U-5 default), or both at once (Paying the balance on both sides at once). They name the other company instead of a partner (`counterpart_company_name`), and their partner never changes.

**System categories** "Acerto entre companhias (a receber)" (income) and "(a pagar)" (expense), keys `intercompany_receivable`/`intercompany_payable`, are **not** among a company's defaults (`SystemCategory::INTERCOMPANY`, not `EVERY`). The first payment creates the missing one in each company in its own small commit before the payment's (`system_category_of`, `CategoryRepository::ensure_system`: `INSERT ... ON CONFLICT DO NOTHING`, then read back, so two first payments at once share the one category; "(sistema)" is appended when a live category already has the name, which is never changed; a name taken at that same moment, or both names taken, is the generic 409 `conflict`), audited `finance.category.register_system` in that company (D4.5).

## Routes

| Route | Who | Answer |
|---|---|---|
| `POST /intercompany-payments` (`finance_intercompany_payment_register`) | in B: a user with `settlement:create` **and** `shared_account:use` | 201, B's view; 200 for a replay |
| `GET /intercompany-payments` (`_list`) | `settlement:read` | the payments where the active company is either side, reversed ones included, each in its side's view; filters `side` (`expense`/`account`), `from`, `to` on `settled_on`; `settled_on` DESC, `created_at` DESC, `id` DESC; paginated |
| `GET /intercompany-payments/{id}` (`_get`) | `settlement:read` | the active company's view; 404 when it is neither side |
| `DELETE /intercompany-payments/{id}` (`_remove`) | B: `settlement:delete` **and** `shared_account:use`; A: an **owner** only | 204; `{ reason }` required (blank or no body: `invalid` on `reason`), kept on B's settlement and in both audit copies (FIN-16) |

Body of the register: `{ title_id, installment_number, account_id, installments?, amount, interest?, discount?, settled_on, version? }`, unknown fields 400. No company id is ever read from the client: A is the offer's `account_company_id`.

The register takes an optional `Idempotency-Key`, as `POST /titles` does (`docs/titles-and-settlements.md`, Routes): the same key and body again answers the payment in B's view and writes nothing in either company, even after the offer ended or a month closed. A reversed payment answers `idempotency_record_removed`, and `other_company_purged` is `true` only for a caller with `settlement:read`. The key is B's caller's, in B.

**Views** (`PaymentView`, DBA 2.3: the SQL never selects the other side's ids): `id`, `side`, `other_company_name`, `account_name`, `description`, `net`, `settled_on`, `other_company_purged`, `reversed`, `created_at`; side `expense` adds `amount`, `interest`, `discount` and `expense { settlement_id, title_id, installment_number, payable_title_id }`; side `account` has those amounts `null` and `account { account_id, transaction_id, receivable_title_id }`.

**Labels** (AC-11, from the snapshots, at read time): a settlement of kind `intercompany` carries `intercompany { payment_id, account_name, company_name }` ("Paga com a conta {conta} da {A}"); a transaction of origin `intercompany` carries `intercompany { payment_id, company_name }` ("Pagamento da {B}: {descrição}"); an inter-company title carries `counterpart_company_name`. `load_labels` reads them through `SharingRepository::intercompany_views_of` for the active company.

**Payroll texts (user, 2026-12-26).** Of a payment for a payroll title (the rule under Payroll, below: a mark true or absent, a payroll title now, or a purged one) and of its refund, who can't see the payroll (no `payroll:read`; the assistant never can) reads "Pagamento de pessoal" where the description would come, in both companies: the payment's view, the inter-company titles, the entries of the payment and of the settlements of those titles, the bank reconciliation, and the bill of a card that paid such a title, whose entry is a payroll one (`docs/card-bills.md`). `q` searches the text this person reads. Amounts, dates and the other company's name stay, and nothing stored changes: `SharingRepository::intercompany_payroll` answers which rows, `hidden_payroll` which of them this caller doesn't read. Who doesn't read the text doesn't change it: `PATCH /titles/{id}` answers 422 `invalid` on `description`, "Só quem vê a folha de pagamento muda a descrição desta conta.", and ignores the neutral text sent back. Who opens the bills and may not see each person's pay (#158) reads less: `GET /intercompany-payments` answers such a payment with `payroll_hidden: true` and without its sides, and by its id it doesn't exist, in the company where the person has no permission to see it (`docs/routes-and-permissions.md`).

## The register, checks in order (Delta 10, binding; replaces D1.5's order)

1. `require_user`, `settlement:create`, `shared_account:use`: 403, nothing written.
2. The title of B, not removed: 404. A receivable: 422 `intercompany_payable_only`. An inter-company title: 422 `intercompany_title_own_account`.
3. The account, only through an offer to B (`SharingRepository::offer_state`): never offered to B (an own account, a forged id, another company's account never offered, an offer to a third company, a purged link): **404**. Offers to B exist but none is live, or its link is removed: 422 `account_not_offered`. A removed (no name from `OwnerDirectory::company_names`) or A's account removed: the same 422.
4. `OwnerDirectory::share_an_owner(A, B)` false: the same 422 (AC-31, M-1).
5. The title's version: 409. The amounts (cap, `net > 0`) and `settlement_exceeds_installment`: 422.
6. `settled_on` before the account's opening: 422 `invalid` on `settled_on`, "A data é anterior à abertura desta conta.", without the date (D1.4, D2.3). Last, before any write, so passing it always means a real payment, audited in both companies (QA Security L-1): no B-only refusal tells B about A's opening date.

No refusal carries A's balance, kind, ids or other entries.

## The reversal (D2.2)

| Side | Checks, in order |
|---|---|
| B | 403 permission → 404 (not B's, or already reversed) → 422 `intercompany_payment_side_purged` → 422 `account_not_offered` (no shared owner) → 422 `intercompany_title_has_settlements` |
| A | 403 (an owner only; no permission grants it) → 404 → 422 side purged → 422 settled debt. **No shared-owner check** |

One commit: B's settlement removed (its installment opens again), A's transaction reversed with the same reason (after "Digitado por engano, nenhum dinheiro saiu nem entrou: " when that was stated), which A's export shows, both inter-company titles removed, the payment row `deleted_at`/`deleted_by`. Allowed after the offer was withdrawn or the link removed. Audited `finance.intercompany_payment.remove` in both companies, each copy with its own ids and `side` = the side that reversed.

When B's title comes from a purchase, sale, withdrawal or fixation, either side reverses only with the proof that the money came back, attached to B's settlement (`docs/titles-and-settlements.md`, `remove`): 422 `refund_proof_required` after every other check. A cannot attach it: its message names B. Off with `REFUND_PROOF_ACTIVE`. Either side may state instead that the payment was typed by mistake and no money moved (`no_money_moved: true`, with a reason of 10 characters or more; same doc), or that it exists and was typed with wrong data (`wrong_data: true`, same reason): no proof is asked.

While A's account is removed, neither side reverses the payment: 422 `invalid` on `account_id`, checked last. A reads "A conta {nome} foi removida. Para desfazer este lançamento, restaure a conta antes."; B reads "A conta usada neste pagamento, da companhia {A}, foi removida. Para desfazer, a {A} precisa restaurar a conta antes.", without the account's name. Restoring the account allows it again. A removed credit card keeps its own refusal (below).

## With a credit card of the other company (ADR 0053 D10)

The offered account may be a credit card's. The commit above also writes a `purchase` entry on A's transaction, in `installments` bills (one when absent; only on a credit card, 422 `invalid` otherwise); the two inter-company titles keep one installment. The reversal also reverses the entry. `GET /offered-accounts` says only `credit_card`, so B can choose the installments: B never reads the bills, their dates or the limit. A's bill line carries `intercompany { payment_id, company_name }`.

Whatever A's card refuses (its month or a bill's month closed, a date before `controlled_from`, a bill with a payment, the card removed) answers B with one code, `card_unavailable_in_other_company`, one text for the payment and one for the reversal, and no month, scope or account. It is checked last, in place of step 6, after B's closed month. A, reversing as the owner, reads the card's own refusal.

**The month must be open in both companies, whatever the kind of account (user, 2026-12-29).** A payment, and its reversal by either side, is refused with nothing written when the month of the payment date is closed in B (AC-36) or in A: `period_closed`, scope `intercompany`, with the name of the closed company; B answers first. With a credit card, A's closed month stays what the card refuses, without the reason to B (`card_unavailable_in_other_company`).

While credit cards aren't offered (`CREDIT_CARDS_OFFERED`), paying with one and recording a refund answer 422 `credit_cards_not_offered`; reversing a payment and undoing a refund stay open.

`intercompany_payments.payroll` keeps whether the title paid was a payroll one at the payment. Null, on a payment without a known mark, follows the payroll rule.

## Audit (Decision 7)

`finance.intercompany_payment.create` / `.remove`: one `ActionPerformed` per company (the active one first), each with only its company's record ids and the other company's **name**; `/description` and `/account_name` are personal fields, and so is `/reversal_reason` on `.remove` (which has `no_money_moved: true` when that was stated; stated `wrong_data`, the action is `.remove_wrong_data`, with `wrong_data: true`), and both copies of `.create` and of `.remove` show them only to who has `title:read`, or `payroll:read` when the title paid was a payroll one or its mark isn't known (2026-12-29). An edit of an inter-company title of such a payment (`finance.title.update`) shows its description only to who has `payroll:read`. B's copy names the settlement (and its title's partner as subject), the title and the payable; A's copy names the account, the transaction and the receivable.

## Locks (Delta 3b, DBA 3.1)

- Register: `Changes.offer_uses` locks the link, then the offer, `FOR SHARE`, at the top of the commit, each still live, otherwise `OFFER_GONE` → 422 `account_not_offered`. The cards (ADR 0053 D4) come next, then the existing order: categories, titles (B's by version), the payment row insert (before the settlements: `settlements_intercompany_payment_fkey`), the settlement, A's `Out` (A's account `FOR SHARE`; a removed account is a 409).
- Reversal: the payment row `FOR UPDATE` first, `deleted_at` read on the locked row (`PAYMENT_GONE` → 404), then the cards, then every title of the commit in global id order `FOR UPDATE`, then the inter-company titles' live settlements (`PAYMENT_SETTLED` → 422), then the writes, the row marked reversed last (`WHERE deleted_at IS NULL`).
- Two payments of one installment: B's title version makes one 409 (AC-13). Two reversals: the second finds the row reversed, 404.
- Account removal in A locks the account only and never touches offers.

## Indirect paths, each refused with nothing changed (D1.6, AC-33)

| Path | Answer |
|---|---|
| `DELETE`/`PATCH /settlements/{id}` of kind `intercompany` | 422 `settlement_intercompany` "Esta baixa foi paga com a conta de outra companhia. Estorne pelo pagamento." |
| `DELETE`/`PATCH /transactions/{id}` of origin `intercompany` | 422 `transaction_from_intercompany_payment` "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento." |
| `DELETE`/`PATCH /settlements/{id}` of a "Não cobrar" between two companies, `POST /offsets/{id}/reverse` of one | 422 `offset_is_intercompany` |
| `POST /titles/{id}/not-charged` on an inter-company title | 422 `offset_title_intercompany` |
| `PATCH /titles/{id}` changing an inter-company title's category | 422 `title_category_fixed` "A categoria do acerto entre companhias não muda." |
| Removing an inter-company title | 422 `title_generated` |
| Barter offset (`Offset::plan`) | inter-company titles are left out of the candidates by origin |
| `POST /accounts/{id}/transfer`, `POST /settlements` with A's account in B | 404 (single-company lookup) |
| `POST /shareholder-bill-marks` ("Pago em nome do sócio", ADR 0042 D8.4) on an inter-company title | 422 `shareholder_bill_not_payable` (an `intercompany_payable` by its origin; an `intercompany_receivable` is not a payable); see `docs/shareholder-position.md` |

## Reports (AC-18, AC-19)

- A's balance, statement and receiving capacity's "Caixa" show the `Out` (an ordinary transaction of A). B's accounts do not move.
- B's expense and category reports count the expense through its settlement, by its own category. A's reports do not move (origin `intercompany`, not `manual`).
- The inter-company categories are left out of the category report and of the expense report (no line, no total, no supplier), and with them every settlement of the inter-company titles.

## Receipts (Delta 8, AC-36, AC-37)

- B's `intercompany` settlement takes Comprovante, Recibo and Outro like any settlement, and it bears a receipt exactly as a `payment` does: "Sem/Com comprovante", `?receipt=`, `receipt_missing`, "divergência" and the linked net all count `kind IN ('payment', 'intercompany')` (`docs/documents.md`). A reversal leaves the counts and keeps the receipts on the reversed settlement.
- The receipt is B's only: A has no settlement, and every documents read is scoped to the caller's company, so nothing in A returns, counts or links B's documents. A attaches its own documents to its receivable title (target `title`).
- Migration `20261111210000_count_intercompany_receipts`: the four views by `CREATE OR REPLACE`, guarded by content in up and down; `settlements_active_payment_idx` dropped (no new index: the M4 EXPLAIN test is green without one).
- `settlements_kind_check` in `20261111190000` is written on top of the live definition: it adds the `intercompany` branch to a known shape (`payment`/`offset`, or ADR 0024's `payment`/`offset`/`credit`) and raises on any other; its down takes back only that branch.

## Refund of a purchase with the credit card (ADR 0053 D10, AC-36b)

`POST /intercompany-payments/{id}/refunds` `{ amount, refunded_on }` with a required `Idempotency-Key`, and `DELETE /intercompany-refunds/{id}`. One commit and one `intercompany_refunds` row:

- A: a `credit` entry on the bill of the date, with an `In` of origin `intercompany`; no income.
- B: an `expense_refunds` row on the payment's settlement; the paid account stays paid.
- Both: the debt falls by the smaller open amount, by an offset of purpose `intercompany_refund`; what is left becomes a receivable of B and a payable of A (`intercompany_refund_receivable`/`_payable`, `origin_id` the refund's), due on the refund date.
- Who: B with `settlement:create` (undo: `settlement:delete`) and `shared_account:use` while the offer is live, an owner of B after it, always with a common owner; an owner of A at any time.
- Refused: more than what is left of the payment (`card_refund_over_purchase`), a date before it, a payment without a credit card (`intercompany_refund_card_only`), B's closed month, then what A's card refuses. While it stands the payment isn't reversed (`card_purchase_has_refund`), and its own reductions leave only with it (`settlement_of_intercompany_refund`). It isn't undone once A paid any of what it owes.
- Payroll: a payment whose mark is true or absent, whose title is a payroll one now, or whose title or expense company was purged, and its refunds follow the payroll rule on both sides (`find_payroll_record_ids`, the bill's lines, the restricted documents); the rule is one SQL text, `is_payroll_payment!`.
- Export: `financeiro/reembolsos_entre_companhias.csv`, each company with its own ids and the other one by name.
- **Audit:** `finance.intercompany_refund.create` / `.remove`, one copy per company; `/amount` and `/reduced_amount` are personal; `read_permission` `payroll:read` when the payment is, or may be, of payroll, else `title:read`.
- To open it: `intercompany.refund_id` in A's transaction and bill line is the live refund's id, and `intercompany_payment_id` in every inter-company title, a refund's included, is the payment's. Each company reads them only where it is a side. `credit_card` in `GET /intercompany-payments` tells B that the payment takes a refund, also after the offer is gone; `owed_amount` in a refund is what A came to owe, `amount` less `reduced_amount`.
- Moving: A moves a purchase or a refund of B between its bills as any other (`POST /card-entries/{id}/move`, owner or `settlement:update`). Only A's bills refuse it (closed, or with a payment); no amount, date, debt or anything B reads changes, so B's closed month doesn't matter.
- Two at once, or a refund and a reversal: the payment's row is locked `FOR UPDATE` first and the sums read after it.

## "Não cobrar" between the two companies (#140 N2, ADR 0042 D5 and amendment A3)

Closes the same amount of the receivable in A and of the payable in B, together or not at all, with no account and no transaction. One commit and one `finance.intercompany_settlements` row (the pair, kind `not_charged`), one `intercompany_not_charged` offset per company and its settlements.

| Route | Answer |
|---|---|
| `POST /intercompany-settlements/preview` `{ kind, title_id, amount, settled_on, reason, version }` | 200: this company's title and what stays open; of the other, only `company_name`, `title_kind` and `fits`; the `preview_token` |
| `POST /intercompany-settlements` (the same plus `preview_token`; optional `Idempotency-Key`) | 201 the pair in the active company's view; 200 for a replay; a reversed one `idempotency_record_removed` |
| `POST /intercompany-settlements/{id}/reverse` `{ reason, version }` | 200, from either company; every row is kept |

- **Who:** an owner of **both** companies, as a user on the screen; anyone else, an integration key or an assistant connection: 403, the same answer whichever company is not theirs. A company deleted and not yet purged has no owner: 403.
- **Checks, in order:** reason, date and amount (as `docs/titles-and-settlements.md`, Waiving a charge or debt); the title (404); a title that isn't a payment's receivable or payable, a refund's included (422 `intercompany_settlement_titles`); the other side purged (422 `intercompany_payment_side_purged`); the other company's owner (403); `version` (409); the date before either issue date; the amount above what is open here or there (422 `settlement_exceeds_installment`, never the other company's figure); the month closed in either company (422 `period_closed`); the token over both titles (409 `preview_stale`).
- **Reversal:** 404 when it isn't the company's or was already reversed; 422 `intercompany_settlement_side_purged` once the other company was purged. While a pair is live, the payment's reversal answers `intercompany_title_has_settlements`.
- **Audit:** `finance.intercompany_settlement.create` / `.reverse`, one copy per company (the active one first), each with its own title and offset and the other company's **name** only; `/reason`, `/reversal_reason` and `/title/description` are personal; `read_permission` `title:read`, or `payroll:read` when the payment is, or may be, of payroll.
- **Locks:** the register locks the payment `FOR SHARE`, the reversal locks the pair's row `FOR UPDATE`, both before any title; then the titles, the pair, the offsets, the settlements.
- **Export:** each company's `baixas.csv` and `compensacoes.csv` carry its own rows, "Não cobrado entre companhias". `financeiro/acertos_entre_companhias.csv` has a row per `intercompany_settlements` where the company is a side, reversed ones included, of every kind (a balance paid on both sides too): its own settlement's or offset's id, and the other company only by name.

## Paying the balance on both sides at once (SOC-22, SOC-P2)

`POST /intercompany-settlements/both-sides` `{ title_id, version, account_id, other_account_id, amount, settled_on }`, optional `Idempotency-Key`. One commit: an ordinary settlement and its lançamento in each company (the money leaves an account of who owes and enters an account of who receives), both titles lowered by the same amount, and one `finance.intercompany_settlements` row of kind `payment`, whose record ids are the two settlements. Any refusal leaves both as they were.

- **Who:** a user with `settlement:create` and `account:read` in **both** companies (read live in the other one), otherwise 403. The recommendation of SOC-P2, still to be confirmed by the user. Closed to the assistant.
- **Checks, in order:** amount; the title (404) and its payment, as "Não cobrar"; the other company purged (422 `intercompany_payment_side_purged`); the permissions there; `version` (409); the same open amount in both titles (422 `intercompany_sides_differ`, never adjusted); each account live in its own company (404) and not a credit card's (422 on `account_id` or `other_account_id`); the date (not before either opening, not after today); the amount, which goes to the oldest open installment and has to fit in it; the month and the account open in both companies (422 `period_closed`, naming the company).
- **No interest and no discount**, and not for the balance of a refund (`intercompany_settlement_titles`).
- **What the screen reads:** `GET /intercompany-settlements/both-sides?title_id=` (`settlement:create` and `account:read` in both): the version, what is open in the oldest open installment, whether the companies differ, and the **names** of the other company's accounts, without balances or credit cards. `can_settle_both_sides` in `GET /titles/{id}` says who sees the action; it is also `false` while the other company has no account to use (none, or only credit cards), the same answer as for who may not pay there.
- **Reversal:** `POST /intercompany-settlements/both-sides/{id}/reverse` `{ reason, version }`, from either company, with `settlement:delete` in **both**. One commit: both settlements and both transactions leave, both titles open again, the pair keeps who, when and why; attached proofs stay. Refused whole when the month or an account is closed in either company, or an account was removed. 404 when already undone. A live settlement of such a pair carries `both_sides` (the pair's id and the other company's name), and `DELETE /settlements/{id}` of one side answers 422 `settlement_on_both_sides`. Once the other company was purged, the side left is undone by that ordinary route.
- The ordinary `POST /settlements` still settles one side, as before. **Refusing it is written and off** (`ONE_SIDE_REFUSED_ACTIVE`, `both_sides.rs`; needs `BOTH_SIDES_PAYMENT_ACTIVE`). The user accepted the idea for later (2026-12-30, item 15); the cases below follow our recommendation and are **still his to confirm** before it is turned on:
  - A person who can pay both sides (`settlement:create` and `account:read` in both), with the same amount open in both, gets 422 `settlement_one_side_only` and pays with "Baixar nas duas companhias", with one date for both. When the month is closed in either company the answer is `period_closed` with the name of the company to reopen, which only this person reads.
  - Goes through on one side: who can't pay in both, different amounts (a side paid alone before is how they become equal), interest, a discount, a credit card, the other company purged, a refund's balance, and where paying both would be refused too: the other company has no account to use (none, or only credit cards), or the payment's date is before the opening of every account of one of the companies.
  - An integration key and the assistant get `settlement_one_side_only` always, a purged company included: only a person on the screen pays such a title.
  - Undoing or correcting an old settlement of one side stays as it is, and nothing recorded changes.
  - `GET /titles/{id}` answers `one_side_settlement`: `refused`, or `alone` for the screen to warn that the other company's side doesn't change. `alone` is the same whether the person can't pay there, the amounts differ, the company was purged or it has no account to use, so it tells nothing of the other company. It doesn't know the date of the payment: with `refused`, "Dar baixa" stays on the screen, for a payment older than the accounts. Absent while it is off.
- `GET /intercompany-settlements/differing` (`title:read` in both): the balances whose open amount differs between the companies, without the payroll ones for who may not see each person's pay in either company (`salary:read`, which comes with `title:read` today). Read only.
- **Audit:** `finance.settlement.register` and `finance.settlement.remove` in each company, with its own ids, the pair's id and the other company's name.
- **The switch:** `BOTH_SIDES_PAYMENT_ACTIVE` (`src/application/usecases/intercompany/both_sides.rs`) is `true`. The release before had it `false`, with the reading, the reversal of both sides and the refusal of a one-side undo already in place.
- **Going back:** the version before reads these pairs and refuses to undo one side alone. The migration `20270203100000` only widens the kinds; its down refuses while a `payment` exists.

## Purge (D4.3)

The company's side of `intercompany_settlements` leaves by the same rule, its rows locked right after the payments'.


The company's side of `intercompany_refunds` leaves by the same rule, always just before `intercompany_payments`. Before the expense's company loses its titles, its payments of a title that is payroll at that moment get `payroll = true`: the other company reads that mark once the title is gone.


`PURGE_ORDER`: the company's payment rows `FOR UPDATE` in id order first; after the settlements, transactions and titles: rows whose other side is already gone are deleted, then this company's side and `link_id` are nulled (one `UPDATE` per side); the links (offers by cascade) before the accounts; the same delete-and-null last as a sweep. The other company keeps its rows, readable by the snapshot names (`other_company_purged: true`), and the reversal answers 422 `intercompany_payment_side_purged` (AC-28). `created_by`/`deleted_by` stay until the row is deleted (I-3). `CompanyFinanceCounts` appends `sharing_links`, `account_offers`, `intercompany_payments`.

## Tables

`finance.intercompany_payments` (migration `20261111190000`): see Delta 3b. The pairwise CHECKs `intercompany_payments_expense_side`/`_account_side` keep each side whole, `_one_side` keeps one, `_link` allows `link_id` only while both exist. No foreign key on the side columns (purge deadlocks); `settlements.intercompany_payment_id` references the row (`NOT VALID`, validated by `20261111200000` with the widened CHECKs and the partial index `settlements_intercompany_payment_idx`). The downs refuse while any inter-company row or system category exists. Deploy: migrate first; forward-fix only after the first inter-company row.

`finance.intercompany_settlements` (migration `20270107140000`): each side's company and offset (no foreign key, as the payments), the names at creation, and the CHECKs `_initiator_side`, `_counterpart_side`, `_one_side`, `_link`, `_other`, `_deleted`; `offsets.intercompany_settlement_id` references it. `20270107140100` validates the offsets' foreign key and CHECKs. The down refuses while a pair exists; forward-fix only after the first one.

## Not here

The export columns (S3) are built (see `export_company` in `docs/integration.md`). The assistant's gate "full on both" and the enrichers (S5): until S5, `finance_intercompany_payment_register`/`_remove`, `finance_intercompany_refund_register`/`_remove`, and always `finance_intercompany_settlement_*` (only an owner, on the screen), are `closed` in `assistant-operations.txt`, so the assistant uses no other company's credit card. Whoever opens them makes the preview refuse an offered account with `credit_card` while `CREDIT_CARDS_OFFERED` is false. Closing periods (S6, #129 slice 2, user 2026-12-14, Q-12b): a payment or its reversal is refused with `period_closed` when the offering company's account is closed for its date (built) or the month of that date is closed in either company (built; see Intercompany in `docs/period-close.md`).
