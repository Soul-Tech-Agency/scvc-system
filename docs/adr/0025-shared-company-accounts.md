# ADR 0025: Accounts shared between companies of the same owner (#78)

**Status:** **final contract for S2, S1-A, S1-B and the frontend on MSW; DDL per Delta 3 as completed by Delta 4 (final for S1-A and S1-B)** (Software Architect, 2026-11-11, after the user's second-round decisions U-1 to U-6; see Delta 2, which is the **binding summary** and overrides everything above it). Not built. The S1 tables still need the DBA's review before S1-B's migration. Earlier status: proposed. **Delta 1 (2026-11-11):** QA Security's design review (Vigia, GO WITH CONDITIONS): M-1 live shared-owner check, L-1 owner-only grant, L-2 to L-4, M-2 variants (user's decision), spec 83877318 (AC-28, AC-29). Delta 1 overrides the text above where they differ; see the end. The S2 contract (section "S2 first") is final enough to build now. The S1 tables need the **Database Architect's review** before S1-B's migration.
**Backlog:** #78 · **Spec:** [shared-company-accounts](../product/features/shared-company-accounts.md), `build/po-shared-accounts` @ `29628cad` (AC-1 to AC-27, OQ-1 to OQ-3) · **User decisions:** `docs/delivery/decisions.md`, 2026-11-11 ~16:20 (Q1 to Q11, all (a) except Q2 (b) and Q5 (b)) · **PO discovery:** `inbox/reports/bussola-shared-accounts.md`.
**Contract:** [`0025-shared-company-accounts.openapi.yaml`](0025-shared-company-accounts.openapi.yaml) (OpenAPI 3.1 fragment with examples, for the backend and for MSW).
**Amends:** [ADR 0005](0005-mcp-multi-company-connection.md) Decision 2's sentence "there is no route that reads or writes two companies at once" (Decision 9 below). **Precedents:** [ADR 0002](0002-company-links.md) (company links, #61: audit in both companies, the membership check), [ADR 0003](0003-barter-offset.md) (a settlement kind with no account of its own company), inventory's transfer between companies (one transaction, rows of two companies, purge kept until the last side). **Interacts with:** [ADR 0004](0004-mcp-full-access.md) (classes, Decision 7 deny rules), [ADR 0022](0022-finance-entry-correction.md) (correction in place), [ADR 0024](0024-customer-credit.md) (settlement kind `credit`, on its own branch).
**Rules kept (linked, not copied):** `backend/crates/finance/docs/accounts-and-transactions.md`, `titles-and-settlements.md`, `categories-and-report.md`, `expense-report.md`, `receiving-capacity.md`; `backend/docs/events-and-queries.md`, `database.md`, `production-data.md`; `backend/crates/party/docs/company-links.md`.

## S2 first: the card as an account kind (AC-15 to AC-17), contract for immediate start

Independent of everything below. Owners: the `finance` backend developer, the frontend, and the DBA (a CHECK change only).

- **Enum value:** `AccountKind::Card`, stored and sent as **`card`**. `AccountKind` = `bank` | `cash` | `card`. pt-BR label **"Cartão"** in the export (`labels::account_kind`) and in the screens (frontend label map).
- **Validation (same `register`/`update` usecases, same permissions `account:create`/`account:update`):**
  - `bank` details are **absent** for `card`, as for `cash`. Sending `bank` with `card` gets 422 `invalid` on `bank` ("Cartão não tem banco, agência e número."). The name is unique among the company's accounts not removed (`account_name_in_use`, as today).
  - Opening balance and date as for any account, and a negative opening balance is allowed (as today). Kind, opening balance and date are locked after the first entry (`account_has_transactions`, as today; ADR 0022 Decision 10 relaxes the opening fields for the owner and applies to cards unchanged).
  - No closing day, due day or bill (#47, out of scope).
- **Behaviour:** the balance, statement, settlements, transfers, removal (zero balance) and purge are those of any account (AC-16). Paying the bill is an ordinary transfer from a bank account to the card ([A] in the spec).
- **Wire:** `AccountData.kind` and `RegisterAccountBody.kind` gain `card` in the enum. This is additive for readers that treat the kind as display data. The frontend must not assume `bank_code` exists for a non-`cash` account.
- **Migration (finance, DBA ack):** replace the unnamed inline CHECK, Postgres name `accounts_kind_check`, with a named `accounts_kind_check CHECK (kind IN ('bank','cash','card'))`.
  - Add it `NOT VALID`, then `VALIDATE` in the same migration. The table is small and `lock_timeout = '5s'` applies.
  - **Down:** refuses while any `card` row exists (production-data rule). Otherwise it restores the two-value CHECK.
- **Export:** the accounts CSV's kind column writes "Cartão". There is no new column.
- **Assistant:** no new operation. `finance_account_register`/`_update` accept the new value through the generic preview. The preview shows the kind label.
- **Tests:**
  - `text_enum_tests!(AccountKind)` with the third value;
  - register a card without `bank`, and with `bank` (422);
  - lock of the kind after an entry;
  - the export label;
  - the migration's up and down (down refused with a card row);
  - HTTP: `POST /accounts` with `kind: card` returns 201 and `bank: null`.
- **Open for the PO/user (does not block S2): Q-S2-1.** `GET /finance/reports/receiving-capacity` sums **every** account not removed into "Caixa" (`receiving-capacity.md`). So a card's negative balance (an open bill) will lower "Caixa" and the capacity. Is that wanted, or are cards left out of "Caixa"? The default as built is "included" (the account rule). Excluding them is a one-line filter if the user asks.

## Context: facts from the code (`build/first-round` @ `07001523`)

Confirmed in the code. The PO could not find these in the documents.

| Topic | What exists |
|---|---|
| **Cash flow** | **No cash-flow report.** The routes under `/finance/reports/` are `categories`, `expenses`, `contracts-totals`, `harvest-position` and `receiving-capacity`. Money in an account shows in its **balance**, which is never stored but computed from `finance.transactions`, in the **statement** (`GET /transactions?account_id=`, with `balance_after`), and in receiving capacity's "Caixa" (the sum of account balances). So "the account owner's cash flow" (Q6) means A's balance, A's statement and A's "Caixa". All three follow automatically from a transaction in A |
| **Bank reconciliation** | **None.** The two `reconcile` hits are internal arithmetic (`brokerage.rs`, `purchase/reject.rs`), not bank reconciliation |
| **Closed periods** | **None in any module.** The only "closing" is `harvest_closing` (`finance/docs/harvest-position.md`). It is the grain position at the end of a harvest: owner-reopenable, it never blocks a finance entry, and it is not an accounting period. No `period`/`lock_date` exists in code or migrations. **OQ-2 is answered "no": AC-24 has nothing to check today** (Decision 8) |
| Accounts | One company each (`company_id`), kinds `bank`/`cash`. A new transaction locks its account `FOR SHARE` and refuses a removed one. Removing an account locks it `FOR UPDATE` and refuses a non-zero balance (`unit_of_work.rs`) |
| Settlements | Kinds `payment { account_id }` and `offset { offset_id }` (ADR 0003). `credit` is added by ADR 0024 on `build/be-71-credit-s3b2`. Only barter offsets and credit compensations are removed automatically; a `payment` settlement is removed only by `DELETE /settlements/{id}`. Every guard on a title with settlements goes through `Title::has_settlements()` |
| One commit, two companies | The finance unit of work (`Changes` → `commit`) writes every row with its **own** `company_id` in one Postgres transaction. Inventory's transfer between companies already writes rows of two companies in one commit |
| Cross-module | Events go through a **transactional outbox** and are delivered **asynchronously** (`events-and-queries.md`). A party change can therefore not remove finance rows in the same transaction. Queries between modules use ports implemented in `app` (`PartyMembershipDirectory` exists) |
| Reports | The category report and the expense report count the settlements of **the company's own** payables, and the expense report counts **all kinds** (`s.kind` is used only to split `offset_paid`), plus manual `Out` transactions. Receiving capacity counts only receivables of origin `Sale`/`Fixation` and payables of origin `Purchase`. The expense report has an "outside" mechanism by `system_key` |
| Titles | A receivable and every generated payable need `partner_id` (`titles_partner_check`). `(origin, origin_id)` is unique among titles not removed, **across companies** |

## Decision 1: where the link and the offers live: `finance`

| Option | For | Against |
|---|---|---|
| **A. Link and offers in `finance`** (`finance.sharing_links`, `finance.account_offers`); party only answers "is this user an owner of company X" through a port | Removing a link withdraws its offers, and a settlement checks the link and the offer under row locks in **the same transaction** as its writes, so "no new use at once" (AC-21) holds with no window. One module owns the whole money rule. No async gap | "Company relation" data outside `party` |
| B. Link in `party`, offers in `finance` | The link sits next to companies and memberships | Link removal reaches finance only through the async outbox: offers would outlive the link for seconds to minutes, and a settlement would need a port read outside its transaction (a check-then-write race). Two modules to purge in lockstep |
| C. Reuse #61's `party.company_links` | One "link" concept | Different meaning: Farm↔GrainMerchant only, tied to a partner record, read-only grain balance, created by the grain merchant's owner. The PO keeps it unchanged |

**Decision: A.** The link is a **finance sharing link** ("vínculo de contas entre companhias"), not a general "same owner" declaration. #61's `CompanyLink` is untouched. `party` gains nothing but the port implementation in `app`.

### Who may do what

| Act | Who | Check (in order) | Refusal |
|---|---|---|---|
| Create a link (AC-8) | a **user** who is an **owner of both** companies | `caller.require_user()`; `actor.require_owner()` in the active company; `OwnerDirectory::is_owner(other_company_id, user_id)` (party port, live) | 403 `forbidden`, the same for "not an owner there", "not a member there" and "no such company" (no oracle, #61 precedent); 422 `invalid` on `company_id` for the active company itself; 409 `company_link_exists` "Estas companhias já estão vinculadas." for a live pair |
| Remove a link (AC-21) | an owner of **either** side | `require_user`, `require_owner` in the active company, which must be a side (otherwise 404) | — |
| Offer an account (AC-9) | an owner of the **account's** company | `require_owner`. The link is live and the active company is a side. The account is the active company's and not removed (otherwise 404) | 409 `account_already_offered` for a live offer of that account on that link |
| Withdraw an offer (AC-22) | an owner of the account's company | the same | — |
| See the accounts offered **to** the active company (AC-9, AC-12) | an owner, or a member with `shared_account:use` | — | 403 |
| See the links and the active company's own offers | an owner | the screen is owner-only | 403 |

Integration keys, `System` and the assistant never create or remove a link or an offer (`require_user` plus the `closed` class, Decision 9).

- **The client never sends the other company's id except when creating a link.** There the caller must prove ownership of it. Every later request names the **link id** or an **account id**, resolved server-side through a live offer to the active company (Decision 3).
- **What crosses** (AC-2, Q4): the other company's **name** and the offered accounts' **names**. No balance, statement, kind, bank data or other company id is sent. Links are answered as `{ id, other_company: { name }, ... }` without the other company's id.

## Decision 2: the specific permission (Q5) and OQ-3

- **New permission `shared_account:use`** in `finance::PERMISSIONS` ("Usar conta de outra companhia" in `frontend/src/lib/permissions.ts`; wording for the Designer). An owner has it, as every permission. Integration keys never get it (their fixed lists don't include it).
- **Register** (AC-3): `settlement:create` **and** `shared_account:use` in the **paying company B** (the expense's company, the active one).
- **Reversal** (AC-10): `settlement:delete` **and** `shared_account:use` in B.

**OQ-3, the Architect's opinion: the default is acceptable for the isolation boundary, with four conditions.**
- **The default:** no membership in A; the authorization is the owners' link plus A's offer.
- **Why it is acceptable:**
  - A's consent is explicit, per account, per target company, and revocable at once. An owner of both made the link, and an owner of A made the offer.
  - What B's member reaches in A is narrow: one `Out` transaction on an offered account, plus one receivable that records B's debt. They read nothing of A but names.
  - The system records payments; it does not move money (paying through the bank is out of scope). The risk is the **integrity of A's books**, not theft through the system, and A sees every such entry, labelled, with who made it.
  - Requiring membership in A would make a second permission administration necessary. It adds nothing in the user's case (the same owner, member of both).
- **The conditions:**
  1. Every write is audited **in A** with the actor's user id and the request's company (B), in a copy of the action (Decision 7). A's audit screen must render a non-member actor's name. To check in S1: the audit read resolves names from `party.users`, not only from A's members.
  2. The offer and the link are checked **live, under a row lock, in the same transaction** as the write (Decision 3), so a withdrawal stops new uses at once.
  3. The **assistant** is stricter: write consent (`full`) on **both** companies (Decision 9), which in practice requires membership in A.
  4. QA Security tests the forged-id cases of Decision 3 before S1 is marked built.
- **Residual risk:** any owner of B, including one with no tie to A, and any member B's owners grant `shared_account:use`, can record entries in A's offered accounts. The stricter alternative, for the user to choose: "also a member of A with `shared_account:use` there". That is one extra port check (`MembershipDirectory::allows(A, user, "shared_account:use")`) and changes no table, so it can be switched later without migration.

## Decision 3: the payment that writes in two companies (S1, AC-4 to AC-6, AC-11 to AC-13)

### Resource

A new aggregate **`IntercompanyPayment`** ("pagamento com conta de outra companhia"), route **`POST /intercompany-payments`** (`finance_intercompany_payment_register`), issued in the **expense's company B**.
- **Not** an extension of `POST /settlements`. The ordinary route keeps "an account of the company" exactly as today, so its isolation tests stay valid, and a foreign account id there still answers 404.
- Every cross-company write gets its **own operation id**, which gives it its own permission, class, enricher, audit action and deny rule (Decision 9). It never hides behind an ordinary route. This is the lesson of #71's settlement-estorno gap (ADR 0024 Delta 5).

Body (B's view, no company id): `{ title_id, installment_number, account_id, amount, interest, discount, settled_on, version? }`.

### Checks, in order (all in B's usecase `RegisterIntercompanyPaymentUseCase`)

1. `caller.require_user()`. `actor.require("settlement:create")` and `actor.require("shared_account:use")`, giving 403 and nothing written (AC-3).
2. The title is found by `(B, title_id)`, not removed, otherwise 404. It must be a **payable**: a receivable gets 422 `intercompany_payable_only`, "Só contas a pagar podem ser pagas com a conta de outra companhia." (S1 scope; receiving into A's account is a PO question, Q-1 below). An inter-company title of origin `intercompany_*` gets 422 `intercompany_title_own_account`, "Dê baixa no acerto entre as companhias com uma conta da própria companhia." (no circular debts). The version is checked as today.
3. **The account is resolved only through an offer to B.** A live offer (`account_id`, `offered_to_company_id = B`, `withdrawn_at IS NULL`) on a live link, with A not removed (`OwnerDirectory`/company-directory check), gives `account_company_id = A`, read from the offer row and **never from the client**.
   - No offer row to B for that account, ever: **404 `not_found`**. That covers an own account of B (use `POST /settlements`), another company's account never offered, a forged id, or a company with no link (AC-1).
   - An offer to B that was withdrawn, or whose link was removed: **422 `account_not_offered`**, "Esta conta não está disponível para esta companhia." (AC-6, AC-21). This tells nothing new: B saw that name when it was offered.
   - The account is read with A's id. If it is removed: 422 `account_not_offered` (the same: a removed account is no longer offered). Before its opening date: the same `account.check_date` error as for an own account (AC-6).
4. `Title::settle` as today: `settlement_exceeds_installment`, and `net = amount + interest − discount > 0`.

### What one commit writes (AC-4)

| Row | Company | Content |
|---|---|---|
| `Settlement` | B | kind **`intercompany { intercompany_payment_id }`**, `account_id` NULL (as `offset`), amount, interest, discount, settled_on. B's title is saved with its version |
| `Transaction` | **A** | `Out` of `net` on the offered account, `occurred_on = settled_on`, origin **`intercompany(payment_id)`**, description = the B title's description. A's balance, statement and "Caixa" follow (Q6, AC-18) |
| `Title` receivable | **A** | origin **`intercompany_receivable(payment_id)`**, one installment of `net`, due `settled_on` ([A] AC-5), system category `IntercompanyReceivable`, `partner_id` NULL |
| `Title` payable | B | origin **`intercompany_payable(payment_id)`**, the same shape, system category `IntercompanyPayable`, `partner_id` NULL |
| `IntercompanyPayment` | both (one row) | the ids above, both company ids, the account id, the link id, `net`, settled_on, and **name snapshots**: the expense company's, the account company's and the account's names at creation (Q10: "readable as it was"; AC-23) |

- **Partner-less inter-company titles.** `titles_partner_check` gains `OR origin IN ('intercompany_receivable','intercompany_payable')`. The counterpart is the other company, shown by its snapshot name through the payment row. No partner record is created in either company: that would be a write into `party`, and the other company may not be a partner at all. If the user wants the debt under an existing partner record (e.g. the farm is already a producer at the grain merchant), that is Q-2 below.
- **Two origins, not one.** `(origin, origin_id)` is unique across companies, so the two titles cannot share one origin value.
- **System categories** `intercompany_receivable` (income) and `intercompany_payable` (expense) are created per company like the existing system ones. They are **left out of** the category report, the expense report (as "outside", never in `total`) and every revenue or expense total (AC-5, AC-19). Names are for the Designer/PO, e.g. "Acerto entre companhias (a receber)" / "(a pagar)".
- **The B expense still counts in B** (AC-19): the expense report already counts every settlement kind of B's payables. **A's reports don't move**: A's `Out` has origin `intercompany`, not `manual`, and the category report counts only manual transactions and settlements of A's own titles.
- **Paying off the debt** (OQ-1 default): the two inter-company titles are ordinary titles, settled later by ordinary `POST /settlements` in each company. Those settlements also stay out of the reports through the categories. An "acerto" that settles both at once is S7, if the user asks.

### Labels (AC-11)

These are computed at read time from the payment row's snapshots; nothing is stored as text on the transaction.
- **A's transaction** carries `intercompany: { payment_id, company_name: B }`. The screen labels it "Pagamento da {B}: {descrição}".
- **B's settlement** carries `intercompany: { payment_id, account_name, company_name: A }`. The screen labels it "Paga com a conta {conta} da {A}".
- **Each inter-company title** carries `counterpart_company_name`.
- No answer to B contains A's account id beyond the one B sent, nor A's transaction or receivable ids.

### Concurrency and lock order (AC-13)

The finance unit of work takes the locks in **one global order**, which every write that touches these rows follows:

`sharing_link` → `account_offer` → `account` (A) → `title` rows (by id) → `intercompany_payment` → inserts.

| Write | Locks |
|---|---|
| Payment register | link `FOR SHARE` (live), offer `FOR SHARE` (live), A's account `FOR SHARE` (not removed; this already exists in `write_transaction`), B's title by version (`UPDATE ... WHERE version`) |
| Link removal | link `FOR UPDATE`, then its offers `FOR UPDATE` (withdrawn in the same commit) |
| Offer withdrawal | link `FOR SHARE`, offer `FOR UPDATE` |
| Account removal in A | account `FOR UPDATE` only, **unchanged**. It does not touch offers: a removed account's offer is simply unusable (step 3), so no account → offer lock order exists and nothing can deadlock against a payment |
| Payment reversal | payment row `FOR UPDATE`, then the titles in id order |

- Two payments of the same installment from accounts of two companies: B's title version makes the second one 409 `conflict`. Nothing is settled above the installment (AC-13, as today).
- A link removed or an offer withdrawn while a payment is in flight: one of them waits for the other's lock. A payment that committed first stays, as a past use (AC-21). One that runs after finds the row withdrawn and answers 422.
- **DBA to confirm** the order against the existing `write_*` order in `unit_of_work.rs`.

### Reversal (AC-10)

**`DELETE /intercompany-payments/{id}`** (`finance_intercompany_payment_remove`), only from **B**, with `settlement:delete` + `shared_account:use`.
- From A, the answer is 403 `forbidden`: A's owner stops future uses by withdrawing the offer. Whether A may reverse is Q-3 below.
- **One commit:** B's settlement removed (its title reopens), A's transaction removed, both inter-company titles removed, and the payment row `deleted_at`/`deleted_by`. Everything is soft, as today.
- **Refused** with 422 `intercompany_title_has_settlements`, "O acerto entre as companhias já tem baixas. Estorne-as antes.", when either inter-company title has a settlement not removed. Nothing changes.
- **Allowed with the offer withdrawn or the link removed** (reversing a past use is not a new use). **Refused** when A is purged: the side is gone, so the answer is 422 `intercompany_payment_side_purged`, "A outra companhia foi excluída; este pagamento não pode mais ser estornado.", for the PO to confirm.

**Indirect paths closed** (each refuses and changes nothing):

| Path | Answer |
|---|---|
| `DELETE /settlements/{id}` of kind `intercompany` | 422 `settlement_intercompany`, "Esta baixa foi paga com a conta de outra companhia. Estorne pelo pagamento." (not a delegation, so the assistant gate and the permission stay on one operation) |
| `DELETE /transactions/{id}` of origin `intercompany` | 422 `transaction_from_intercompany_payment`, "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento." |
| Removing an inter-company title | already refused: it is generated (`title_generated`) |
| Editing an inter-company title | the total is fixed (`title_total_fixed`, as today); description and due date are editable while unsettled (as for any generated title) |
| **ADR 0022** `PATCH /settlements/{id}` on kind `intercompany` | 422 `settlement_intercompany` (reverse and register again). Changing an ordinary settlement's `account_id` to another company's account gets 404, as today |
| **ADR 0022** `PATCH /transactions/{id}` of origin `intercompany` | the same 422 as the transaction removal |
| Automatic removals (barter `undo`, ADR 0024 credit undo) | they touch only `offset`/`credit` settlements. A title with an `intercompany` settlement is guarded by `has_settlements()`, as with any payment |

## Decision 4: reads and what the other company sees (AC-2, AC-9, AC-12, Q4)

| Route | Who | Answers |
|---|---|---|
| `GET /sharing-links` | owner | the links where the active company is a side: `id`, `other_company.name`, `created_at`, `offered_by_us: [{ account_id, account_name }]` (own accounts, full ids), `offered_to_us: [{ account_id, account_name }]` (names) |
| `GET /offered-accounts` | owner or `shared_account:use` | the account picker's second group (AC-12): live offers to the active company: `account_id`, `account_name`, `company_name`. No kind, balance or bank data |
| `GET /intercompany-payments`, `GET /intercompany-payments/{id}` | `settlement:read` | the payments where the active company is **either** side, each in **that side's view**: B sees its settlement, title and payable plus A's name and account name; A sees its transaction and receivable plus B's name and the B title's **description only**, never B's title id or partner |

Q4 holds by construction: no route answers another company's balance, statement or rows. `GET /accounts`, `GET /transactions` and `GET /settlements?account_id=` stay single-company, so B's `account_id` filter on A's account answers nothing.

## Decision 5: views, reports, exports (S3, AC-18 to AC-20)

| Where | A (the account's company) | B (the expense's company) |
|---|---|---|
| Balance, statement, "Caixa" | the `Out` is there (automatic) | nothing changes |
| Category and expense reports | nothing (origin `intercompany`; the receivable's category is excluded) | the expense is counted (its settlement); the inter-company payable is excluded |
| Payable/receivable lists | the inter-company receivable, with B's name | the inter-company payable, with A's name |
| Receiving capacity | unchanged (only `Sale`/`Fixation` receivables count) | unchanged |
| Export (`data_export`) | transactions: `origin = intercompany` with "Pagamento da {B}"; titles: the receivable with "Companhia: {B}"; links and offers with the other company's **name** | settlements: kind `intercompany` and a column **"Conta de outra companhia"** = "{conta} ({A})", no bank data; the payable with "Companhia: {A}"; links with names |

The export never carries the other company's ids, only its names. Its column names are for the data-export owner, with the PO.

## Decision 6: removal and purge (S4, AC-21 to AC-23)

- **Link removed:** soft (`removed_at`, `removed_by`), and its live offers withdrawn in the same commit. Payments stay (AC-21). A new link of the pair starts with **no offers** (Q1 default).
- **Offer withdrawn / account removed in A** (AC-22): new uses stop (Decision 3, step 3). Past payments stay. Account removal keeps its zero-balance rule. A's `Out` entries are A's own transactions and count in that balance as any other.
- **Company removed (soft):** its links are left out of the other company's lists, and payments with it are refused (step 3: the other company must not be removed). Past rows stay.
- **Company purged** (`CompanyPurged`, finance's existing subscriber, AC-23), in one transaction:
  - it deletes the purged company's own rows (transactions, titles, settlements: today's purge);
  - it deletes the links where it is a side and every offer of those links;
  - in `intercompany_payments` it sets **that side's** columns to NULL (company id, account id, its settlement/transaction/title ids, `link_id`), keeping the name snapshots;
  - it deletes a payment row whose two sides are both NULL.

  So the other company keeps its settlement/transaction and its inter-company title, readable with the purged company's **name as text**, and no id of the purged company stays (AC-23). This is the inventory transfer's "kept until the last side" rule, applied per column. The purge's export includes the purged company's own rows of this feature (it runs before the deletion, as today).
- **No foreign key crosses companies on a side column that a purge nulls.** The DBA decides between `ON DELETE SET NULL` FKs and none plus the subscriber.

## Decision 7: audit (AC-7)

- Each write records **one `ActionPerformed` per company** (the #61 precedent). Each copy carries its own `company_id`, the actor, `assistant_connection_id`, and **only that company's record ids**, plus the other company's **name**.
  - `finance.sharing_link.create` / `.remove`
  - `finance.account_offer.create` / `.remove`
  - `finance.intercompany_payment.create` / `.remove`
- A's copy of a payment names A's transaction and receivable. B's copy names B's settlement, title and payable.
- The `RequestHandled` record stays in B (the request's company), as ADR 0005 says.

## Decision 8: closed periods (S6, AC-24)

None exist (Context). **S6 becomes a requirement on the future closing feature, not code now:** when a period closing exists, it exposes one `finance` check `PeriodGuard::is_open(company_id, date)`, and the payment register and reversal call it for **both** companies before writing (422 `period_closed`, AC-24). So that ADR must name this usecase as a caller. S6 stays blocked as specified; nothing in S1 changes for it.

## Decision 9: the assistant (S5, AC-25 to AC-27) and the amendment to ADR 0005

**Classification** (`backend/assistant-operations.txt`):

| Operation | Class | Delete | Label |
|---|---|---|---|
| `finance_intercompany_payment_register` | `write_s` | - | Pagar com conta de outra companhia |
| `finance_intercompany_payment_remove` | `write_s` | soft | Estornar pagamento com conta de outra companhia |
| `finance_intercompany_payment_list` / `_get` | `read` | - | Listar / Ver pagamentos com conta de outra companhia |
| `finance_offered_account_list` | `full_read` (Delta 6) | - | Listar contas oferecidas por outras companhias |
| `finance_sharing_link_list` | `full_read` (Delta 6) | - | Listar vínculos de contas entre companhias |
| `finance_sharing_link_register` / `_remove`, `finance_account_offer_register` / `_remove` | `closed` | - (`remove` soft) | - |

**Deny rule in `app`'s gate (ADR 0004 Decision 7 pattern), "write consent on both" (AC-26):**
- **When:** for an assistant caller, on `finance_intercompany_payment_register` and `_remove`, at confirmation registration **and** at the write.
- **How:** `app` resolves the account's company with a new `finance` public query.
  - Register: `finance::find_offered_account_company(pool, active_company, account_id) -> Option<Uuid>`, through a live offer to the active company only.
  - Remove: `finance::find_intercompany_payment_account_company(pool, active_company, payment_id)`.
  - When it is `Some(A)`, the request is refused unless **the connection has an active `full` row for A** and the member is still a member of A (`party::find_membership`, live).
  - When it is `None`, the request goes on to the usecase, which answers 404/422.
- **Answer:** 403 `forbidden`, "O assistente só usa a conta de outra companhia quando a conexão tem acesso completo às duas companhias.". Nothing is registered or written.
- **Why the gate:** consent is `auth`/`app` data, and the confirmation must be refused before the member confirms.
- **Rate limits** count in B only, the request's company.

**MCP (Cinzel), enricher for `finance_intercompany_payment_register`** (AC-25). The preview names:
- both companies: line 1 "Empresa: {B}", and "Conta de {A}: {conta}";
- the title, installment, amount, interest, discount and net;
- the lines "Cria uma conta a receber de R$ {x} na {A} contra a {B}" and "Cria uma conta a pagar de R$ {x} na {B} para a {A}".

The reversal's enricher names the same and "Remove o lançamento na conta {conta} da {A} e as contas do acerto". Each is alone in its confirmation (ADR 0004 Decision 5).

**AC-27:** an injected instruction read in A builds nothing in B by itself (ADR 0005 Decision 4 tool rules). A payment is always B's own preview and confirmation. A's audit copy carries the connection id, so A's owner sees it as an assistant write.

**Amendment to ADR 0005 Decision 2:**
- **New text:** "A request names one company. One route writes rows in a second company: `finance_intercompany_payment_register`/`_remove`, and only through a live offer of that company's owner (ADR 0025); for an assistant caller only when the connection holds `full` on both."
- Reads still never merge two companies' data: they answer names only.

## Migration (DBA review before S1-B)

All additive, in `finance`. Sketch for the DBA, not final DDL:

```sql
CREATE TABLE finance.sharing_links (
  id UUID PRIMARY KEY,
  low_company_id  UUID NOT NULL,          -- the pair in uuid order, so (A,B) = (B,A)
  high_company_id UUID NOT NULL,
  created_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL,
  removed_at TIMESTAMPTZ, removed_by UUID,
  CONSTRAINT sharing_links_pair CHECK (low_company_id < high_company_id),
  CONSTRAINT sharing_links_removed CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);
CREATE UNIQUE INDEX sharing_links_live_uq ON finance.sharing_links (low_company_id, high_company_id) WHERE removed_at IS NULL;
CREATE INDEX sharing_links_high_idx ON finance.sharing_links (high_company_id);

CREATE TABLE finance.account_offers (
  id UUID PRIMARY KEY,
  link_id UUID NOT NULL REFERENCES finance.sharing_links (id) ON DELETE CASCADE,
  account_id UUID NOT NULL, account_company_id UUID NOT NULL,   -- FK (account_id, account_company_id) -> accounts (id, company_id)
  offered_to_company_id UUID NOT NULL,
  created_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL,
  withdrawn_at TIMESTAMPTZ, withdrawn_by UUID,
  CONSTRAINT account_offers_other CHECK (account_company_id <> offered_to_company_id)
);
CREATE UNIQUE INDEX account_offers_live_uq ON finance.account_offers (account_id, offered_to_company_id) WHERE withdrawn_at IS NULL;
CREATE INDEX account_offers_to_idx ON finance.account_offers (offered_to_company_id) WHERE withdrawn_at IS NULL;

CREATE TABLE finance.intercompany_payments (
  id UUID PRIMARY KEY,
  link_id UUID,                                              -- NULL once the link is purged
  expense_company_id UUID, account_company_id UUID,          -- NULL once that side is purged
  account_id UUID, settlement_id UUID, payable_title_id UUID, transaction_id UUID, receivable_title_id UUID,
  expense_company_name TEXT NOT NULL, account_company_name TEXT NOT NULL, account_name TEXT NOT NULL,
  amount BIGINT NOT NULL CHECK (amount > 0), settled_on DATE NOT NULL,
  created_by UUID NOT NULL, created_at TIMESTAMPTZ NOT NULL, deleted_at TIMESTAMPTZ, deleted_by UUID
);
-- indexes on expense_company_id and account_company_id (lists per side), settlement_id, transaction_id
```

- **`finance.settlements`:**
  - `kind` gains `intercompany`;
  - add `intercompany_payment_id UUID`;
  - widen the kind/account CHECK: `intercompany` has a payment id, no account and no offset.
- **`finance.transactions`:** `origin` gains `intercompany` (CHECK widened; `origin_id` = the payment id).
- **`finance.titles`:**
  - `origin` gains `intercompany_receivable` / `intercompany_payable`;
  - `titles_partner_check` widened for them.
- **`finance.categories`:** system keys `intercompany_receivable` / `intercompany_payable`.
- **Coordination:** ADR 0024 adds settlement kind `credit` and its CHECK on `build/be-71-credit-s3b2`. Whichever merges second rebases its CHECK change onto the other's. One named constraint is changed per migration.
- **Downs:**
  - each refuses while a row uses a new value;
  - the new tables' down refuses while any row exists (production-data rule);
  - no data is backfilled (nothing exists yet).

## Slices, owners and parallel start

The contract first: this ADR and the YAML. Frontend starts on **MSW** from the YAML's examples as soon as this commit exists.

| # | What | Owner | After | Parallel with |
|---|---|---|---|---|
| **S2** | card kind (section "S2 first") | finance backend developer, frontend; DBA ack (CHECK) | now | everything |
| S1-A | `sharing_links` + `account_offers`: usecases, routes, audit in both companies, `OwnerDirectory` port in `app`, `shared_account:use` in `PERMISSIONS` and the frontend label map | finance backend developer | DBA review of the tables | S1-C |
| S1-B | `IntercompanyPayment` register/reversal/reads, the settlement kind, transaction origin, title origins, system categories, report exclusions, the indirect-path refusals (Decision 3) | finance backend developer (the same as S1-A, or a second one after S1-A's tables merge) | S1-A tables | S1-C |
| S1-C | screens: link (owner of both), offers, the account picker's second group, the payment, the labels | frontend, on MSW | this YAML; Designer | S1-A/B |
| S3 | export columns and labels; statement/settlement labels (if not done in S1-B) | finance + data_export owner, frontend | S1-B | S4, S5 |
| S4 | purge per column, link/offer/account removal effects, company-removed check | finance backend developer | S1-B | S3, S5 |
| S5 | classification lines; the gate rule plus the two `finance` queries (`app`); the MCP enrichers | Trilho/`app` integration; Cinzel (`mcp`) | S1-B | S3, S4 |
| S6 | blocked (Decision 8) | — | a closing feature | — |

**Validation expectations:**
- **Unit tests** for each refusal of Decision 3, including the indirect paths, and for the lock order (two concurrent payments on one installment give one 409).
- **Router tests per AC-1 forged-id case:**
  - an account of a non-linked company;
  - an account of a linked company but not offered;
  - an offer to a third company;
  - B's own account on the intercompany route;
  - an A-only member;
  - the A-side reversal.
- **The export** of both sides.
- **Purge** of A and of B in either order.
- **Assistant:** the gate test with `full`/`read`/absent on A, at registration and at the write.
- **QA Security** signs off S1, S4 and S5.

## Open questions (for the PO/user; nothing here is decided by the Architect)

- **Q-1 (PO):** S1 handles only **payables** (B's expense paid from A's account; the spec's case). Should a **receivable** of B be received **into** A's account (the money enters A, A owes B)? The design supports it symmetrically (a new direction, the same rows), and it is out of S1.
- **Q-2 (PO/user):** the inter-company titles have **no partner**; they name the other company. If the farm is already a partner (producer) at the grain merchant, should B's payable be under that partner record (for instance to see it next to the producer's other titles)? The default is no.
- **Q-3 (PO):** may **A's owner** reverse a payment made with A's account? The default, per AC-10, is no: only B, and A withdraws the offer.
- **Q-4 (PO):** may a payment be reversed after the other company was **purged**? The default is no (`intercompany_payment_side_purged`).
- **Q-5 (PO):** the names on old entries are snapshots taken at creation (the company and account names "as they were"), not the current names after a rename. Is that OK?
- **Q-S2-1 (user):** does a card's negative balance count in receiving capacity's "Caixa"? (section S2).
- **OQ-1, OQ-2, OQ-3:** OQ-1 keeps the PO default. OQ-2 is answered by the code: no closings exist. OQ-3 has the opinion of Decision 2 and stays the user's choice.

## Consequences

- One finance route writes rows of two companies, guarded by a live offer, a specific permission and, for the assistant, consent on both. Every other route keeps the single-company rule unchanged.
- Two new title origins and two system categories keep the inter-company debt out of every revenue/expense figure. Every report query that filters by category must respect the exclusion, and S1-B's tests cover the two existing reports.
- The link is a finance concept. A later general "same owner" relation in `party` would map to it, not replace it silently.
- Reversible: the tables are additive. Turning the feature off means withdrawing the offers, and past rows stay readable.

## Delta 1 (2026-11-11): QA Security's design review, and spec 83877318

**Source:** `inbox/reports/vigia-sec-shared-accounts-design.md`. The verdict is GO WITH CONDITIONS: 0 Critical, 0 High, 2 Medium, 4 Low, 5 Info. Spec `build/po-shared-accounts` @ `83877318` (AC-3, AC-10, AC-12 name `shared_account:use`; new AC-28 and AC-29). This delta **overrides** the decisions above where they differ.

### D1.1 M-1: a live "still share an owner" check at every use

- **New party port in `finance`:** `OwnerDirectory::share_an_owner(a, b) -> bool`.
  - It is true when **at least one user is an owner of both** companies now, and neither company is removed.
  - It is implemented in `app` over `party` (one query on the memberships of the two companies). It sits next to `is_owner` (Decision 1), so it is one port with two methods.
- **Where it is checked, and the answer:**

| Use | When `share_an_owner(A, B)` is false |
|---|---|
| `POST /intercompany-payments` (step 3, after the offer resolves A) | 422 `account_not_offered`, the same body as a withdrawn offer (no new oracle) |
| `DELETE /intercompany-payments/{id}` from **B** | 422 `account_not_offered`, "Esta conta não está disponível para esta companhia." The past use stays. A's side can still undo it if D1.3 variant (b) is chosen |
| `GET /offered-accounts` | the pair's accounts are left out |
| `POST /sharing-links/{id}/offers` | 422 `link_owner_not_shared`, "As companhias não têm mais um dono em comum." (only the owner of the account's company sees it, and they own that side) |
| `GET /sharing-links` | the link is answered with `shared_owner: false`, so the owner sees why the offers are unusable. The link is **not** removed automatically |

- **Why a check and not only cleanup.** Ownership lives in `party`, and an ownership change reaches `finance` only through the async outbox. So the control is the live check at use time. An optional `finance` subscriber to a party ownership event that withdraws the offers is **cleanup only**, and not in S1.
- **Residual (Info):** the check is a port read, not a lock inside the payment's transaction. An ownership change that commits during a payment's few milliseconds may let that one payment through. Ownership changes are rare and done by a person, and the payment stays visible and reversible. Accepted, as the PL-2-style residual races elsewhere.
- **Tests:**
  - owner removed from A: payment 422, account not listed;
  - A's owner role moved to someone not in B: the same;
  - a second common owner remains: payment works;
  - a removed company: false.

### D1.2 L-1: `shared_account:use` is granted by an owner only

- **Party:** a new kernel list `OWNER_GRANTED_PERMISSIONS = ["shared_account:use"]`, published by `finance` next to `PERMISSIONS` and read by `app`.
  - `ensure_can_grant`, in `party/src/application/usecases/member/mod.rs`, refuses a **non-owner** actor who **adds** a permission of that list with 403 `forbidden`. This covers member register (`POST /members`, adding an existing user by contact) and member update (`PATCH /members/{id}`), the only two write paths of a member's permissions; the product has no invitation (Delta 7c).
  - **Removing** the permission stays open to whoever may update the member, since it narrows access.
  - Owner: party developer (Torno or the Maestro's choice), one rule plus tests, in S1-A.
- **Integration keys:** `auth_integration_key_register`/`_update` refuse `shared_account:use` with 422 `invalid` on `permissions`, "Chaves de integração não usam conta de outra companhia.". It is defense in depth: keys are already refused by `require_user`.
- **Assistant:** ADR 0004 Decision 7's grant rule gains it. `party_member_register`/`_update` from an assistant caller adding `shared_account:use` are refused like `member:*` ("O assistente não dá permissão para usar conta de outra companhia."). In S5.

### D1.3 M-2: who may reverse. Two variants; the route shape is ready for both

The user decides (Q-3, the Maestro is asking). The PO's current text (AC-10 @ `83877318`) is variant (a). QA Security recommends (b).

| | **(a) only B reverses** (AC-10 as written) | **(b) B, or an owner of A** (Vigia's recommendation) |
|---|---|---|
| Who | `settlement:delete` + `shared_account:use` in B | the same in B; **or** the active company is A and the caller is an **owner** of A (no permission grants it) |
| A's remedy for a wrong or abusive entry | none beyond withdrawing the offer, and the entry stays in A's balance and receivables | A's owner undoes it in one commit |
| Code | as designed | one branch in the usecase's authorization (`side == account` ⇒ `require_owner`); the D1.1 share check is **skipped** on A's side (A cleans its own books even after ownership ended) |
| Tests | as designed | +5: A's owner reverses; an A non-owner gets 403; an A member with `shared_account:use` gets 403; the same `intercompany_title_has_settlements` guard; the audit in both companies with the A actor |
| Assistant | `_remove` from B only | `_remove` from A also needs `full` on **both** (the gate resolves B from the payment row) |
| Frontend | the reverse action on B's settlement | also on A's statement line (owner only) |
| Schema / route | none | **none**: the same `DELETE /intercompany-payments/{id}`, answered by the active side |
| Cost | 0 | about half a day of backend and a small frontend change. It can be added after S1-B without migration |

- **The contract carries both.** Under (a), a `DELETE` from A gives 403 `forbidden`. Under (b) it gives 204 for an owner of A.
- The YAML documents both. S1-B builds (a) and keeps the side branch as one function, unless the user answers before S1-B starts.

### D1.4 L-2: no refusal on the route depends on A's data

- **Before the opening date of A's account:** 422 `invalid` on `settled_on`, "A data é anterior à abertura desta conta.", **without the date**. `Account::check_date` gains a variant without the date, or the usecase maps its error. The ordinary routes keep today's message.
- **Rule:** on `POST`/`DELETE /intercompany-payments`, the only refusals that depend on A's state are:
  - the offer, link or ownership state, which give 422 `account_not_offered`;
  - the opening date, which gives the message above;
  - the purge, which gives `intercompany_payment_side_purged`.
  - *(added by Delta 9, `DELETE` only)* a settlement on A's inter-company receivable, which gives 422 `intercompany_title_has_settlements` (Decision 3 "Reversal", D2.2, AC-10/AC-30).

  No error names A's balance, kind, other entries or ids. The account has no negative-balance rule, and none may be added on this route.

### D1.5 L-3: order of checks and derivation, binding

- **`POST /sharing-links`:**
  1. `require_user`
  2. owner of the active company
  3. owner of `company_id`, through the port (403, the same body for "no such company")
  4. self (422)
  5. `company_link_exists` (409)

  So the 409 is reachable only by an owner of both.
- **Link and offer routes with `{id}`:** a link where the active company is not a side, or a removed one, gives **404** (no enumeration). That comes before the permission check: the owner check happens first, so a non-owner gets 403 for any id, and an owner gets 404 for a foreign one.
- **`POST /sharing-links/{id}/offers`:**
  - `offered_to_company_id` is **derived from the link** (its other side) and never read from the body. The body is `{ account_id }` with `additionalProperties: false`.
  - The account must be the active company's and not removed, otherwise 404.
- **`POST /intercompany-payments`** *(order replaced by Delta 10)*: permission 403 → title 404 → title kind/origin 422 → account resolution 404/422 → shared owner 422 → version 409 → amounts/installment 422 → **opening date 422 last**, before any write.

### D1.6 L-4: more indirect paths, each refused with nothing changed and a test

| Path | Answer |
|---|---|
| `PATCH /titles/{id}` changing the **category** of an inter-company title | 422 `title_category_fixed`, "A categoria do acerto entre companhias não muda." The system category is locked like the total |
| ADR 0024 credit compensation onto an inter-company title | refused explicitly with 422 `invalid` on `title_id`, "Esta conta não aceita compensação com crédito.", not only by the "sale receivable" rule |
| ADR 0003 barter offset that would pick an inter-company title | excluded explicitly by origin in `Offset::plan`'s candidates. Today it is excluded only by accident (`partner_id` NULL) |
| `POST /accounts/{id}/transfer` with an offered account of A as `{id}` or `to_account_id` | 404, as today (single-company lookup). It gets a router test |
| Assistant reversal after the offer was withdrawn or the link removed | the gate resolves A through the **payment row** (`find_intercompany_payment_account_company`), whatever the offer's or link's state, so "full on both" always applies to `_remove` |
| Confirmation binding (ADR 0004) | the confirmed item binds `{ method, path, body }`, and the body carries `account_id`, title, installment and amounts. A is a function of `account_id` (an account has one company). At the write the gate resolves A again and requires `full` + membership on A again, and the usecase re-checks the offer, the link and the shared owner. A replay after the offer changed gets 422, and after consent on A was removed it gets 403 |

### D1.7 Info items

- **I-1:** the B title's description goes to A (label and export) and stays after B's purge. This is per AC-11. The screen hint "visível para a outra companhia" on that field goes to the Designer, and the PO/DPO are informed.
- **I-2:** A's audit renders a non-member actor by **name only** (no e-mail, no phone), from `party.users`. This is the Architect's condition 1, made precise.
- **I-3:** `created_by`/`deleted_by` (user ids) stay on the payment row after a purge. Retention follows the audit rule. The DBA confirms it in the purge plan.
- **I-4, I-5:** no change. There is no amount cap and no notification; that is a product option.

### D1.8 Spec 83877318 alignment

- **AC-3, AC-10, AC-12:** they name `shared_account:use`, as designed.
- **AC-10** is variant (a) of D1.3 until the user answers.
- **AC-28** = `intercompany_payment_side_purged` (Decision 3).
- **AC-29:** the links and offers are seen by owners only, and the offered accounts by owners and holders of `shared_account:use` (Decision 1's table).
- The ADR's Q-2/Q-4/Q-5 defaults are the PO's.
- No contract change beyond D1.1 to D1.6.

### D1.9 Conditions to build (updated)

- **S1-A:**
  - L-3;
  - the `shared_account:use` catalog entry and the owner-only grant (D1.2);
  - the `OwnerDirectory` port with `is_owner` and `share_an_owner`.
- **S1-B:**
  - D1.1, D1.4 and D1.6, plus QA Security's tests 1 to 12;
  - variant (a) or (b) per the user's answer to Q-3;
  - OQ-3 chosen by the user, with the residual risk as Vigia states it. Under the default, the conditions are D1.1, D1.2, D1.3 (b) and Decision 2's four.
  - **If the user keeps (a), the Architect's and Vigia's opinion on the OQ-3 default no longer holds as given.** Then the stricter OQ-3 option (membership of A with the permission there) should be chosen instead.
- **S4/S5:** QA Security's tests 13 to 15.

## Delta 2 (2026-11-11): the user's decisions U-1 to U-6, and the final contract

**Source:** `docs/delivery/decisions.md`, 2026-11-11 ~17:10 (#78 second round). The PO's spec is `build/po-shared-accounts` @ `919abea0` (AC-30 to AC-34). **This delta is binding** and overrides Decisions 1 to 9 and Delta 1 where they differ.

### D2.1 Decisions applied

| User | Decision | In this ADR |
|---|---|---|
| **U-6 (b)** | an **owner of the account's company (A)** may also reverse the whole payment, and the expense is open again in B | **D1.3 variant (b) is the contract**, detailed in D2.2. Variant (a) is withdrawn |
| **U-3 (a)** | `shared_account:use` only in the paying company B; no membership in A | **the OQ-3 default is final**, with its conditions: Decision 2's four, plus D1.1 (live shared owner), D1.2 (owner-only grant) and U-6 (b). Decision 2's "stricter alternative" is not built |
| **U-1 (a)** | payments only | Q-1 is closed: `intercompany_payable_only` stays, and nothing receives into A's account |
| **U-2 (a)** | cards count in "Caixa" | Q-S2-1 is closed: **no filter**, receiving capacity sums every account not removed, cards included |
| **U-4 (a)** | inter-company titles show only the company name | Q-2 is closed: `partner_id` NULL and `counterpart_company_name`, as designed |
| U-5 | open (how the companies settle the debt later) | the default stays: each company settles its own inter-company title with ordinary settlements. S7 only if the user asks. **Nothing in S1 depends on it** |
| PO defaults | Q-4 (no reversal after a purge, AC-28), Q-5 (names as snapshots at creation, AC-11) | as designed |

### D2.2 The reversal, final (AC-10, AC-30)

`DELETE /intercompany-payments/{id}` (`finance_intercompany_payment_remove`) is **one route, answered by the active company's side**.

| Active company | Who | Checks, in order | Effect |
|---|---|---|---|
| **B** (the expense's company) | `settlement:delete` **and** `shared_account:use` (an owner passes) | 1. 403 permission; 2. 404 not a payment of B, or already reversed; 3. 422 `intercompany_payment_side_purged` (A purged, AC-28); 4. 422 `account_not_offered` when A and B no longer share an owner (AC-31, D1.1); 5. 422 `intercompany_title_has_settlements` | **one commit:** B's settlement removed (B's installment open again), A's transaction removed, both inter-company titles removed, payment row `deleted_at`/`deleted_by` |
| **A** (the account's company) | an **owner** of A only. No permission grants it, so a member of A, even with `settlement:delete`/`shared_account:use`, gets 403 | 1. `require_user` + `require_owner` (403); 2. 404 not a payment of A, or already reversed; 3. 422 `intercompany_payment_side_purged` (B purged); 4. 422 `intercompany_title_has_settlements`. **No shared-owner check on A's side** | the same commit |

- Allowed after the offer was withdrawn or the link removed: undoing a past use is not a new use.
- **Audit:** `finance.intercompany_payment.remove` in **both** companies (Decision 7). Each copy carries its own ids, the actor, and `side` (`expense`/`account`), so B sees "estornado pela {A}" (the label is the Designer's).
- **Why A's side skips the shared-owner check.** U-6 exists so that A can remove wrong or abusive entries from its own books. The case that most needs it is when the shared ownership has ended (M-1's scenario), and there the check would block A exactly then. A acts only on its own books and on a payment that already names it, so nothing crosses that was not already there.
  - **Alignment for the PO:** AC-31 lists "the reversal of AC-10 and AC-30". The contract applies it to **AC-10 (B's side) only**. Please change AC-31 to "register and B's reversal".
- **Locks:** as in Decision 3: the payment row `FOR UPDATE`, then the titles by id. The two sides cannot both reverse: the second one finds the row reversed and gets 404.
- **Assistant (S5):** `_remove` from either side needs `full` + live membership on **both** companies. The gate resolves the **other** company from the payment row with `finance::find_intercompany_payment_other_company(pool, active_company, payment_id) -> Option<Uuid>`, which replaces Decision 9's `find_intercompany_payment_account_company`. It does not depend on the offer's or link's state (D1.6). The enricher on A's side names both companies and adds "A conta a pagar volta a ficar em aberto na {B}".
- **Tests (S1-B):**
  - B reverses: 204, and everything is removed;
  - an A owner reverses: 204, the same, and B's installment is open again;
  - an A member who is not an owner: 403 (even holding `settlement:delete`/`shared_account:use`);
  - A reverses after the shared ownership ended: 204;
  - B reverses after it ended: 422 `account_not_offered`;
  - either side with a settled inter-company title: 422;
  - either side after the other was purged: 422 `intercompany_payment_side_purged`;
  - concurrent B and A reversals: one 204, one 404;
  - the audit copies in both companies.

### D2.3 The opening-date refusal (AC-34 alignment)

- **The contract keeps D1.4:** 422 `invalid` on `settled_on`, "A data é anterior à abertura desta conta.", with **no date**.
- The PO's proposed AC-34 answers `account_not_offered` instead. Both hide the date. **Any** date-dependent refusal lets B learn by trying dates that A's account opened after some day: that is inherent, of low value, and accepted (Info).
- `invalid` on the field tells the member what to change. `account_not_offered` would tell them, wrongly, that the account is gone.
- **Alignment for the PO:** AC-34's example should be "a date before the opening answers 422 `invalid` on the date, without the opening date". Its second half, 403 before any state check, is the contract (D1.5).

### D2.4 AC-33: closed as written in D1.6

- category fixed: `title_category_fixed`;
- credit and barter exclude inter-company titles explicitly;
- a transfer with an offered account: 404;
- the assistant's reversal through its own previewed operation, with A or B resolved from the payment row.

### D2.5 The final contract that each slice builds against

**Revision: this commit on `build/arch-shared-accounts`** (the hash is in the Architect's report, `inbox/reports/prancheta-shared-accounts.md`, "Delta 2").
- `docs/adr/0025-shared-company-accounts.md`: Decisions 1 to 9 as amended by Delta 1 and this Delta 2;
- `docs/adr/0025-shared-company-accounts.openapi.yaml` at the same commit.

| Slice | Builds against | Still needed before it starts |
|---|---|---|
| **S2** (card) | section "S2 first"; Q-S2-1 = no filter (D2.1) | nothing (DBA ack of the CHECK) |
| **S1-A** (links, offers, permission, grant rule, ports) | Decision 1 + D1.1 (`share_an_owner`), D1.2, D1.5 | the DBA's review of `sharing_links` and `account_offers` |
| **S1-B** (payment, reversal both sides, refusals) | Decision 3 + D1.1, D1.4, D1.6, D2.2, D2.3 | the DBA's review of `intercompany_payments` and the settlement/transaction/title CHECK changes and lock order; S1-A's tables merged |
| **Frontend on MSW** | the YAML's examples. Screens: links/offers (owner only, AC-29), the picker's second group (owner or `shared_account:use`), the payment, and the reversal **on B's settlement and on A's statement line (owner of A only)** | the Designer's screens |
| S3, S4, S5 | Decisions 5, 6, 9 + D2.2's assistant rule | S1-B |

**Change control:** any later change to these routes, bodies, codes or messages is a numbered delta of this ADR, sent to the owners through the Maestro.

## Delta 3 (2026-11-11): the Database Architect's review (Alicerce), the DDL corrected

**Source:** `inbox/reports/alicerce-shared-accounts.md` (review of `0a32f604`):
- S2: ACK, with 2 optional items.
- S1: GO WITH CORRECTIONS T1 to T12, a corrected lock order (3.1), a purge plan (4) and deploy notes (5).

It **replaces the "Migration" section's DDL sketch** and Decision 3's lock-order line. It is split so that **S1-A's tables are final first (Delta 3a)**; S1-B's part is Delta 3b.

**Agreement:** I accept T1 to T7 and T9 to T12, the "no cross-company FK on side columns" decision, the lock order of 3.1, the purge plan of 4 (with the sweep) and the deploy notes. **There is one disagreement on T8's exact form**, a precision, not the intent, and one question; both are below, asked, not decided alone.

### Delta 3a: S1-A's tables, FINAL (links, offers, the accounts unique)

S1-A's migration is timestamped after S2's `20261111170000` and after the credit branch's last migration. The DBA assigns the name. It starts with `SET LOCAL lock_timeout = '5s'`.

```sql
-- T1: target of the offers' composite FK (trivially true: id is the PK)
ALTER TABLE finance.accounts ADD CONSTRAINT accounts_id_company_key UNIQUE (id, company_id);

CREATE TABLE finance.sharing_links (
  id              UUID PRIMARY KEY,
  low_company_id  UUID NOT NULL,           -- the pair in uuid order, so (A,B) = (B,A)
  high_company_id UUID NOT NULL,
  created_by      UUID NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  removed_at      TIMESTAMPTZ,
  removed_by      UUID,
  CONSTRAINT sharing_links_pair    CHECK (low_company_id < high_company_id),
  CONSTRAINT sharing_links_removed CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);
CREATE UNIQUE INDEX sharing_links_live_uq ON finance.sharing_links (low_company_id, high_company_id) WHERE removed_at IS NULL;
CREATE INDEX sharing_links_high_idx ON finance.sharing_links (high_company_id) WHERE removed_at IS NULL;   -- T5

CREATE TABLE finance.account_offers (
  id                    UUID PRIMARY KEY,
  link_id               UUID NOT NULL REFERENCES finance.sharing_links (id) ON DELETE CASCADE,
  account_id            UUID NOT NULL,
  account_company_id    UUID NOT NULL,
  offered_to_company_id UUID NOT NULL,
  created_by            UUID NOT NULL,
  created_at            TIMESTAMPTZ NOT NULL,
  withdrawn_at          TIMESTAMPTZ,
  withdrawn_by          UUID,
  CONSTRAINT account_offers_account   FOREIGN KEY (account_id, account_company_id)
                                       REFERENCES finance.accounts (id, company_id),      -- T1 (same company, in the DB)
  CONSTRAINT account_offers_other     CHECK (account_company_id <> offered_to_company_id),
  CONSTRAINT account_offers_withdrawn CHECK ((withdrawn_at IS NULL) = (withdrawn_by IS NULL))   -- T3
);
CREATE UNIQUE INDEX account_offers_live_uq ON finance.account_offers (account_id, offered_to_company_id) WHERE withdrawn_at IS NULL;
CREATE INDEX account_offers_to_idx    ON finance.account_offers (offered_to_company_id) WHERE withdrawn_at IS NULL;
CREATE INDEX account_offers_link_idx  ON finance.account_offers (link_id);                          -- T2
CREATE INDEX account_offers_ever_idx  ON finance.account_offers (account_id, offered_to_company_id); -- T4: 404 (never) vs 422 (withdrawn), kept by D2.3/AC-6
```

- **`account_offers_account` (T1):** a plain FK, with no `ON DELETE` action. An account with offers is never deleted except by the company purge, which deletes the offers first (Delta 3b, purge step 3). The account `purge` usecase refuses an account with transactions, and today an offered account without transactions could be purged by an owner of A. **Rule for S1-A:** the account purge also deletes its offers (withdrawn ones included) in the same commit, before the account. Otherwise the FK refuses it with a 409. **Question to the DBA (Q-D1):** do you prefer `ON DELETE CASCADE` on this FK instead? It only fires inside A's own account purge, which is single-company, so it is not the cross-company case of the "no FK" decision.
- **T6, the target company is enforced in the repository**, with no trigger. The offer insert is **one statement**:
  ```sql
  INSERT INTO finance.account_offers (id, link_id, account_id, account_company_id, offered_to_company_id, created_by, created_at)
  SELECT $id, l.id, $account_id, $active,
         CASE WHEN l.low_company_id = $active THEN l.high_company_id ELSE l.low_company_id END,
         $user, $now
  FROM finance.sharing_links l
  WHERE l.id = $link_id AND l.removed_at IS NULL AND $active IN (l.low_company_id, l.high_company_id)
  ```
  - Zero rows gives 404.
  - The target is computed in SQL from the link, never bound from input (D1.5). This is stricter than the DBA's version, which binds `$to` and checks it.
  - The account is checked by the composite FK, and its "not removed" by the usecase under the account row `FOR SHARE`.
  - A unique violation on `account_offers_live_uq` gives 409 `account_already_offered`, and one on `sharing_links_live_uq` gives 409 `company_link_exists` (race-safe).
- **Isolation in the repository (DBA 2.3):**
  - links are always read with `(low = $c OR high = $c)`, and a foreign link gives 404;
  - offers are read by `account_company_id = $c` (the owner) or `offered_to_company_id = $c` (the target), never by `account_id` alone.
- **The S1-A downs** refuse while any link or offer row exists. The `accounts_id_company_key` down drops it only after the offers table is gone.
- **S2:** ACK. Torno's migration (`wt/be-78-s2-card`, `20261111170000`) merges as is. The DBA's two optional items, the `DO` guard and a `pg_get_constraintdef` test including a soft-removed card in the down test, are recommended to Torno. **Deploy:** forward-fix only after the first card exists (an old binary cannot decode `card`). That goes in the release note.

### Delta 3b: S1-B's DDL, lock order, purge, deploy

**`finance.intercompany_payments` (T7 to T10, plus the "no FK" decision):**

```sql
CREATE TABLE finance.intercompany_payments (
  id                   UUID PRIMARY KEY,
  link_id              UUID,              -- NULL once either side is purged
  -- expense side (B)
  expense_company_id   UUID,
  settlement_id        UUID,
  payable_title_id     UUID,
  -- account side (A)
  account_company_id   UUID,
  account_id           UUID,
  transaction_id       UUID,
  receivable_title_id  UUID,
  expense_company_name TEXT NOT NULL,
  account_company_name TEXT NOT NULL,
  account_name         TEXT NOT NULL,
  description          TEXT NOT NULL,     -- the B title's description, shown to A (AC-11; D1.7 I-1)
  net_amount           BIGINT NOT NULL CHECK (net_amount > 0),   -- T7: net only; B's breakdown is on B's settlement
  settled_on           DATE NOT NULL,
  created_by           UUID NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL,
  deleted_at           TIMESTAMPTZ,
  deleted_by           UUID,
  CONSTRAINT intercompany_payments_expense_side CHECK (
    (expense_company_id IS NULL) = (settlement_id IS NULL)
    AND (expense_company_id IS NULL) = (payable_title_id IS NULL)),                 -- T8, see the disagreement below
  CONSTRAINT intercompany_payments_account_side CHECK (
    (account_company_id IS NULL) = (account_id IS NULL)
    AND (account_company_id IS NULL) = (transaction_id IS NULL)
    AND (account_company_id IS NULL) = (receivable_title_id IS NULL)),
  CONSTRAINT intercompany_payments_one_side CHECK (expense_company_id IS NOT NULL OR account_company_id IS NOT NULL),
  CONSTRAINT intercompany_payments_link CHECK (link_id IS NULL OR (expense_company_id IS NOT NULL AND account_company_id IS NOT NULL)),
  CONSTRAINT intercompany_payments_other CHECK (expense_company_id IS DISTINCT FROM account_company_id),
  CONSTRAINT intercompany_payments_deleted CHECK ((deleted_at IS NULL) = (deleted_by IS NULL))
);
CREATE UNIQUE INDEX intercompany_payments_settlement_uq  ON finance.intercompany_payments (settlement_id)       WHERE settlement_id IS NOT NULL;        -- T9
CREATE UNIQUE INDEX intercompany_payments_transaction_uq ON finance.intercompany_payments (transaction_id)      WHERE transaction_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_payable_uq     ON finance.intercompany_payments (payable_title_id)    WHERE payable_title_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_receivable_uq  ON finance.intercompany_payments (receivable_title_id) WHERE receivable_title_id IS NOT NULL;
CREATE INDEX intercompany_payments_expense_list ON finance.intercompany_payments (expense_company_id, settled_on DESC, id) WHERE expense_company_id IS NOT NULL;  -- T10
CREATE INDEX intercompany_payments_account_list ON finance.intercompany_payments (account_company_id, settled_on DESC, id) WHERE account_company_id IS NOT NULL;
```

- **Disagreement on T8, a precision (asked as Q-D2, not decided alone).**
  - The review's form `(expense_company_id IS NULL) = (settlement_id IS NULL AND payable_title_id IS NULL)` accepts a **half side**: company set, `settlement_id` set, `payable_title_id` NULL. When the company is not NULL, it requires only that **not both** ids are NULL.
  - The purpose of T8 is "a purge cannot leave a half side", so I wrote it as **pairwise equalities**: each id is NULL exactly when its company is NULL.
  - `link_id` gets its own CHECK: it is not NULL only while both sides exist.
  - **Q-D2:** do you agree with the pairwise form? I expect yes, since it is the intent you state.
- **The "no FK across companies on side columns" decision is accepted** (the purge-deadlock reason). No FK to `party`.
- **T7, the wire consequence:** `net_amount` only. **A's view in the YAML drops `amount`/`interest`/`discount`**; they are answered only on B's side, read from B's settlement. Changed in the YAML in this commit.
- **`description`:** added to the sketch. The A-side label needs it after B is purged, when B's title is gone. It is the snapshot of AC-11, and the PO/DPO know (I-1).

**`settlements` (T11 and the combined CHECK):**
- `ADD COLUMN intercompany_payment_id UUID`;
- the FK `ADD CONSTRAINT settlements_intercompany_payment_fkey FOREIGN KEY (intercompany_payment_id) REFERENCES finance.intercompany_payments (id) NOT VALID` (never inline `REFERENCES`);
- a partial index `WHERE intercompany_payment_id IS NOT NULL`;
- `settlements_kind_check` gets **the combined four-kind text of the DBA's 2.2** (`payment`, `offset`, `credit`, `intercompany`; interest and discount allowed on `intercompany`), which **supersedes Decision 3's "widen the CHECK"**. Whoever merges second (ADR 0024's credit or S1-B) copies the final text, and its down restores the other's version. A `pg_get_constraintdef` test covers it.

**The other CHECKs:**
- `transactions_origin_check` += `intercompany` (on top of the credit branch's values);
- `titles_origin_check` += `intercompany_receivable`, `intercompany_payable`;
- `titles_partner_check` is widened as in the DBA's 2.2;
- `categories_system_key_check` += the two keys.

**Migration shape (the DBA's N2/N3 pattern):**
- **Migration B-catalog:**
  - the table, the column, the FK `NOT VALID`;
  - each widened CHECK: rename the old, add the new `NOT VALID`, drop the old;
  - a `DO` guard per replaced constraint.
- **Migration B-validate:**
  - the settlements partial index first;
  - then `VALIDATE` on `titles`/`transactions`/`settlements`.
- Order: S1-A < B-catalog < B-validate, all after S2 and after the credit branch. The names are the DBA's.
- Each down refuses while a new value is used (checked under `LOCK TABLE`).
- No backfill.

**T12, system categories in A's company:**
- `ensure_categories`/`system_category` gain a variant taking an explicit company id, used for A's `intercompany_receivable` category from B's request.
- It is written in `commit()`'s categories step with `INSERT ... ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL DO NOTHING`, then the id is read back.

**Code risk (DBA 2.2), for the S1-B developer:** a **receivable with `partner_id` NULL** is new. Check the receivable list, the `Title` invariants and every partner-name lookup or `JOIN` for receivables. A test lists the A receivable.

**Lock order, corrected (replaces Decision 3's line; DBA 3.1).**

| Write | Order |
|---|---|
| Payment register | link `FOR SHARE` → offer `FOR SHARE` (a prefix at the top of `commit()`, before categories) → **the existing order**: categories (A's system category upsert) → B's title by version → settlement insert → transaction insert (A's account `FOR SHARE`) → payment row insert, **last** |
| Reversal (either side) | payment row `SELECT ... FOR UPDATE` **first**, then `deleted_at IS NULL` checked **on the locked row** (otherwise 404) → the three titles in **global id order** (across companies), `has_settlements` checked **after** locking them → settlement/transaction soft deletes → `UPDATE intercompany_payments SET deleted_at ... WHERE id = $1 AND deleted_at IS NULL` with `expect_one` |
| Link removal / offer withdrawal | link `FOR UPDATE`/`FOR SHARE` → offers `FOR UPDATE` |
| Account removal in A | the account `FOR UPDATE` **only** |

**Binding invariant:** nothing may take an offer lock after an account lock. No "withdraw offers on account removal" inside the account's commit. The S1-A account-purge rule above deletes offers **before** it touches the account, in that order.
- A removed account between the usecase's check and the commit is caught by `write_transaction`'s `FOR SHARE` re-check, as a 409 `conflict`. That is acceptable: the next try gets 422 `account_not_offered`.

**Purge (replaces Decision 6's purge bullet; DBA 4).** Added to `PURGE_ORDER`, in this order:
1. **First:** `SELECT id FROM finance.intercompany_payments WHERE expense_company_id = $1 OR account_company_id = $1 ORDER BY id FOR UPDATE`.
2. **Null that side's group** (T8) plus `link_id`, with one `UPDATE` per side, then `DELETE ... WHERE expense_company_id IS NULL AND account_company_id IS NULL`.
3. **Offers, then links** (both the account side and the offered-to side), before `DELETE FROM finance.accounts`.
4. The other company's rows are never deleted.
5. **Last:** the same nulling `UPDATE` again, as a sweep for a payment committed during the purge (the DBA's residual race).
- `created_by`/`deleted_by` stay until the row is deleted (I-3, confirmed).
- `count()` gains three new fields, appended.
- The purge export includes the company's side of the three tables.
- Tests: A then B, B then A, both concurrently.

**Deploy (DBA 5):**
- Migrate first, then the binary.
- **Forward-fix only after the first card, the first `intercompany` settlement, transaction or title.** An old binary cannot decode them, and the downs refuse too. This goes in the release note.
- **Migration B-validate outside busy hours.** Whether the runner supports `CREATE INDEX CONCURRENTLY` for the settlements index is checked by the S1-B developer with SRE. Otherwise accept the short write wait.
- **Feature flag on the new routes:** the Maestro's choice. The Architect's view is that it is **not needed**. The routes are inert until a link and an offer exist, and links can only be created by an owner of both. So "do not create links" is the rollback window.
- Production migrations go to DevOps/SRE. Table sizes and the Postgres version come from SRE (open item 7).

**Questions to the DBA (through the Maestro; nothing blocks S1-A except Q-D1's answer, and its default is safe):**
- **Q-D1:** `account_offers_account`: a plain FK plus the account purge deleting offers first (the default), or `ON DELETE CASCADE`?
- **Q-D2:** T8 in the pairwise form above, plus the `link_id` CHECK?

## Delta 4 (2026-11-11): the DBA's answers to Delta 3, so 3b is final for S1-B

**Source:** `inbox/reports/alicerce-shared-accounts.md`, Addendum 2 (review of `88d51881`). With this delta, **Delta 3a and 3b are final**. Where they differ, this delta overrides them. Agreed in full; no disagreement is left.

### D4.1 Answers to Delta 3's questions

- **Q-D1: a plain FK** for `account_offers_account`, no `ON DELETE CASCADE`. A cascade from the account would lock offers after the account, which breaks the binding invariant, and it would erase the offers' history silently. **Account purge rule (S1-A):**
  - the account's offers, withdrawn ones included, are deleted at the **top of `commit()`**, in the link/offer prefix, before any account write;
  - the order is offer `X`, then account `X`, the same order as the payment;
  - test: purging an offered account succeeds and leaves no offer; without the offer delete the FK refuses it.
- **Q-D2: the pairwise CHECKs** of Delta 3b and `intercompany_payments_link` are agreed. One `UPDATE` that nulls a side and `link_id` together is valid, because constraints are checked at the end of the statement.

### D4.2 S1-A, repository code (no DDL change; already sent to Forja)

- **Offer insert locks the link.** The `INSERT ... SELECT` of Delta 3a ends with **`FOR SHARE OF l`**. A link removal that commits at the same moment then waits and withdraws the new offer, so no live offer is left on a removed link. The order stays link, then account.
- **Error mapping.** SQLSTATE 23503 on `account_offers_account` (the account is not the active company's) gives **404**. Unique violations give 409, as in Delta 3a.
- **Migration names (assigned by the DBA):**
  - `20261111180000_add_sharing_links_and_offers` (S1-A);
  - `20261111190000_add_intercompany_payments_catalog` and `20261111200000_validate_intercompany_checks` (S1-B).

  Rename upward only, never reuse a number already applied anywhere.

### D4.3 S1-B, the purge, final (replaces Delta 3b's purge list)

The order within the company purge's one transaction (`PURGE_ORDER`), with `$1` = the purged company:

1. **At the top, the lock only:**
   ```sql
   SELECT id FROM finance.intercompany_payments
    WHERE expense_company_id = $1 OR account_company_id = $1 ORDER BY id FOR UPDATE;
   ```
2. The existing statements run unchanged, among them `DELETE FROM finance.settlements`, transactions and titles. B's settlements reference the payment row through `settlements_intercompany_payment_fkey`, so **the payment rows are touched only after the settlements are gone (correction E)**.
3. **Right after those deletes, first delete, then null (correction D)**, because nulling the second side would break `intercompany_payments_one_side`:
   ```sql
   -- 3a: rows whose other side is already gone are deleted
   DELETE FROM finance.intercompany_payments
    WHERE (account_company_id = $1 AND expense_company_id IS NULL)
       OR (expense_company_id = $1 AND account_company_id IS NULL);
   -- 3b: the remaining rows lose this company's side and link_id
   UPDATE finance.intercompany_payments
      SET account_company_id = NULL, account_id = NULL, transaction_id = NULL, receivable_title_id = NULL, link_id = NULL
    WHERE account_company_id = $1;
   UPDATE finance.intercompany_payments
      SET expense_company_id = NULL, settlement_id = NULL, payable_title_id = NULL, link_id = NULL
    WHERE expense_company_id = $1;
   ```
4. **Links, with the offers through the cascade (correction E, step 3; the same link → offer order as everyone else)**, before `DELETE FROM finance.accounts`:
   ```sql
   SELECT id FROM finance.sharing_links WHERE low_company_id = $1 OR high_company_id = $1 ORDER BY id FOR UPDATE;
   DELETE FROM finance.sharing_links WHERE low_company_id = $1 OR high_company_id = $1;   -- offers go by ON DELETE CASCADE on link_id
   ```
   Every offer of the company, on the account side or the offered-to side, belongs to one of these links, so none is left for the accounts FK. Delta 3b's "offers, then links" is **withdrawn**: it reversed the global order.
5. `DELETE FROM finance.accounts` and the rest, as today.
6. **Last, the sweep:** statements 3a and 3b again, for a payment committed during the purge.

- **Concurrent purges of A and B:** both lock the row in step 1, in id order. The second waits, then re-evaluates its 3a `DELETE` against the committed row and deletes it. Each row is deleted exactly once, in either order.
- **Tests (QA Backend):**
  - A then B, and B then A;
  - both at once;
  - three companies at once (the link locks);
  - the first purged side holding a **reversed** (soft-deleted) payment;
  - an offered account's own purge (D4.1).
- `count()`'s appended fields and the purge export are unchanged from Delta 3b.

### D4.4 Migration B-validate, explicit

`20261111200000_validate_intercompany_checks` runs, in this order:
1. the settlements partial index;
2. `VALIDATE CONSTRAINT` on each widened CHECK of `titles`, `transactions` and `settlements` (the combined `settlements_kind_check` included);
3. **`VALIDATE CONSTRAINT settlements_intercompany_payment_fkey`**, named explicitly.

### D4.5 T12, the A-side system category (replaces Delta 3b's T12 paragraph)

The category id is needed **before** `commit()`, because B's usecase builds A's receivable with it, so the upsert cannot run inside the payment's commit. The existing `ensure_categories` pattern is used instead:
- a **separate small commit before the payment's**, taking the explicit company id (A), with `INSERT ... ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL DO NOTHING`, then a re-read of the committed row;
- a concurrent first payment into A waits on the unique index and reads the same id;
- if the payment later fails, the category stays. That is harmless: a system category, created lazily, as today.
- It is audited as `finance.category.register_system` in A, as today.

### D4.6 Deploy

The DBA agrees: migrate first, forward-fix after the first use, and **no feature flag needed** (the routes are inert until an owner of both creates a link). B-validate runs outside busy hours.

**Added by Delta 8.1 (DBA C3), for `20261111210000_count_intercompany_receipts`:**
- **Lock.** The four `CREATE OR REPLACE VIEW` take ACCESS EXCLUSIVE on the views only, for milliseconds. A `CREATE INDEX`, if the measurement ships one (8.1-C1), holds **SHARE on `finance.settlements`** for the whole build: payments and reversals wait, reads go on. `DROP INDEX settlements_active_payment_idx` is last; it takes a short ACCESS EXCLUSIVE and fails on `lock_timeout = '5s'` instead of stalling (rerun).
- **Row count, before the release (DevOps).** Run `SELECT count(*) FROM finance.settlements` on the target. At about **2 million rows or more**, and only if an index ships, the index goes into its own `-- no-transaction` migration with `CREATE INDEX CONCURRENTLY`. An INVALID leftover is dropped and retried. Below that, the single migration ships as is.
- **Merge gate (8.1-C5):** the release containing #78 and #71 train B passes the cross-ADR `settlements_kind_check` gate.

### D4.7 Contract revision

**S1-B builds against this commit.** S1-A's DDL is unchanged from Delta 3a; its code points are in D4.1 and D4.2. The routes, bodies and codes are unchanged from `88d51881`, and the YAML is unchanged.

## Delta 5 (2026-11-11): wording, "companhia" in every user-facing text (texts only)

**Source:** the PO's decision, spec `build/po-shared-accounts` @ `af538811`, and the Designer's "Message asked" table (`intercompany-payment.md` §6, `build/design-shared-accounts` @ `a8621d82`), accepted as is. **There is no contract change:** routes, bodies, error codes and statuses are the same as at `b78aab2d`.

- Every pt-BR text of #78 in this ADR and in the YAML now says **"companhia"/"companhias"**, never "empresa". That covers:
  - the error messages;
  - the permission label "Usar conta de outra companhia";
  - the system categories "Acerto entre companhias (a receber)" / "Acerto entre companhias (a pagar)";
  - the assistant's operation labels and refusal messages;
  - the export labels ("Conta de outra companhia", "Companhia: {nome}");
  - the screen hint.

  The edits are in place, in the sections above.
- **`transaction_from_intercompany_payment`** gets the Designer's text, "Este lançamento é de um pagamento para outra companhia: estorne pelo pagamento.". The old text pointed only to the paying company, which is no longer true under U-6 (b).
- **One exception, kept on purpose:** the assistant preview's first line "Empresa: {nome}" (Decision 9) is ADR 0005's generic header for every preview of every feature, not a #78 text. Changing it is a cross-feature wording decision for the PO and the MCP owner (Cinzel), outside this delta.
- English identifiers and prose ("company", `expense_company_id`, …) are unchanged.

## Delta 6 (2026-11-11): S1-A gate questions (CR L2, QA Sec I-3)

Contract shape unchanged. One read rule and two classification lines change. Both are S1-A code.

**6a. `offered_to_us` when `shared_owner` is false (CR L2): hide the names.**
- `GET /sharing-links` answers `offered_to_us: []` for a link whose companies no longer share an owner. `shared_owner: false`, `other_company.name` and `offered_by_us` (the caller's own accounts) stay.
- **Why:** Q4 says no route answers another company's data. The names of A's accounts reach B only as part of an offer, and an offer is only valid while a shared owner exists (Decision 9's live check). `GET /offered-accounts` already leaves the pair out in that state. Without this rule, the owner of B, who may now be nobody of A's, would keep reading A's account names after ownership changed. `shared_owner: false` is enough to explain why the link is unusable. B's owner can still remove the link. A's owner still sees and withdraws the offers in A's own answer (`offered_by_us`).
- The offers rows are kept: they become usable again if a shared owner comes back, as before.
- **Test:** a link with an offer from A, then `share_an_owner = false`: B's `GET /sharing-links` shows `shared_owner: false` and `offered_to_us: []`, and A's answer still lists the offer in `offered_by_us`.

**6b. Assistant class of the two lists (QA Sec I-3): `full_read`, not `read`.**
- `finance_sharing_link_list` requires the owner. `finance_offered_account_list` requires the owner or `shared_account:use`.
- A `read`/`partners_titles` row is never the owner (ADR 0005 Decision 2 item 7), and its scope permissions do not include `shared_account:use`. So both lists already answer 403 on such a row. `full_read` (ADR 0004: GET, `full` only) states that at the class gate, fails closed earlier, and matches the other owner-only reads (`app_permission_list`, the audit and integration-key lists).
- **Behaviour is unchanged.** The change is two lines in `backend/assistant-operations.txt` plus the classification test.
- **Consent (ADR 0005):** on a `full` row for B, the answers carry only B's view. That view holds A's company name and the names of the accounts A's owner offered to B while a shared owner exists (6a). It never holds A's balance, kind, bank data or rows. This is the same data B's owner sees in the app, by A's deliberate offer (Decision 4), so it is not a read "of A" under ADR 0005. Using an account still needs `full` on both (Decision 9's deny rule). Account names are text written by A's owner. They reach the model as data, under ADR 0005's tool rules: no write is built from record content, and the payment is B's own preview and confirmation.


## Delta 7 (2026-11-12): S1-C contract check, schema `required` lists, the grant paths (texts and schema only)

**Source:** S1-C's report (gap 5) and the Designer's Q3 on the permission field. **No behavior change:** routes, bodies, codes and statuses are those of `01a796ae`. Every item below states what S1-A (`618f155a`, in `build/int-78` @ `1aa5cf2c`) and S1-B (`build/be-78-s1b-payment` @ `2be545ff` plus its working tree on 2026-11-12) already serialize.

**7a. `required` lists (YAML).** Nullable fields are always present, as `null`, never absent.
- `SharingLink`: `shared_owner` is required; each item of `offered_by_us` / `offered_to_us` requires `account_id` and `account_name`. S1-A's `SharingLinkData` / `LinkAccountData` have no optional or skipped field.
- `IntercompanyPayment`: every property is required. `amount`, `interest`, `discount`, `expense` and `account` stay nullable. `expense` requires its four ids; `account` requires its three.
- `SettlementDataDelta.intercompany` requires `payment_id`, `account_name` and `company_name`. `TransactionDataDelta.intercompany` requires `payment_id` and `company_name`.
- `TitleDataDelta.counterpart_company_name` is required on every title, list and get. It is `null` outside the two inter-company origins.

**7b. `GET /titles` origin filter.** The existing `origin` / `origin_id` filter accepts `intercompany_payable` (in B) and `intercompany_receivable` (in A). `origin_id` is the payment id. So "Ver o acerto" is `?origin=intercompany_payable&origin_id={payment.id}` in B, and "Ver a conta a receber" is `?origin=intercompany_receivable&origin_id={payment.id}` in A. The filter is generic (`TitleOrigin` parse): S1-B adds no code for it.

**7c. Who can set a member's permissions (D1.2 wording corrected).**
- There are exactly two backend write paths: `party_member_register` (`POST /members`, which adds an existing user by contact) and `party_member_update` (`PATCH /members/{id}`). Both call `ensure_can_grant`. Register checks every permission it grants. Update checks only the permissions it adds, so a non-owner may still remove one.
- **The product has no invitation.** No route, use case or table exists for one. The only `invite` string in the backend is an audit-export test fixture. D1.2's "and invitation" named nothing real and is corrected in place.
- A founder's company creation writes the owner with no explicit permissions. The owner holds every permission by role, and only an owner may make an owner (`require_owner` on role `owner`).
- **Assistant:** `party_member_register` and `party_member_update` are class `closed` in `backend/assistant-operations.txt`, so no assistant path reaches them. D1.2's S5 rule stays as defense in depth if they ever open.
- **Integration keys:** they cannot hold `shared_account:use` (D1.2). A key actor is never an owner, so `ensure_can_grant` also refuses the grant through the member routes.

**7d. Facts for the PO: receipts on an inter-company payment.** These are facts only. The business rule is the PO's.
- **B (the expense's company):** the settlement of kind `intercompany` is a normal `settlement` target of the documents routes, through `POST /documents` with target `settlement` and `GET /settlements/{id}/documents`. Only `offset` settlements are denied payment-proof types, so Comprovante, Recibo and Outro are accepted.
- *(Superseded by Delta 8, AC-36: it now counts.)* That settlement is **not** counted by the receipt indicators. `titles_missing_receipt`, the `receipt` filter and `receipt_missing` count `kind = 'payment'` only. A B title paid this way never shows "sem comprovante" and never satisfies "com comprovante" through that settlement.
- **A (the account's company):** A has no settlement. Its records are an `intercompany` transaction and the receivable title. Transactions are not an attach target (the targets are title, settlement and contract). A can attach to its receivable title through target `title`, because no origin is refused there. A cannot read B's documents, and `IntercompanyPayment` carries no document fields.

**7e. Design ↔ frontend YAML revisions.** The Designer cites `0a32f604` and S1-C used `01a796ae`. Between the two, the YAML differs only by:
- (i) "companhia" in every message (Delta 5);
- (ii) Delta 3: `amount`, `interest` and `discount` are `null` on side `account`;
- (iii) Delta 6: the `offered_to_us` description.

S1-C on `01a796ae` is on the right revision. Points (ii) and (iii) are the only ones that change what a screen may assume.

## Delta 8 (2026-11-13): receipts on B's inter-company settlement count (AC-36), and stay B's only (AC-37)

**Source:** spec `build/po-shared-accounts` @ `7b0da643`, AC-35 to AC-37 (PO, from recorded decisions; nothing new from the user). It replaces 7d's second bullet: that bullet described S1-B before AC-36, and AC-36 now asks for the opposite. **Additive to S1-B** (`build/be-78-s1b-payment` @ `38665ff4` plus its working tree on 2026-11-13): no route, body, status, error code or existing migration changes. It adds one migration and widens one predicate in three repository queries.

**8a. The rule (one predicate, used everywhere a receipt indicator reads settlements).** A settlement *bears a receipt* when

```sql
s.deleted_at IS NULL AND s.kind IN ('payment', 'intercompany')
```

- `intercompany` counts exactly as `payment` does (AC-36, document-attachments AC-18/AC-49: every active settlement except a barter compensation).
- `offset` stays out (ADR 0016 D-1). A reversed settlement (`deleted_at` set, which is what `DELETE /intercompany-payments/{id}` does to B's settlement) leaves every count. Its links are not unlinked, so its receipts stay visible on B's title and settlement, as for a reversed `payment` (ADR 0016 H1).
- *(Credit part corrected by 8.1-C5: no union in the views is needed.)* The list is explicit, not `kind <> 'offset'`. A future kind does not count until its ADR says so. **ADR 0024's `credit` kind** (`build/be-71-credit-s3b*`, not merged with S1-B): its receipt rule is ADR 0024's to state. Whichever branch merges second writes the union of the two lists in its own migration. It does not decide for the other.
- A's receivable title has no settlement, so it is never "Sem comprovante" and never "Com comprovante" because of B's payment. Once B pays the inter-company payable, A's ordinary settlement on the receivable counts by the ordinary rule.

**8b. Where (S1-B's tree; Forja).** `kind = 'payment'` becomes `kind IN ('payment', 'intercompany')` in these places, and nowhere else:

| # | Place | What it drives |
|---|---|---|
| R1 | `title_repository.rs::document_clauses`, branch `Presence::With`: the `finance.settlements` sub-select | `GET /titles?receipt=with` (and its totals) |
| R2 | `document_repository.rs::settlement_documents`: the `receipt_missing` expression | `receipt_missing` on each settlement of `GET /titles/{id}` and `GET /titles` |
| R3 | `document_repository.rs` (the documents assembly, `LinkedNet` query): `s.kind = 'payment'` on the linked-net sum | the receipt's linked net and "com divergência" on a document |
| V1 | view `finance.titles_missing_receipt` | `missing_receipt` on titles, `?receipt=without`, and the `NOT IN` of `?receipt=with` |
| V2 | view `finance.titles_receipt_mismatch` (both `s.kind` and `s2.kind`) | `receipt_mismatch`, `?mismatch=true` |
| V3 | view `finance.payment_proof_balances` | the same sum as R3 (no Rust reader today; changed so the one rule has one SQL text) |
| V4 | view `finance.document_counting_links` (`v.settlement_kind`) | ADR 0016 H1's counting set (no Rust reader today; same reason) |

R1–R3 are Rust strings with no DDL. V1 is the view AC-36 needs. V2–V4 keep "com divergência" and the documented H1 set consistent with V1. Without them, a B receipt whose amount differs from the payment would never show "com divergência", while an ordinary payment's would.

`SettlementDocumentsData.kind` already answers `"payment"` for an `intercompany` settlement (`document.rs`: only `offset_id` gives `"offset"`). **That stays.** On the documents routes the settlement behaves as a payment, so ADR 0016's enum (`payment` | `offset`) gains no value and the documents panel needs no change. The settlement routes keep answering `kind: intercompany` (Delta 7a).

**8c. Migration: yes, one, appended to S1-B's order.**
- Name (the DBA confirms): **`20261111210000_count_intercompany_receipts`**, after `20261111190000_add_intercompany_payments_catalog` and `20261111200000_validate_intercompany_checks`. It is a new file, so Forja's two files stay untouched. It starts with `SET LOCAL lock_timeout = '5s'`.
- **Up:**
  - `CREATE OR REPLACE VIEW` for V1–V4. Each keeps its column list, names, types and order, and each keeps V1/V2's `DISTINCT` (M4). The only text change is the predicate.
  - *(Corrected by 8.1-C1: measured, not assumed, and the old index is dropped.)* `CREATE INDEX settlements_active_receipt_idx ON finance.settlements (title_id) WHERE deleted_at IS NULL AND kind IN ('payment', 'intercompany');`. This is a plain `CREATE INDEX`: `settlements` is not on the large-tables list (as for `settlements_active_payment_idx`, add_documents L8).
  - Why the index: `settlements` is in the M4 EXPLAIN test's `STRICT` list (never sequentially scanned). The `IN` predicate is not implied by `settlements_active_payment_idx`'s `kind = 'payment'`, so without a new partial index V1 and R1 can lose their index path.
  - `settlements_active_payment_idx` is **kept** in this proposal (purely additive). Whether to drop it in the same migration is the DBA's call (8f).
- **Down** *(guarded, per 8.1-C4)*: `CREATE OR REPLACE VIEW` V1–V4 back to the `20261105130000_add_documents` text, then `DROP INDEX finance.settlements_active_receipt_idx`. No data is touched, so down is always allowed.
- **Deploy:** read-only definitions, no backfill. An old binary reads the same columns. Existing `intercompany` settlements (none outside test databases before S1-B ships) start counting at once.

**8d. Contract (YAML).** **No schema change.** `missing_receipt`, `receipt_mismatch`, `receipt_missing` and `?receipt=` / `?mismatch=` keep their names, types and nullability (ADR 0016's contract). Only the set they count widens. The YAML gains a Delta 8 header line saying so.

**8e. AC-37 as testable points (B = expense's company, A = account's company).** Setup: B pays with A's offered account, then attaches a Comprovante (and a Recibo) to its `intercompany` settlement. An owner of both companies runs every A call with `X-Company-Id: A`.
1. `GET /titles` in A: A's receivable title answers `documents = 0`, `own_documents = 0`, `missing_receipt = false`, `receipt_mismatch = false`. It appears under neither `?receipt=with` nor `?receipt=without`. The list totals are equal before and after B's upload.
2. `GET /titles/{receivable}` and `GET /titles/{receivable}/documents` in A: no document of B, and no settlement.
3. `GET /settlements/{B's settlement id}/documents` in A → 404 `not_found`. `GET /documents/{B's document id}`, `/file`, `/preview`, `/versions`, `/versions/{n}/file` in A → 404 (the same answer as a random id).
4. `GET /documents` in A (no filter, and `doc_type=comprovante`): B's documents are absent and the count is unchanged. `GET /documents/duplicates` in A with B's file `sha256` (and the access key, if any) → no match.
5. `POST /documents` in A with target `settlement` = B's settlement id → 404. `POST /documents/{A's doc}/links` to B's settlement or B's title → 404. Nothing is written.
6. `GET /intercompany-payments/{id}` in A, A's transaction (`GET /transactions`, the statement): no document field and no count. The body is byte-equal before and after B's upload.
7. A's exports (the documents export, the company data export) and A's assistant (`finance_document_list`, `finance_document_get`) do not contain B's document, nor its id, name or count.
8. In B, the same owner sees the receipt (`GET /settlements/{id}/documents`, the title's `missing_receipt = false`). A member of B without document permission does not, as today.
9. A attaches its own document to the receivable (target `title`): it appears in A (`documents = 1`) and does not appear in B (B's payable and settlement counts unchanged).
10. AC-36 counterpart in B: before the upload, B's title has `missing_receipt = true` and settlement `receipt_missing = true`, and it shows under `?receipt=without`. After the upload, both are `false` and the title shows under `?receipt=with`. After `DELETE /intercompany-payments/{id}`, the title has no active receipt-bearing settlement (so it is under neither filter, as with a reversed payment). The receipts are still listed under the reversed settlement.

Points 1–9 hold by today's company scoping (`company_id = $1` on every documents query, and B's links carry `company_id = B`). They are **regression tests** that S1-B adds, not new code. Only point 10 needs 8b/8c. Point 1's counts are worth an explicit Postgres test, because they run through V1/V2 after the change.

**8f. Review.** **The DBA reviews 8c** before Forja writes it: four view redefinitions, the new partial index, and whether to drop `settlements_active_payment_idx`. The M4 EXPLAIN test (`document_explain_tests.rs`) must still pass with `settlements` in `STRICT`. Add `settlements_active_receipt_idx` to its partial-index report list, and seed some `intercompany` settlements so the plan sees both kinds. QA [Security] needs no new review: 8e restates the existing isolation as tests.

**8g. Validation expected (S1-B).**
- Postgres tests: point 10 (both filters, `receipt_missing`, reversal), and V2 for a B receipt whose amount differs.
- Points 1–9 as router or Postgres tests.
- The migration's up/down test: the view definitions are restored, and the index exists or is gone.
- The M4 EXPLAIN test green.

## Delta 8.1 (2026-11-13): the Database Architect's corrections C1 to C6 to Delta 8, and a cross-ADR rule for `settlements_kind_check`

**Source:** the DBA's review of `31302e8d`, `inbox/reports/alicerce-78-delta8.md`: **GO with corrections C1–C6**, all accepted. The review was static. No PostgreSQL was up, so **no EXPLAIN was measured**. This delta **corrects 8a, 8b and 8c in place of their text where they differ**. 8d, 8e and 8g stand. Forja already has these corrections; nothing else changes for him.

**8.1-C1. Index: measured, not assumed (replaces 8c's index bullets).**
- R2 and R3 look up settlements by `id`. The company-wide scans are V1, V2 and R1, which all filter `company_id = $1`. A `(title_id)` key has no company prefix, so 8c's argument is unverified. **No index ships on that argument.**
- Forja runs the M4 EXPLAIN test in three variants, all with the old index dropped, and attaches the plans:
  - **(a)** no new index;
  - **(b)** `(title_id) WHERE deleted_at IS NULL AND kind IN ('payment','intercompany')`;
  - **(c)** `(company_id, title_id)` with the same predicate.
- **Ship (a)** if STRICT is green and the medians do not regress. Otherwise ship the cheapest of (b)/(c) that the plan uses. The DBA expects (c), as a hypothesis.
- If an index ships, its name is `settlements_active_receipt_idx`.
- **`settlements_active_payment_idx` is dropped in the same migration**, after the new index (if any), as the last statement.
  - After Delta 8, no query filters `kind = 'payment'` alone.
  - An old binary's `kind = 'payment'` still implies the `IN` predicate, so a rolling deploy is safe.
  - Keeping the index only costs writes.
- `document_explain_tests.rs`'s partial-index report list replaces the old name with the new one, or drops it under (a).

**8.1-C2. M4 STRICT test.**
- STRICT stays `document_links, documents, document_versions, settlements`: no sequential scan on any of them, for list and totals, under both `receipt=with` and `receipt=without`.
- The seed adds `intercompany` settlements (a minority, some reversed). The plan for `?receipt=with` (R1 plus the `NOT IN` on V1) is asserted too.
- If STRICT passes only because the seed is small, raise the seed (the test's L-1 rule).
- The chosen variant's plan text goes in Forja's report.

**8.1-C3. Migration shape (completes 8c).**
- **Name approved:** `20261111210000_count_intercompany_receipts`, after S1-B's `…190000` and `…200000`, never renumbered.
- **Order of statements:**
  1. `SET LOCAL lock_timeout = '5s'`.
  2. A precondition `DO` block (below).
  3. `CREATE OR REPLACE VIEW` V1–V4, in any order. No object depends on them; do not DROP/CREATE.
  4. The index, if any.
  5. `DROP INDEX finance.settlements_active_payment_idx`, last.
- **The precondition `DO` block raises unless:**
  - `settlements_kind_check` exists and its definition names `intercompany` (S1-B's 190000 ran);
  - all four views exist;
  - each view's definition passes the content guard of 8.1-C4.
- The migration touches only the catalog. It can ship in S1-B's release, and it does not wait for 200000's `VALIDATE`.
- **Lock and row count:** see D4.6 (added by this delta).

**8.1-C4. Content guards and the kind-coverage test.**
- **Up:** the guard reads `pg_get_viewdef` of V1–V4 and raises unless each still has the add_documents shape. That is: it names `'payment'`, does not name `intercompany`, and names no other settlement kind such as `credit`. If another branch already changed a view, the author must write the union. The migration never overwrites it.
- **Down:**
  - It raises unless the live views equal this migration's up text, so a later union is never erased.
  - It then restores V1–V4 to the add_documents text with `CREATE OR REPLACE`.
  - It recreates `settlements_active_payment_idx` **first** and only then drops `settlements_active_receipt_idx` (if it exists), so there is never a gap.
  - No data is touched.
- **Kind-coverage test (Rust, Postgres), in S1-B:**
  - It sets two explicit constants, `RECEIPT_KINDS = ['payment','intercompany']` and `NO_RECEIPT_KINDS = ['offset']`.
  - It reads the live `settlements_kind_check`, extracts every kind, and **fails if a kind is in neither list**.
  - It asserts that V1–V4 name exactly `RECEIPT_KINDS`. `pg_get_viewdef` prints `kind = ANY (ARRAY['payment'::text, 'intercompany'::text])`, so the test parses that form.
  - Whoever adds a kind can only go green by deciding where it belongs.

**8.1-C5. ADR 0024's `credit` (corrects 8a's credit bullet).**
- ADR 0024 already states that receipt indicators **ignore `credit`** and that a credit takes no attachment (ADR 0024 Decision 8 reports line and "Known limits").
- So #71 changes none of R1–R3 or V1–V4, and **no union in the views is needed**. `credit` goes in `NO_RECEIPT_KINDS` when the two branches meet. A union would be needed only if the PO later gives `credit` a receipt.
- **The real conflict is `settlements_kind_check`.** #71's `20261110160000` and S1-B's `20261111190000` each rename the CHECK and re-add it from a fixed list (`payment|offset|credit` against `payment|offset|intercompany`). Each guard only tests that a CHECK exists.
  - Whichever runs second silently removes the other's kind and its column condition (`credit_use_id` or `intercompany_payment_id`).
  - With `NOT VALID`, the swap even succeeds over rows of the dropped kind, and fails only at `VALIDATE` or at the next UPDATE of such a row.
  - On a fresh database #71 runs first (lower version), so S1-B's text erases `credit`.
- **Cross-ADR rule** (the same text is in ADR 0024 Delta 6; *generalised by Delta 11 / ADR 0024 Delta 7*):
  > **A migration that changes `finance.settlements_kind_check` edits it by content, never as a fixed list.** Its `DO` guard reads `pg_get_constraintdef` and raises unless the live definition holds exactly the kinds the author knows. It then writes the new CHECK as the live branches **plus** its own branch. Its down removes only its own branch, and only when no row of that kind exists. Every such migration ships the kind-coverage test above (every kind in the CHECK classified as receipt or no-receipt, and every receipt view naming exactly the receipt kinds).
- **Integration gate (Maestro, DevOps):** #71 train B and #78 S1-B merge in either order. The second one merges rebased, with its CHECK migration timestamped after the first's and rewritten by the rule above.
  - The gate: on a fresh database built from both, `settlements_kind_check` accepts **every** kind, `payment`, `offset`, `credit` and `intercompany`, each with its own column condition.
  - Check it with `\d+ finance.settlements` plus an insert test per kind.
  - The kind-coverage test and the CHECK content test are green.
  - Until then, neither branch alone is blocked; only the second merge is. The DBA gives the exact union text to whoever merges second, on request through the Maestro.

**8.1-C6. Five text spots and one sum (completes 8b).**
- The view spots are V1 `s.kind`; V2's two predicates, the outer `s.kind` and the subquery's `s2.kind`; V3 `s.kind`; V4 `v.settlement_kind`. With R1–R3, that makes eight changes in all, all to the same `IN` list.
- **R3, V3 and V2's subquery stay the same sum:** `SUM(amount + interest - discount)` over live comprovante/recibo links to receipt-bearing settlements.
- Test: an `intercompany` settlement with a receipt whose amount differs gives `receipt_mismatch = true` on the title and the same `linked_net` on the document.

## Delta 9 (2026-11-13): D1.4's list of A-dependent refusals completed to match D2.2 (Code Review of S1-B)

**Source:** Prisma's S1-B review, `inbox/reports/prisma-cr-78-s1b.md` ("ADR inconsistency" and Info 1), at `build/be-78-s1b-payment` @ `bfddafd1`. **This is a text correction only. The contract and the code do not change.**

**The disagreement.**
- D1.4 says that on `POST`/`DELETE /intercompany-payments` only three refusals depend on A's state:
  - the offer, link or ownership state;
  - the opening date;
  - the purge.
- D2.2 (step 5 on B's side), Decision 3 "Reversal" and the YAML also refuse B's reversal with 422 `intercompany_title_has_settlements` when **A's** inter-company receivable has a settlement that is not removed. In the YAML, that is the `DELETE` description and the `settled` example.

**D2.2 is right.**
- **The spec requires it.** AC-10 says "if either inter-company title ... has a settlement", then 422. AC-30 says the same for A's side.
- **The code does it.** In `usecases/intercompany/remove.rs`, `payable.has_settlements() || receivable.has_settlements()` returns `title_has_settlements()`.
  - The commit checks it again under lock (`PAYMENT_SETTLED`).
  - The order is D2.2's: after `side_purged` and, on B's side, after the shared-owner check.
- **D1.4 was incomplete.** It gets one added bullet, in place, for `DELETE` only. `POST` gains nothing.

**What the refusal tells B (accepted).**
- B learns one fact: the inter-company debt already has a settlement on one of its two titles. The debt names B, and B is a party to it. The answer does not say which title.
- It carries no amount, date, account, id or other entry of A. The message, "O acerto entre as companhias já tem baixas. Estorne-as antes.", interpolates nothing. So D1.4's principle holds: no error names A's balance, kind, other entries or ids.
- The alternative breaks AC-10: let B's reversal through and remove A's settled receivable. It would also leave a receipt in A's books on a removed title.

**Info 1 (S5, no change now).**
- `find_intercompany_payment_other_company` (D2.2, assistant) does not exist in S1-B's tree. That is correct: it belongs to S5.
- S5 also turns `finance_intercompany_payment_register`/`_remove` from `closed` into `write_s` in `backend/assistant-operations.txt`.
- S1-B keeps them `closed`, following that file's own rule: a sensitive write with no enricher or gate stays `closed`.
- Decision 9's table shows `write_s`, which is the S5 target, not the S1-B state.

## Delta 10 (2026-11-13): the opening-date check moves last in `POST /intercompany-payments` (QA Security L-1 on S1-B)

**Source:** Vigia's S1-B review, `inbox/reports/vigia-sec-78-s1b.md`, L-1 (Low, confirmed, CWE-203), at `build/be-78-s1b-payment` @ `bfddafd1`. **The routes, codes, messages and bodies are unchanged. Only the binding order of D1.5 for `POST /intercompany-payments` changes.**

**The finding.**
- D1.5 put the opening-date refusal (which depends on A's account) **before** the version and amount checks (which depend only on B's data).
- So a request with a stale `version` answers 422 `invalid`/`settled_on` when the date is before the account's opening, and 409 otherwise. Neither request writes anything.
- That makes a free bisection of A's opening date, beyond D1.4's "names only".
- D2.3 accepted the date oracle as inherent. That holds only where finding the date costs a real payment, and this path does not.

**Ruling: such an order exists, and it keeps AC-34, D2.3 and D1.5's guarantees.** Every B-data check goes before the A-data check, and the A-data check is the last one before any write.

**The new binding order for `POST /intercompany-payments`** (replaces D1.5's line):

| # | Check | Answer (unchanged) | Depends on |
|---|---|---|---|
| 1 | `require_user`, `settlement:create`, `shared_account:use` | 403 | the caller |
| 2 | title found in B, not removed | 404 `not_found` | B |
| 3 | title payable, not inter-company | 422 `intercompany_payable_only` / `intercompany_title_own_account` | B |
| 4 | account resolution through a live offer | 404 `not_found` (never offered) / 422 `account_not_offered` (gone) | the offer, one body (D1.4) |
| 5 | shared owner (D1.1) | 422 `account_not_offered` | the same body |
| 6 | `check_version` | 409, the existing conflict body of `check_version` (as today) | B |
| 7 | amounts and installment: `capped_money` ×3, `Settlement::intercompany` draft, `title.settle` | 422 on the field (as today) | B |
| 8 | **`settled_on < account.opening_on()`** | 422 `invalid` on `settled_on`, "A data é anterior à abertura desta conta.", no date | **A, last** |
| 9 | writes: system categories (I-1), then the commit with its lock re-checks: link/offer 422 `account_not_offered`, title version 409 | as today | — |

**Why this removes the free oracle.**
- Every request that reaches step 8 passes every B check. It either gets the date refusal or becomes a **real payment**: committed, in A's books, audited in both companies, and reversible by A's owner (AC-30).
- What B can learn about the opening date now costs exactly what a legitimate use costs. That is D2.3's accepted residual: AC-34 itself asks for a date refusal, so some date oracle is inherent to the spec.
- The commit's 409 on a version race happens after step 8, but forcing it needs a concurrent write to B's own title, itself audited, inside a window of milliseconds. It is not a free read. Steps 4, 5 and 9's `account_not_offered` all share one body (D1.4).

**What it does not change.**
- AC-34 (403 before any state check; the date message without the date).
- D2.3 (`invalid` on the field, not `account_not_offered`).
- D1.4's list of A-dependent refusals.
- The YAML codes and examples. Only the `POST` description's order line is updated.

**No user decision is needed.** The free oracle is removed, not accepted. The remaining oracle is the one the spec's AC-34 asks for, already recorded in D2.3.

**Forja (S1-B, `usecases/intercompany/register.rs`):**
- Move the `if request.settled_on < account.opening_on() { return Err(before_opening()); }` block from before `check_version` to **right after `title.settle(...)?`**, before `system_category_of`.
- Update the doc comment on `handle` (line 49) to the new order.
- No other code change.

**Tests:**
- `the_refusals_come_in_the_bound_order` (Forja) follows the table:
  - a stale version with a date before opening gives **409**;
  - an over-cap or over-open amount with a date before opening gives **422 on the amount field**;
  - everything valid with a date before opening gives 422 `invalid`/`settled_on`.
- Vigia's evidence test `sec_a_stale_version_tells_b_the_opening_date_of_a_s_account` is inverted and renamed (for example `sec_a_stale_version_answers_409_whatever_the_date`): with a stale version, a date before and a date on or after A's opening give the **same** status, code and message, and no row changes.
- A new or extended test: with every check valid and a date before opening, the answer is the 422, and **no row changes in either company**, A's system categories included (step 8 comes before I-1's category write).

## Delta 11 (2026-11-13): shared database objects across unreleased branches, the order-independent rule (generalises Delta 8.1-C5)

**Source:** the Database Architect's review of #71 train B's migration guards (`build/be-71-b-check-guards` @ `9fc23cec`, `inbox/reports/alicerce-71-b-check-guards.md`, §6 and C2). **Renumbering is withdrawn:** with content guards on both sides, the result no longer depends on which branch's migration runs first. **This text generalises and replaces** the `settlements_kind_check`-only rule (ADR 0024 Delta 6, ADR 0025 Delta 8.1-C5). **ADR 0024 and ADR 0025 carry it word for word.**

**Scope.** It covers every CHECK constraint, view or index of the database that **more than one unreleased branch** changes. These are the *shared objects*. Today they are:
- `finance.settlements_kind_check`, `finance.transactions_origin_check` and `finance.titles_partner_check` (#71-B and #78, guarded on both sides);
- `finance.titles_origin_check` and `finance.categories_system_key_check` (#78 today, with a second writer announced: CR-6 title origin);
- the four receipt views `titles_missing_receipt`, `titles_receipt_mismatch`, `payment_proof_balances` and `document_counting_links` (#78 Delta 8).

**The order-independent rule:**
1. **Unique versions.** A migration version is unique across all unreleased branches. It is never reused, and never changed once released. Facts: sqlx applies an older unapplied version after newer ones without error, and an applied version missing from the source fails with `VersionMissing`.
2. **Content guards, up and down.** Every migration that rewrites a shared object reads the live definition (`pg_get_constraintdef`, `pg_get_viewdef`, `pg_get_indexdef`). It accepts exactly the known shapes, {base, base + each other branch's known addition}. It adds or removes **only its own part**, and raises on anything else. It never writes a shared object as a fixed list.
3. **The both-orders test uses the real files.** On the integrated tree, a test migrates a fresh database in both orders (#71-B then #78, and #78 then #71-B), from the **real migration files** (`include_str!`, never copies in `testdata/`). It asserts that the final definition of every shared object is identical in both orders.
4. **Releases are cumulative.** A release carries every migration already applied in any environment it will meet (because of `VersionMissing`). Renumbering does not fix this; only shipping the union does.
5. **Whoever adds a value extends the guards.** The branch that adds a value to a shared object extends the accepted shapes of the existing guards in the same change. From a third concurrent writer onward, a guard stops enumerating shapes: it parses the live list and appends its one value.
6. **Classification test.** Every value in a shared kind CHECK is classified wherever a consumer decides by kind. For `settlements_kind_check`, that is the kind-coverage test of ADR 0025 Delta 8.1-C4: `RECEIPT_KINDS` / `NO_RECEIPT_KINDS`, every kind in the live CHECK in exactly one list, and each receipt view naming exactly `RECEIPT_KINDS`. `credit` is in `NO_RECEIPT_KINDS` (ADR 0024). A new value goes green only after someone decides where it belongs.

**Integration gate (DevOps; for every merge that brings together branches touching a shared object):**
- **No duplicate migration versions** in the merged `migrations/` (no repeated version prefix).
- **The both-orders test (point 3) is green**, run on the integrated tree with the real migration files.
- **`\d+` of the affected tables is compared** between the two orders, on databases migrated through both branches: `finance.settlements`, `finance.transactions`, `finance.titles` and `finance.categories`, plus `\d+` of the four receipt views. They must be identical. `settlements_kind_check` must accept every kind (`payment`, `offset`, `credit`, `intercompany`), each with its own column condition.
- **Releases are cumulative** (point 4), and this is stated in the release notes.
- The DBA confirms the guard shapes of any new shared object before merge.
