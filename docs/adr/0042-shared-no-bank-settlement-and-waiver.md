# ADR 0042: The shared no-bank settlement and "Não cobrar" (#126, #128, #131), and the sócio's position (#128 S0)

**Status:** **proposed (2026-12-11, America/Sao_Paulo)**, Software Architect. Track **Full** (money, two companies at once, permissions, migrations). Reviews needed: Database Architect (D9), QA [Security] (D5.6 reopens #78 AC-33; D8 exposure), Code Reviewer on each slice.
**Specs (read-only inputs):** [partner-current-account](../product/features/partner-current-account.md) (#128, on `agent/po-socio`: E-1..E-13, S0 AC-25..AC-30, AC-31, C-6..C-12), [intercompany-balances](../product/features/intercompany-balances.md) (#131, on `agent/po-socio`: AC-1..AC-16, K-1..K-8, Q-1..Q-8 open), [offset-settlement](../product/features/offset-settlement.md) (#126, on `agent/po-offset`), [inventory-reality](../product/features/inventory-reality.md) (#127, on `agent/po-inventory`: rule 2, AC-8, AC-12, AC-15, Q-6).
**Builds on:** ADR 0003 (barter offset: `SettlementKind::Offset`, `finance.offsets`), ADR 0025 (#78 inter-company payments: titles, lock order, purge, Delta 11), ADR 0039 (#123 sócio withdrawals fee-free), ADR 0013/0031 (negative partner balances). ADR 0038's Amendment 2026-12-11 (`agent/adr0038-1211`) already withdrew the Marco Filho settlement title (#128 E-7); nothing here depends on it.
**Not here:** #121 and #130 (another Architect, ADR 0041); #127's own design beyond the grain-debt contract of D6 (its own ADR).

## Context

Facts from `main` (`13ec207d`) and the module docs:

1. A settlement without an account already exists: `SettlementKind::Offset { offset_id }` (ADR 0003), with no account, no transaction, interest and discount 0, created only by the barter. `finance.offsets` has `contract_id` and `sale_id` `NOT NULL`, no reason, no author. Every guard reads `Title::has_settlements()`, so an offset already blocks a title's edit, removal and revaluation; the receipt views already treat `offset` as a no-receipt kind; `settlement_is_offset` already refuses its correction.
2. `finance.settlements_kind_check` is a shared object across branches (ADR 0025 Delta 11): `payment`, `offset`, `intercompany`, and `credit` on ADR 0024's unreleased branch. Every change to it needs content guards, the both-orders test and the classification test.
3. Inter-company titles (ADR 0025) have no partner, one installment, a fixed system category, and each company settles its own with an ordinary settlement. #78 AC-33 closed every indirect path that could settle them (barter, credit) because such a path settles one company's side and leaves the mirror in the other company open, outside the shared-owner and permission gates.
4. A grain debt is a partner's negative balance (`inventory`, ADR 0013/0031); the company's own stock is never negative (`insufficient_stock`). #127 charges a debt with a `Sale` transfer from own stock and waives it with a "Dívida perdoada" transfer, both refused when own stock lacks the grain (#127 Q-6 (a), open). Dr. Marco owes about 3.006 sc of corn; the company's own corn in the system is about 1.329 sc (C-6).
5. The withdrawal fee, a service statement and a shortfall charge are receivables created by the system with no person launching them (C-11).
6. `finance` has one owner at a time (root `CLAUDE.md`). #121/#130 (ADR 0041) also need `finance`.

## Decisions

### D1. One mechanism: the no-bank settlement is the `offset` kind, with a purpose (K-5)

Every settlement that moves no account, compensation or waiver, is a settlement of kind **`offset`**, tied to one row of **`finance.offsets`**, which gains a **`purpose`**:

| `purpose` | What it is | Sides (settlements of this row) | Who creates | Spec |
|---|---|---|---|---|
| `barter` | existing rows, unchanged | the sale's receivable + the barter payables | the system | ADR 0003 |
| `encontro` | encontro de contas, same partner, same company | exactly one payable installment + one receivable installment, same amount | `settlement:create` | #126 |
| `waiver` | "Não cobrar" of a receivable of this company | one receivable title, its open installments oldest `due_on` first | owner (D4.4) | #128 E-12, #127 rule 2, C-11 |
| `intercompany_offset` | one company's half of an encontro between two companies | one `intercompany_receivable` + one `intercompany_payable` installment of this company | owner of both (D5) | #131 AC-7 |
| `intercompany_waiver` | one company's half of a "Não cobrar" between two companies | the creditor's receivable, or the debtor's payable | owner of both (D5) | #131 AC-8 |
| `ledger` | **reserved** (not in the CHECK yet): a title settled against a sócio's current account | one installment + one ledger entry | #128 S1 addendum (D7) | #128 Q-13, S3, S4 |

**Why one kind and not a new `waiver` kind.** Every consumer that must treat a waiver like an offset already does so by kind: no account and no transaction, `has_settlements()`, no receipt (`NO_RECEIPT_KINDS`), no correction (`settlement_is_offset`), the `account_id` filter of `GET /settlements` never returning it. The consumers that must tell them apart (the reports, the contract's barter figures, the labels, the export) must already tell `barter` from `encontro` for #126 (its AC-13, AC-26). So a waiver adds one more `purpose` value where the code already branches, and **`settlements_kind_check` does not change at all**: no Delta 11 shared-object migration, no new FK column on `finance.settlements`, no new classification. Rejected: a `waiver` settlement kind with `finance.waivers` (touches the shared CHECK, the receipt views and every kind-based consumer for no behaviour the purpose doesn't give); a parallel compensation table per feature (three ways to do one thing, which the user refused).

### D2. The rules every no-bank settlement follows (`purpose` ≠ `barter`; barter keeps ADR 0003 as built)

1. **No money moves.** No account, no transaction, `interest` = `discount` = 0 (the existing CHECK branch). An account's balance, statement and the receiving capacity's "Caixa" never change.
2. **Amount.** Above 0, capped as every money input, at most the open amount of every installment it settles (`settlement_exceeds_installment`, naming the side); a waiver spreads over its title's open installments oldest `due_on` first (`Offset`'s existing `settle_in_order`).
3. **Date.** `settled_on` typed by the user, never prefilled from an NF, a purchase or a due date; today (Brasília) or earlier (`invalid` on `settled_on`, "A data não pode ser depois de hoje."); and not inside a closed period once #129 exists: the usecase calls one `PeriodGuard::check_month(company_id, date)` (a no-op until #129 builds it; #126 Q-18 recommends the month close only), for **each** company it writes.
4. **Reason.** Required, trimmed, 1 to 200 characters, no control character (`invalid` on `reason`, the spec's text per purpose). Stored on the row; a personal field in the audit.
5. **Never edited.** `PATCH /settlements/{id}` answers 422 `settlement_is_offset`; its message becomes the purpose-neutral text of #126 ("Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la."; a waiver: "Esta baixa é um Não cobrar e não pode ser editada. Estorne o Não cobrar para refazê-lo.", proposed).
6. **Reversed only as a whole, with a reason.** `POST /offsets/{id}/reverse { reason, version? }` marks every settlement of the row and the row removed (`deleted_at`, `reversed_by`, `reversal_reason`) in one commit; the installments open again. Never a hard delete. `DELETE /settlements/{id}` stays as today for `barter` and answers 422 `offset_reason_required` ("Estorne pelo botão Estornar, informando o motivo.", proposed) for every other purpose. Two-company purposes reverse only through their pair (D5.5), `POST /offsets/{id}/reverse` answering 422 `offset_is_intercompany`.
7. **The origin can't be undone under it** (#126 Q-6, decided): reverting, canceling or removing through a `finance` route an operation whose title has a live non-barter offset answers 422 "Estorne o encontro de contas primeiro." (`encontro`), "Estorne o Não cobrar primeiro." (`waiver`, proposed). An undo that starts outside `finance` follows #126 Q-16 (open; its fallback keeps the title and the offset and marks the operation `Reverted`, as today for a settled title).
8. **Excluded titles.** Never on a title of origin `EmployeePayment` or `MonthlyWithholding`. Inter-company titles only through D5 (D5.6). A sócio's titles in an `encontro`: refused while #126 Q-17 is open (its recommendation); they go through his current account (`ledger`, D7).
9. **Audit.** `finance.offset.create` / `.reverse` with the purpose, the row, its settlements and titles, amount, date, reason and reversal reason (personal), the title's partner as subject; the pair purposes as D5.7.
10. **Export.** `baixas.csv` type by purpose: "Compensação na troca" (unchanged), "Encontro de contas", "Não cobrado", "Encontro entre companhias", "Não cobrado entre companhias"; `compensacoes.csv` gains, appended, purpose, reason, created by, reversed by, reversal reason, and the pair id.
11. **Concurrency.** As `settlement register`: each title saved with its version, titles locked in id order inside the commit (#126 AC-10), so an installment's settled amount never passes its amount.

### D3. Reports and the barter's figures (K-8, #126 AC-13, AC-26)

- **Barter figures** (`offset_value`, `remaining_value`, `Offset::plan`'s candidates, the reversal with the sale): `purpose = 'barter'` only.
- **Category report:** `done` keeps payments, `intercompany` and the `barter` and `encontro` offsets; adds `encontro_done` (part of `done`, "Pago/Recebido por encontro de contas"); adds `waived` (never in `done`, "Não cobrado"). **Expense report:** `paid` includes `encontro` (and `encontro_paid`, apart, as `offset_paid` is for barter); never a waiver. The inter-company categories stay out of both reports, with every settlement on them (ADR 0025), so the two-company purposes change no report.
- **Receiving capacity:** a waived or compensated title is no longer open, so "A receber"/"A pagar a produtores" fall (#126 Q-8); "Caixa" unchanged.
- **Accountant (A-1, K-8):** a waiver's booking (loss, forgiveness) may require more later; that is a rule forward on the reports, never a change of these rows.

### D4. "Não cobrar" everywhere (E-12, C-11): one contract, two entry points

**The contract** (identical wherever it appears): a decision not to charge some amount or quantity, with a required reason, who decided and when, audited with the reason personal, shown as "Não cobrado: {valor ou sc} · {motivo} · {quem}, {data}", undone only by its reversal with a reason, never edited.

1. **On a charge that already exists** (the case C-11 says has no launch moment): any open **receivable** of the company, of any origin except the excluded ones (D2.8): manual (a quirera charge is a manual receivable until a spec gives it an origin), `withdrawal` (the drying and cleaning fee, created automatically), `service_statement`, `waiver_shortfall_charge`, `sale`, `fixation`. Action "Não cobrar" on the title → `POST /waivers` (`purpose = 'waiver'`). Partial allowed; the rest stays open. The withdrawal itself is untouched (its fee and `fee_exemption` are history); E-9's existing sócio fee receivables are waived this way, one by one, with a reason.
2. **At launch**, where a person launches a charge: the launch dialog's "Não cobrar" (with the reason) registers the charge **and** its full waiver in **one commit** (the two usecases' `Changes` merged into one `UnitOfWork` commit inside `finance`), so the history shows what was charged and that it wasn't. Each launching spec adds the option to its own dialog (manual receivable, quirera, #84 shortfall approval, #98 later); the mechanism is this one.
3. **A grain debt** (`inventory`, not a title): "Deixar de cobrar" / "Não cobrar" is #127's "Dívida perdoada" transfer (#127 AC-12), with this contract's reason rule (200 characters, aligned: note N-3) and who/when. It is the only form for a grain debt, launched or automatic: the debt always exists as the negative balance, so "Não cobrar" on it is always available. For a sócio it is #128 AC-30.
4. **Who** (default, D-Q list): a **waiver of a single-company receivable and its reversal: owner only** (it gives money away; #127 Q-4 and #131 Q-1 recommend the same for theirs). Widening to an owner-granted permission later is a one-line change, no data change.
5. **A sócio's ledger launch not charged** (S2, S3, #128 AC-31): recorded with the same contract, posting no ledger debit; its table is the S1 addendum's (D7).

### D5. Between two companies (#131 S3): pairs, isolation and locking (K-1, K-7)

1. **Shape.** An encontro between the Cerealista (X) and the Fazenda (Y) is **two same-company offsets**, one in each company, each exactly #126's shape (one payable installment + one receivable installment, same amount), with `purpose = 'intercompany_offset'`; a waiver is one `intercompany_waiver` offset in each company (the creditor's receivable, the debtor's payable). The two rows are tied by one **pair row**, `finance.intercompany_settlements` (`id`, `kind` `offset`|`waiver`, `link_id`, `initiator_company_id`, `initiator_record_id`, `counterpart_company_id`, `counterpart_record_id`, `amount`, `settled_on`, `reason`, snapshots `initiator_company_name`/`counterpart_company_name`, `created_by`, `created_at`, `deleted_at`, `deleted_by`, `reversal_reason`). The `kind` `transfer` is reserved for #131 AC-6 if Q-5 (a).
2. **No id of the other company comes from the client.** The request names only the active company's own inter-company titles; the usecase finds their mirrors through the `finance.intercompany_payments` rows that created them (`receivable_title_id` ↔ `payable_title_id`), as ADR 0025 derives A from the offer. Offset body: `{ kind: "offset", receivable_title_id, payable_title_id, amount, settled_on, reason, versions? }`; waiver: `{ kind: "waiver", title_id, amount, settled_on, reason }` (an own inter-company receivable or payable). The four (or two) installments are each one installment (ADR 0025 shape).
3. **Checks, in order** (all before any write): `require_user` and the caller an owner of the active company (403) → body (`invalid`) → the own titles exist, not removed (404), of the inter-company origins of the right kinds (422 `intercompany_settlement_titles`, "Escolha contas de acerto entre companhias.", proposed) → their payment rows not reversed and the other side not purged (422 `intercompany_payment_side_purged`) → for an offset, both titles' other company is the same (422 "As duas contas precisam ser com a mesma companhia.", proposed) → the caller is an owner of the other company **now** (`OwnerDirectory::is_owner`, 403 with the same answer as not an owner here; #131 Q-1's recommendation, the default) → versions (409) → the amount against the open amount of **every** installment involved (422 `settlement_exceeds_installment`, saying "nesta companhia" or "na outra companhia", never the other's figure) → the date (D2.3, both companies). No refusal carries the other company's ids, balances or entries.
4. **Lock order (K-7).** One `finance` transaction writes both companies, as the payment already does. It extends ADR 0025's global order `sharing_link → account_offer → account → title rows (by id) → intercompany_payment → inserts` without inverting it:
   - **Create:** the involved `intercompany_payments` rows `FOR SHARE` in id order, `deleted_at IS NULL` read on the locked rows (otherwise 404) → every involved title of **both** companies `FOR UPDATE` in global id order, versions and open amounts re-read → insert the pair row → insert the two offset rows (`intercompany_settlement_id` FK) → insert the settlements.
   - **Reverse:** the pair row `FOR UPDATE` first, `deleted_at IS NULL` on the locked row (otherwise 404) → the titles in global id order `FOR UPDATE` → mark the settlements, the two offset rows and the pair row removed (`WHERE deleted_at IS NULL`, `expect_one`).
   - **Against a payment's reversal** (payment row `FOR UPDATE` → titles): both take the payment row before the titles, so they serialize; the reversal's `intercompany_title_has_settlements` already sees offset settlements (AC-10's "payment reversed only after every settlement").
   - **Against ordinary settlements** of an inter-company title (still allowed, OQ-1 default): the title's version makes one of them 409; the amount re-read under the lock keeps every installment within its amount, so a mirror that diverged earlier simply caps the pair.
5. **Reversal** `POST /intercompany-settlements/{id}/reverse { reason }`: from either company, the same people as create (owner of both, #131 Q-6's recommendation); 422 `intercompany_settlement_side_purged` when the other side was purged. Both companies' rows in one commit.
6. **K-1: #78 AC-33 re-examined.** AC-33's risk was a **single-company** path settling one side of a two-company pair, outside the shared-owner and permission gates, leaving the mirror open in silence. That risk stays closed: barter, ADR 0024's credit, #126's `encontro` and `waiver` (D2.8) refuse every inter-company title, by origin, explicitly, with tests. The only path reopened is the **pair**, which always writes both mirrors in one commit, under the owner-of-both check read live, with the mirrors derived server-side. **For QA [Security]:** review D5.2–D5.5 as a reopening of AC-33 before S-P is built.
7. **Isolation, audit, reads.** Each company reads only its own offset row and settlements; the pair row is read with the active company's side only (the DBA 2.3 pattern of `PaymentView`: the SQL never selects the other side's ids). Audit `finance.intercompany_settlement.create` / `.reverse`: one `ActionPerformed` per company, the active one first, each with its own ids and the other company's **name**; the reason personal.
8. **Purge** (ADR 0025 D4.3 pattern): the company's pair rows `FOR UPDATE` in id order first; its own offset rows and settlements go with its finance data; the pair row's side is nulled, the row deleted when both sides are gone; a sweep last. The other company keeps its rows and reads the snapshot name.
9. **Assistant:** `closed` until its enricher, then gated "full on both" as ADR 0025 S5.
10. **#131 S2 position** (`GET /intercompany-positions?from=&to=`, `settlement:read` and owner or `shared_account:use`): per other company (grouped server-side by the payment rows; only the name answered): "deve a esta", "esta deve", net, and the three lists (open; settled by payment, by transfer or by encontro; not charged with who, when, reason), from the active company's own inter-company titles and offsets only. Read-only; can ship before the pair operations (it then shows no encontro or waiver).
11. **#131 S1 (one launch, AC-1..AC-5):** a composition, no new table: `POST /intercompany-expenses` = the manual payable's `register` and `RegisterIntercompanyPaymentUseCase` merged into one commit in B, every check of both before any write, permissions `title:create` + `settlement:create` + `shared_account:use`. Waits for #131 Q-2, Q-3.

### D6. Grain debt and the sócio's conversion: one mechanism (C-6)

- **The charge is always #127's**: a `Sale` transfer of the charged sacas from the company's own stock to the debtor's negative balance in the debt's harvest, priced at the typed price with no markup (#127 AC-8). The movement carries an additive marker `grain_debt_charge: true` (and the typed price, as a typed-price sale already does), so `finance` never guesses.
- **Its money leg depends on the debtor**, decided by `finance` when it applies the movement, in the same commit that creates the `Sale` and its receivable:
  - not a sócio: the receivable stays, as #127 AC-8;
  - a sócio (in `shareholder_ids` at that moment), once #128 S1 exists: the receivable is created and, in the same commit, settled against his current account (`purpose = 'ledger'`, D7), which posts the debit of D-7. The debt is `charged` because the stock moved; the debit equals `quantity × price / 60_000` half up, exactly AC-17.
  - So D-7 ("a debit in the ledger that closes the debt") and #127 AC-8 ("a `Sale` transfer with a receivable") are one mechanism: the conversion **is** the charge plus the ledger settlement of its receivable. It also matches P-1's reading (the company's corn delivered to the sócio is a sale to him), and its reversal is the ledger settlement's reversal, then the transfer's (#126 Q-6's order: "Estorne ... primeiro").
- **Own stock short (Dr. Marco).** The charge moves own stock, so it obeys the same own-stock rule for everyone, #127 Q-6. **Recommendation (a), refuse:** the company's own stock never goes negative is an invariant ADR 0013/0031, the harvest position, the sobra técnica and the release rollback rely on; F1 (corn −94,8 t in the system) shows entries are missing, and recording them (#127 AC-7) is what makes the conversion possible. If, after the missing entries, own stock still lacks the grain, the company delivered depositors' grain: a real shortfall the stock must show, and a decision for the user then. Option (b) (own stock may go negative for a grain-debt charge only) is the user's to choose in #127 Q-6. **None of this blocks S0** (reference value only) **or #126/#131**; posting the conversion in production also waits for P-1 (AC-19).
- **Waiving** a grain debt is D4.3 (same own-stock rule).

### D7. The sócio's current account (#128 S1–S5): extension points only

Not designed in detail: Q-1 to Q-5, Q-7 to Q-15 and P-1/P-2 are open. Fixed now so the mechanism stays one:
- `ShareholderLedgerEntry` (finance; table `finance.shareholder_ledger_entries`): kind, direction, amount, date, description, origin (`transaction`, `offset`, `settlement`), `reversal_of`, author; the balance computed, never stored.
- **Cash entries** (aporte, retirada de sócio, acerto em dinheiro): a `Transaction` of a new origin `shareholder_ledger` in the same commit, refused on the transaction routes as `intercompany` is (AC-7). `transactions_origin_check` is a Delta 11 shared object: content-guarded.
- **A title into the ledger** (#128 Q-13, S3's conversion, S4's grain sale): an offset of `purpose = 'ledger'`, one installment settlement plus one ledger entry (credit for a payable to him, debit for a receivable from him), reversed together with a reason. It adds `ledger` to `offsets_purpose_check` and an `offsets.ledger_entry_id` column, both additive.
- **Pagamento por conta do sócio** (S2): an ordinary payment of the bill plus a ledger debit linked to that settlement, reversed with it (AC-14); not a no-bank settlement.
- **S5:** moving a bill marked in S0 into the ledger closes its mark (unmarked with the reason "Lançado na conta corrente") in the same commit, so S0 never counts it twice.
- An S1 addendum to this ADR details these once the questions are answered.

### D8. S0: "Posição do sócio" (read-only, the first thing to build)

**Scope:** AC-25, AC-25a, AC-26, AC-26a, AC-27, AC-28, AC-29, AC-9, AC-21, AC-22, AC-23. AC-30's action ("Deixar de cobrar" on a grain debt) is #127 S3 (D4.3); S0's response already carries `not_charged`, empty until the waivers exist. Contract: [`0042-shared-no-bank-settlement-and-waiver.openapi.yaml`](0042-shared-no-bank-settlement-and-waiver.openapi.yaml).

#### D8.1 Permissions

- `shareholder_account:read` ("Ver conta corrente de sócios") and `shareholder_account:post` ("Lançar na conta corrente de sócios"): in `finance::PERMISSIONS` and in `shared_kernel::value_objects::OWNER_GRANTED_PERMISSIONS` (granted only by an owner; never on an integration key). No implication between them. Owners have both.
- Reads: owner or `shareholder_account:read`. It is enough on its own to read the lines of S0 (payees, descriptions, amounts of the sócio's titles and of the bills marked for him), without `title:read`: the permission is owner-granted for exactly this.
- Mark and unmark: owner, or `shareholder_account:post` **and** `title:read` (the mark names a title the member must be able to read; as ADR 0038's reclassify needs both).
- Reference price: **owner only** (AC-25a, E-1).
- Company kind: the routes live in a `shareholder_router` that `app` mounts behind the `GrainMerchant` gate, as `service_contracts_router` (AC-23; #128 Q-8 open, its default). A farm gets 404.

#### D8.2 What is stored (only this; AC-28)

| Table | Columns | Rules |
|---|---|---|
| `finance.shareholder_reference_prices` | `id`, `company_id`, `partner_id`, `product_id`, `price_per_sack BIGINT CHECK (> 0)`, `created_by UUID NOT NULL`, `created_at` | append-only (no update, no delete); the current price of `(company, partner, product)` is the latest by `(created_at, id)`; older rows are the history. Index `(company_id, partner_id, product_id, created_at DESC, id DESC)` |
| `finance.shareholder_bill_marks` | `id`, `company_id`, `title_id UUID NOT NULL REFERENCES finance.titles (id)`, `partner_id`, `marked_by`, `marked_at`, `unmarked_by`, `unmarked_at`, `unmark_reason` | one live mark per title: `UNIQUE (title_id) WHERE unmarked_at IS NULL`; `CHECK` the three unmark columns all null or all set, `unmark_reason` 1..200 characters; index `(company_id, partner_id) WHERE unmarked_at IS NULL` |

Neither table changes any title, settlement, category or report (E-10, C-12).

#### D8.3 Reads: `GET /shareholder-positions` and `GET /shareholder-positions/{partner_id}`

`{partner_id}` must be a current sócio of the active company (Settings `shareholder_ids`); anything else, a removed partner or another company's included, answers **404** `not_found` (no oracle on partners). The list answers one row per current sócio (by name): `partner_id`, `partner_name`, `company_owes_total`, `shareholder_owes_total`, `net`, `grain_value_missing`. The detail answers (amounts in cents, quantities in grams, all computed at the request, never stored):

1. **"A Cerealista deve ao sócio"** (`company_owes`):
   - `open_payables`: his payables (`partner_id` = sócio) not removed with `open_amount > 0`, except origin `EmployeePayment` (salaries, E-6). Each line: `title_id`, `description`, `origin`, `category_name`, `next_due_on`, `amount`, `settled_amount`, `open_amount`; for origin `purchase` also `purchase { purchase_id, occurred_on, gross_value, withheld, net_value }` from the purchase's items and live withholdings (AC-29: the net counts, as registered). The 23/09/2026 purchase is one such line, at its open amount.
   - `ledger_balance`: `null` until #128 S1.
   - `total` = Σ `open_amount` (+ the ledger's credit balance once it exists).
2. **"O sócio deve à Cerealista"** (`shareholder_owes`):
   - `paid_bills` ("Contas pagas pela Cerealista em nome do sócio"): the live marks for him whose title is not removed; per line `mark_id`, `title_id`, `payee_name` (`null` for "Sem favorecido"), `description`, `last_settled_on`, `paid_amount` = Σ over the title's live settlements of kinds `payment` and `intercompany` of `amount + interest − discount`, plus its live `encontro` offsets' `amount` (a waiver never counts), `marked_by_name`, `marked_at`. A settlement reversed later lowers the sum (AC-26a).
   - `open_receivables`: his receivables not removed with `open_amount > 0`, **except** origins `withdrawal` (the drying and cleaning fee), `service_statement` and `waiver_shortfall_charge` (cleaning and drying services), E-5/E-9; a manual receivable (a quirera charge today) counts. Same line shape as payables.
   - `grain_debts`: from `inventory`, each **negative** balance of the sócio of a `Grain` product (product × harvest): `product_id`, `product_name`, `harvest_id`, `harvest_name`, `quantity_grams` (the debt, positive: `−balance`), `reference_price` (`{ price_per_sack, set_by_name, set_at }` or `null`), `reference_value` = `quantity_grams × price_per_sack / 60_000` in `i128`, half up to the cent, or `null` without a price. The sacas are the system's balance at that moment, as is (E-11, AC-25).
   - `total` = Σ `paid_amount` + Σ `open_amount` + Σ non-null `reference_value`.
3. **`net`** = `company_owes.total − shareholder_owes.total` (positive: "A favor de {sócio}", negative: "A favor da empresa", 0: "Zerado"; AC-27) and `grain_value_missing` (true when any grain-debt line has no price: the screen says "Saldo sem o valor do grão").
4. **`not_charged`**: waivers (`purpose = 'waiver'`) on his receivables and grain-debt waivers (#127), each `{ kind: "title" | "grain_debt", amount | quantity_grams, reason, decided_by_name, decided_at }`; empty until those slices ship. Nothing here is in any sum (AC-26).
5. **`as_of`**: today (Brasília).

**How it reads.** `finance` reads its own tables in one read-only `REPEATABLE READ` transaction (titles by `titles_partner_idx`, settlements, purchases and withholdings, marks, prices, Settings), then the ports: `StockDirectory::negative_grain_balances(company_id, owner_ids)` (new, D8.6), `PartnerDirectory.names`, `ProductCatalog`, harvest names, `MemberDirectory.names`. The stock read is a separate snapshot: a ticket posted between the two reads may show; acceptable for a screen that posts nothing. The list makes one call per source for all sócios (at most 50), never one per sócio.

**Labels for the screen** (the designer's; the API answers data only): "Posição para conferência: nada foi lançado." (AC-28); the headers of AC-26; "Grão devido: {produto} {safra}: {sc} sc"; "Valor de referência: R$ {valor} (R$ {preço}/sc)"; "Sem preço de referência".

#### D8.4 Writes

| Route (`operationId`) | Who | Body | Checks, in order | Answer |
|---|---|---|---|---|
| `POST /shareholder-reference-prices` (`finance_shareholder_reference_price_set`) | owner | `{ partner_id, product_id, price_per_sack }` | 403 → `price_per_sack` > 0 and capped (`invalid`) → partner a current sócio (422 `not_a_shareholder`, "Só um sócio cadastrado nas configurações tem conta corrente.") → product exists (404) and is `Grain` (422 `product_not_grain`) | 201, the stored price with `set_by_name`, `set_at` |
| `POST /shareholder-bill-marks` (`finance_shareholder_bill_mark_register`) | owner, or `shareholder_account:post` + `title:read` | `{ title_id, partner_id }` | 403 → partner a current sócio (422 `not_a_shareholder`) → title of the company, not removed (404) → kind `payable` (422 `shareholder_bill_not_payable`, "Só uma conta a pagar pode ser marcada como paga em nome do sócio.", proposed) → origin `employee_payment` (422 `shareholder_bill_salary`, "Salários não entram no acerto do sócio.") → origin `monthly_withholding`, `intercompany_payable` (the same `shareholder_bill_not_payable`) → the title's partner is the sócio himself (422 `shareholder_bill_own_payable`, "Esta conta é a pagar ao próprio sócio: ela já entra na posição.", proposed) → at least one live settlement of kind `payment`, `intercompany` or an `encontro` offset (422 `shareholder_bill_unpaid`, "Esta conta ainda não foi paga.", proposed) → a live mark on the title (409 `shareholder_bill_already_marked`, "Esta conta já está marcada para {sócio}."; also from the unique index under a race, the name re-read) | 201, the mark |
| `POST /shareholder-bill-marks/{id}/unmark` (`finance_shareholder_bill_mark_unmark`) | as mark | `{ reason }` | 403 → a live mark of the company (404) → reason 1..200, no control character (`invalid`, "Informe o motivo para desmarcar.", proposed) → the row updated `WHERE unmarked_at IS NULL` (none: 404) | 200, the mark unmarked |

- `GET /titles/{id}` gains `shareholder_mark: { id, partner_id, partner_name, marked_at } | null`, filled only for an owner or a caller with `shareholder_account:read` (`null` otherwise, as `partner_payment_account`), so the title's detail shows "Pago em nome do sócio: {sócio}" and the unmark action.
- A settlement reversed after the mark is accepted: the line then shows a lower amount. No lock on the title is needed: the mark never changes it.
- Bodies `deny_unknown_fields`; texts trimmed.

#### D8.5 Audit, export, purge, assistant

- **Audit** (AC-9): `finance.shareholder_reference_price.set` (before: the previous current price or none; after: the new one), `finance.shareholder_bill_mark.create`, `.unmark` (the reason personal; the title's description personal). Subject: the sócio. `read_permission("shareholder_account:read")` on every record. Reads write none.
- **Export** (`export_company`, stored data only): `socios_precos_de_referencia.csv` (every row, the history included) and `socios_contas_pagas_em_nome.csv` (every mark, unmarked ones with who, when and the reason). `data_export/docs/contents-and-format.md` by the integration task.
- **Purge:** both tables deleted by `company_id`, the marks before `finance.titles` (FK). `CompanyFinanceCounts` appends two counts.
- **Assistant** (AC-21): the two reads `full_read`, checked by `shareholder_account:read`; the three writes `closed` until their enrichers (the `WAITING_FOR_AN_ENRICHER` pattern). Integration keys can't hold either permission.

#### D8.6 The new port read

- `inventory` public query `find_negative_grain_balances(company_id, owner_ids) -> Vec<GrainBalanceSummary>`: the balances `quantity < 0` of the company's `Grain` products for those owners (all harvests and sem safra), read by `stock_balances_key`'s company prefix (no new index, as its Negative balances section says). #127 S2's "Dívidas de grão" list reuses it (with all owners).
- `finance` `StockDirectory::negative_grain_balances(company_id, owner_ids)`; `app`'s adapter calls the query. Fakes in finance's tests.

### D9. Migrations and production data

All additive. Versions are taken at build time, unique across every unreleased branch and after every `finance` migration on `main` and on open branches (ADR 0025 Delta 11 rule 1). Each starts with `SET LOCAL lock_timeout = '5s'`; each has a down that refuses while a row it would lose exists.

| Slice | Migration | Content | Touches existing rows? |
|---|---|---|---|
| S0-F | `<v>_add_shareholder_position` | the two tables of D8.2, their indexes and CHECKs | no: new tables only |
| M1 | `<v>_generalize_offsets` | `finance.offsets`: `ADD COLUMN purpose TEXT NOT NULL DEFAULT 'barter'` (catalog only), `reason`, `created_by`, `reversed_by`, `reversal_reason` (nullable), `ALTER COLUMN contract_id DROP NOT NULL`, `ALTER COLUMN sale_id DROP NOT NULL` (widening); `offsets_purpose_check CHECK (purpose IN ('barter','encontro','waiver'))` and `offsets_reason_check CHECK (reason IS NULL OR length(reason) BETWEEN 1 AND 200)` on the new columns, `NOT VALID`; **`offsets_purpose_shape`** `NOT VALID`: `(purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL) OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL AND reason IS NOT NULL AND created_by IS NOT NULL)` | **yes, one CHECK** over existing columns (Q-A) |
| M1 | `<v>_validate_offsets` | a `DO` block proving every existing row is `barter` with its contract and sale (raises otherwise), then `VALIDATE` the three | proof only |
| S-P | `<v>_add_intercompany_settlements` | `finance.intercompany_settlements` (D5.1, pairwise side CHECKs as `intercompany_payments`), `offsets.intercompany_settlement_id` (nullable FK, `NOT VALID` then validated), `offsets_purpose_check` widened **by content** with `intercompany_offset`, `intercompany_waiver`, and the shape CHECK widened with their branch (`intercompany_settlement_id IS NOT NULL`) | no: widening only |

- `finance.offsets` is not today a Delta 11 shared object; if another unreleased branch changes it, Delta 11 applies (content guards, both-orders test).
- No existing title, settlement, offset, transaction, purchase, withdrawal or balance changes in any slice (#128 AC-24, #131 AC-16, #126 AC-27). Every existing offset reads as `barter`.
- **Needs the user's explicit approval (Q-A):** `offsets_purpose_shape` is a CHECK added over existing rows (`backend/docs/production-data.md`); it is proven by the `DO` block. Without the approval, M1 ships without it and the shape is enforced in the domain only.
- Deploy: migrate first. Forward-fix only after the first non-barter offset (an old binary can't decode its purpose).

## Slices, owners, order

`finance` has one owner at a time; #121/#130 (ADR 0041) and #127 also need it, so the Maestro sequences `finance` across ADRs 0041 and 0042. Code starts only once `finance` is free (after #123 is in production, #128 D-9).

| # | Slice | Owner (`Owns:`) | Size | Depends on | Tier |
|---|---|---|---|---|---|
| D0-UX | S0 screen spec: "Financeiro › Posição dos sócios" (list, detail with the three blocks and the net), the reference-price dialog (owner), the title detail's "Pago em nome do sócio" action, badge and unmark dialog | ux-ui-designer | ½ day | this ADR | fast |
| D0-DBA | review D8.2, D9 (S0-F and M1) | Database Architect | ½ day | this ADR | top |
| D0-SEC | design review of D5.6 (AC-33 reopened), D8.1 (S0 exposure) | QA [Security] | ½ day | this ADR | top |
| D0-PO | N-1..N-5 below; `shareholder-accounts.md` S0 rules | product-owner | ½ day | this ADR | fast |
| **S0-I** | `find_negative_grain_balances` + test | backend-dev (`inventory`) | 2 h | none; **runs now, in parallel with S0-F** | fast |
| **S0-F** | D8: migration, entities (`ShareholderReferencePrice`, `ShareholderBillMark`), usecases, repositories, `shareholder_router`, the port method (trait + fakes), `GET /titles/{id}`'s field, audit, export files, purge, tests | backend-dev (`finance`) | 1 day | finance free | top (money, permissions) |
| **S0-A** | Integration: `OWNER_GRANTED_PERMISSIONS` (+2), the port adapter, mount `shareholder_router` behind `GrainMerchant`, `openapi.json`, `assistant-operations.txt` (2 `full_read`, 3 `closed`), `data_export` docs | backend-dev (Integration) | ½ day | S0-F and S0-I approved by backend-qa | fast |
| **S0-FE** | the S0 screens against the OpenAPI fragment with MSW | frontend-dev (feature `shareholders`) | 1 day | D0-UX; **starts before S0-A** | fast |
| S0-FA | Frontend integration: `schema.ts`, the menu entry (hidden without `shareholder_account:read`, grain merchant only), the two permission labels | frontend-dev (Integration) | 2 h | S0-A, S0-FE | fast |
| M1 | D1–D4 single-company: `generalize_offsets`, `Offset` purposes, `POST /offsets` (#126 `encontro`), `POST /waivers`, `POST /offsets/{id}/reverse`, D2.6–D2.7 guards, D3 reports, export, labels on settlements and titles; S0's `not_charged` from waivers | backend-dev (`finance`) | 2 days, as two 1-day branches (M1a mechanism + encontro; M1b waiver + reports) | S0-F merged; Q-A; #126 Q-16/17/18 (defaults otherwise) | top |
| S-P | D5: pair create/reverse, lock order, purge, audit; `GET /intercompany-positions` (D5.10) | backend-dev (`finance`) | 1½ days (position can be its own ½ day first) | M1; QA [Security] on D5; #131 Q-1, Q-6 (defaults otherwise) | top |
| S-L | #131 S1 one launch (D5.11) | backend-dev (`finance`) | 1 day | #131 Q-2, Q-3 | top |
| FE-M1, FE-P | the #126, "Não cobrar" and #131 screens | frontend-dev | per slice | designer specs; each backend slice's contract | fast |
| #128 S1+ | ADR addendum (D7), then slices | Architect, then backend-dev | — | the #128 questions | top |

**Shared changes to plan first** (one integration task, before or right after S0-F): `shared_kernel` `OWNER_GRANTED_PERMISSIONS`; `app` adapter for `StockDirectory::negative_grain_balances` and the `GrainMerchant` mount of `shareholder_router`; `openapi.json`; `backend/mcp/assistant-operations.txt`; `data_export/docs/contents-and-format.md`; frontend `src/lib/api/schema.ts`, the navigation and the permission labels. For M1/S-P later: `openapi.json`, `schema.ts`, the assistant list (`closed`), the export docs.

**In parallel now:** D0-UX, D0-DBA, D0-SEC, D0-PO and S0-I (no `finance` needed); S0-FE as soon as D0-UX is done (MSW on the fragment). Then S0-F → backend-qa + Code Reviewer (parallel) → S0-A → S0-FA → frontend-qa → QA [Security] on the whole of S0.

## Tests (each slice)

- **S0-F domain/usecase:** the value rounding (3.006,33 sc × R$ 60,00 = R$ 180.379,80; half up at the cent); net signs and "Zerado"; without a price (`reference_value` null, `grain_value_missing`); each excluded origin left out (salary payable; withdrawal, service statement, shortfall receivables); a manual receivable counted; a paid payable to him left out; the purchase breakdown; the marked bill's paid amount with interest and discount, an estorno lowering it, a waiver not counting; every refusal of D8.4 in order; the reference-price history (latest wins, old kept); 404 for a non-sócio, a former sócio, another company's sócio.
- **S0-F Postgres/API:** isolation between two companies (a mark, a price, a title of company B never in A's position, B's title id answering 404 on mark); the unique live mark under two concurrent marks (one 409); permissions (403 without read; mark needs post + `title:read`; price owner only); the `GrainMerchant` gate (404 on a farm, in S0-A); the audit records with `read_permission`; export rows; purge order; the AC-28 guarantee: after every S0 write, no title, settlement, transaction, stock or report figure changed.
- **S0-I:** only negative balances, only `Grain`, only the owners asked, the company's only.
- **M1:** every D2 rule; the barter untouched (its figures, its `DELETE /settlements/{id}`, its export label); reports split (`encontro_done`, `waived`); D2.7's blocks; the migration over a database with barter offsets (rows unchanged, CHECKs valid).
- **S-P:** the lock order (pair create vs payment reversal, two pair creates on one installment: one 409 or one `settlement_exceeds_installment`, never above the amount); a diverged mirror capping the pair; owner of one company only: 403; purge A then B, B then A, concurrently; both-companies audit; no other-company id in any answer or refusal.

## Risks

- **`finance` contention** with ADR 0041 and #127: S0 is small (1 day) and should go first, as the user ordered.
- **Production shape of Dr. Marco's records (pre-build check, read-only, by the Maestro through the SCVC assistant):** (1) whether the 23/09/2026 purchase's payable is open (S0 shows its open amount; if a fake bank payment was recorded for it, S0 shows it as paid, and that is a P-2 matter); (2) whether the bills paid for him are payables with settlements (markable) or outgoing lançamentos with no title (not markable in S0: Q-C).
- **Carlos's aporte** shows on S0 only once it is a ledger credit (S1) or if it exists as an open payable to him (P-2).
- **The stock snapshot** of D8.3 is read apart from finance's: a figure may move by one ticket between the two reads.
- **A member with `shareholder_account:read` sees** the sócio's titles and the bills marked for him without `title:read`: intended (owner-granted), flagged to QA [Security].
- **AC-33 reopened** for the pair only (D5.6): QA [Security] reviews before S-P.
- **Dr. Marco's conversion** stays blocked by #127 Q-6 (a) until the missing corn entries exist, and by P-1 in production; S0 covers the user's goal meanwhile.

## Questions for the user (through the Maestro)

- **Q-A (production data): may M1 add the CHECK `offsets_purpose_shape` over the existing barter offsets?** It narrows nothing that exists: a `DO` block proves every current row is a barter with its contract and sale before the CHECK is validated. | **Recommended: yes** (the database then refuses an encontro or waiver row missing its reason, or a barter row missing its contract) | Options: yes / no (the rule lives in the code only).
- **Q-B (= #127 Q-6, decides when Dr. Marco's corn can be posted, not S0): when the company's own stock lacks the sacas of a grain debt, may it be charged or waived?** | **Recommended: (a) refuse**, the same for sócios and producers; first record the missing corn entries (#127 AC-7, F1); if own stock is still short after that, decide then | Options: (a) refuse / (b) let the company's own stock go negative for a grain-debt charge or waiver only.
- **Q-C (S0's reach, only if the read-only check finds such bills): may a bill paid for the sócio that was booked as an outgoing lançamento (no conta a pagar) also be marked "Pago em nome do sócio"?** | **Recommended: yes**, with the same rules (a manual `Out` lançamento, not removed), as an additive column `transaction_id` on the marks; otherwise those bills never reach his position | Options: yes / no (only contas a pagar).

Defaults taken (no question; tell the user, cheap to change): a waiver of a single-company receivable and its reversal are **owner only** (D4.4); a two-company encontro or waiver and its reversal need an **owner of both** (#131 Q-1, Q-6 recommendations); S0 is for the **grain merchant** only (#128 Q-8).

## Notes for the PO (spec alignment, no user decision)

- **N-1 (#126):** the reversal is `POST /offsets/{id}/reverse` with the reason; `DELETE /settlements/{id}` stays the barter's. The "contrato" document widening (#126 Q-9) applies to settlements of an `encontro` offset only. The report fields are `encontro_done` and `encontro_paid` (D3).
- **N-2 (#128):** S0's AC-30 action lands with #127 S3 (D4.3); `not_charged` is in S0's answer from the start. New refusal texts of D8.4 marked "proposed". `ledger_balance` is `null` until S1.
- **N-3 (#127):** the waiver's reason is 1..200 characters (AC-12 says 500), aligned with every finance reason; the charge carries `grain_debt_charge` (D6); C-6 resolved by D6, own stock is its Q-6.
- **N-4 (#131):** AC-7/AC-8's "shared kind" is `offset` with the purposes `intercompany_offset`/`intercompany_waiver`; K-1 by D5.6, K-5 by D1, K-7 by D5.4, K-8 by D3.
- **N-5 (C-11):** each launching spec (quirera, #84's shortfall approval, #98) adds "Não cobrar" to its dialog as D4.2; automatic receivables use D4.1.

## Rejected

- A settlement kind `waiver` and a `finance.waivers` table (D1).
- One cross-company offset row with four settlements (it would make a company's row hold the other's ids; D5.1 keeps two same-company rows and a pair row, as ADR 0025 keeps the payment).
- The conversion as a ledger debit that moves no stock: the debt (a negative balance) and the ledger would both say he owes, so a later delivery would pay it twice.
- S0 storing a snapshot of the position: it would drift from the titles and the stock; it is computed at each read and stores only the price and the marks (AC-28).
- Reclassifying the marked bills in the books now (E-10, A-4).
