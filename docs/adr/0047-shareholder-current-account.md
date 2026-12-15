# ADR 0047: The sócio's current account (#128 S1 to S5): ledger, bills on his behalf, titles and grain into the ledger, history move

**Status:** **proposed (2026-12-15, America/Sao_Paulo)**, Software Architect (arch-socio). Track **Full** (money, bank movements, owner-only actions, personal data, new tables, a shared CHECK widened, a history move in production). Reviews needed: Database Architect (D4, D9), QA [Security] (D7, D8, D10), Code Reviewer on each slice; Software Architect owners of ADRs 0042, 0045 and 0046 fold the deltas of D12.
**Spec:** `docs/product/features/partner-current-account.md` (`agent/po-socio` @ `f7d0b18f`: decisions D-1..D-10, E-1..E-13, F-1..F-9, G-1..G-5, H-1..H-6; AC-1..AC-33; slices S0..S5). **Rules:** `backend/crates/finance/docs/shareholder-accounts.md` ("SA", same branch). **Backlog:** #128.
**User decisions in force (2026-12-15, through the Maestro):** sócios never pay storage, cleaning or drying fees, and the #123 switch "Retiradas de sócios sem taxa" is hidden from the screen with nothing deleted (Q-24 (sócio)); S1's old payables move into his account and leave the expense reports of the months they were paid in, only in months not closed, through a dry run and "pode aplicar" (Q-22 (sócio)); S1's opening corn is 0 sc, so no opening entry (Q-23 (sócio)); S1's debt is real and the Fazenda is his; S2's aporte is a debt of the company to him; money rows are append-only, a reversal is shown "Estornado" and nothing is deleted; a closed month locks the account up to its last closed month.
**Builds on:** ADR 0042 (on `main`: D1 no-bank settlement as an `offset` with a `purpose`, D2 rules, D4 "Não cobrar", D6 conversion = charge + ledger settlement, D7 extension points, D8 S0 built), its revision R (`agent/adr0042r`: D2.R `reversal`, "Estornado") and its #140 amendment (`agent/arch-alloc`: `not_charged` names, reason 10..200, owner-only); ADR 0045 (`agent/arch-close`: period keys, `PeriodTouch`, the closed horizon, triggers, writer catalog); ADR 0046 (`agent/arch-inventory`: grain debts, D3.7 the sócio conversion contract, R4/R5 a reversed charge's receivable "Estornado", P-1 conditional); ADR 0039 (#123 fee exemption, built); ADR 0025 (Delta 11 shared objects, lock order); ADR 0022 C4 (finance lock order); ADR 0004 (assistant classes).
**Supersedes:** ADR 0042 D7 ("extension points only") in full; D12 lists what each other ADR's owner folds.
**Route contracts:** [0047-shareholder-current-account.openapi.yaml](0047-shareholder-current-account.openapi.yaml).
**Privacy:** no production ids or figures beyond those the spec already carries. The sócios are labels: **S1** (the sócio of AC-24a: grain debt, purchase, loan, quirera) and **S2** (the sócio of AC-24b: the aporte).

## Context

Facts from `main` (`3c31c945`) and the branches named above:

1. S0 ("Posição do sócio", ADR 0042 D8) is built: `finance.shareholder_reference_prices`, `finance.shareholder_bill_marks`, `shareholder_router` behind `GrainMerchant`, permissions `shareholder_account:read` / `shareholder_account:post` (owner-granted, in `auth::ASSISTANT_NEVER_GRANTED`), two `full_read` reads and three `closed` writes in `backend/assistant-operations.txt`. Its `company_owes.ledger_balance` answers `null` "until #128 S1".
2. `finance.offsets` has no `purpose` on `main` yet; ADR 0042's M1-schema (`generalize_offsets`, `validate_offsets`, then revision R's `add_offsets_reversal_purpose`) is built on the finance lane under ADR 0037's order. `purpose = 'ledger'` is reserved by ADR 0042 D1.
3. `finance.transactions_origin_check` is a Delta 11 shared object (`intercompany`, `manual`, `settlement`, `transfer` on `main`; ADR 0024's `credit` on its branch). Removing a settlement (estorno da baixa) soft-deletes it and its transaction (as built).
4. ADR 0045 locks every finance write by `(company, month)` keys taken first (step −1), probes the **closed horizon** after the lock, and backs it with `SC001` triggers. A transaction row already takes its account's horizon through the transaction trigger.
5. ADR 0046 D3.7 fixes the conversion contract: an `inventory` transfer own stock → sócio, purpose `ShareholderDebtCharge`, action kind `shareholder_charge`, the whole open quantity, refused when own stock is short; `finance` posts the debit from the event. R4/R5: a reversed charge's receivable becomes "Estornado" (`reversal`, `grain_debt_charge_reversed`), never removed.
6. #123's exemption (ADR 0039) is built: `Settings::exempts_shareholder` = switch on **and** partner in `shareholder_ids`; the switch is in `GET/PATCH /finance/settings`.

## D1. Boundaries

| Concern | Module | Why |
|---|---|---|
| The ledger, its entries, balance, statement, cash entries, bills on his behalf, titles settled against the ledger, the credit of his grain sale, the conversion's debit, the history move | `finance` | every money row it touches (titles, settlements, offsets, transactions, accounts) is `finance`'s; one transaction per write, no event between |
| The grain debt, its waiver ("Não cobrar"), the conversion's stock transfer | `inventory` (ADR 0046) | the balance and the own-stock rule live there; `finance` follows `MovementRegistered` |
| Who is a sócio | `finance` Settings `shareholder_ids` | read by `inventory` through `ShareholderDirectory` (ADR 0046 D3.10) |
| Names of partners and members | `party` through the existing ports | — |
| Month locks | `finance` (ADR 0045) | the ledger is a `finance` table, so it uses `finance`'s own lock path, no port |

No module depends on another; the only cross-module traffic is the existing `MovementRegistered` (payload grows by ADR 0046 only) and two new port reads (D6.5). No new event type.

## D2. The ledger: one table, the balance computed

**Entity `ShareholderEntry`** (pt-BR "lançamento da conta corrente"); there is **no** `ShareholderAccount` table: a sócio's ledger is the set of his entries in the company, "born with its first entry" (SA). The list of ledgers is the current sócios plus every partner with at least one entry (a former sócio keeps his, AC-11). Rejected: a head row per sócio with a stored balance (a stored balance can drift; the spec says computed, never stored).

| Field | Type | Rule |
|---|---|---|
| id | `Uuid` v7 | |
| company_id, partner_id | `Uuid` | the sócio; no FK to `party` (boundary rule 3) |
| kind | `ShareholderEntryKind` | D2.1 |
| direction | `credit` \| `debit` | credit: the company owes him more; debit: he owes it more |
| amount | `i64` cents | > 0, under the money cap |
| occurred_on | `NaiveDate` (Brasília) | ≤ today; not under the ledger horizon (D5); for an entry that moves an account, not before the account's `opening_on` |
| description | `Option<String>` | trimmed, 1..200, no control character; the screen shows the kind label, then the description |
| transaction_id | `Option<Uuid>` | the `finance.transactions` row the entry created (cash kinds and their reversals) or linked (history kind, S5) |
| settlement_id | `Option<Uuid>` | the bill's settlement that caused it (`on_behalf_payment`) |
| offset_id | `Option<Uuid>` | the `purpose = 'ledger'` offset that settled a title against the ledger (D4) |
| history_source | `Option<{ kind: title \| transaction \| settlement \| none, id }>` | S5 only (D9) |
| reversal_of | `Option<Uuid>` | the reversed entry, for kind `reversal` |
| reason | `Option<String>` | a reversal's reason, required there, 10..200 (#140's rule and text) |
| created_by | `Option<Uuid>` | the member; `NULL` only for entries the system posts from an event (D6.4, D8.3) |
| created_at | `DateTime<Utc>` | |

### D2.1 Kinds

| `kind` | pt-BR | Direction | Money moves | Created by | Origin column |
|---|---|---|---|---|---|
| `aporte` | Aporte | credit | `In` on a live account | `POST …/entries` | `transaction_id` (new, origin `shareholder_ledger`) |
| `shareholder_draw` | Retirada de sócio | debit | `Out` | `POST …/entries` | `transaction_id` (new) |
| `cash_settlement` | Acerto em dinheiro | credit (`In`, received from him) or debit (`Out`, paid to him) | yes | `POST …/entries` | `transaction_id` (new) |
| `on_behalf_payment` | Pagamento por conta do sócio | debit | none of its own (the bill's payment moved the account) | the settlement of a bill on his behalf (D3) | `settlement_id` |
| `title_settlement` | Baixa contra a conta corrente | credit (a payable to him) or debit (a receivable from him) | no | `POST /titles/{id}/shareholder-settlement` (D4.2) | `offset_id` |
| `grain_sale` | Venda de grão do sócio | credit | no | the pricing of his purchase (D4.3) | `offset_id` |
| `grain_debt_charge` | Dívida de grão cobrada | debit | no | the conversion's event (D6.4) | `offset_id` |
| `history` | Lançamento do histórico | either | no new movement | the S5 apply command only (D9) | `history_source`, and `transaction_id` when the source is a transaction |
| `reversal` | Estorno | opposite of the reversed one | the reversed cash entry's opposite transaction, if any | D2.3 | `reversal_of` (+ `transaction_id` for a cash reversal, `settlement_id`/`offset_id` mirrored for traceability) |

Code never uses the bare word "withdrawal" for money (it is the grain `Withdrawal`): `shareholder_draw`; every text says "Retirada de sócio" in full (Q-14).

### D2.2 Balance and reads

- **Balance** = Σ credits − Σ debits over **every** entry, reversals included (a reversal cancels its original, so this equals "credits minus debits not reversed", AC-2). Computed in `i128` with checked sums, converted to `i64` checked; an overflow answers 422 `invalid` (as ADR 0042 D8 L-4). Shown "A favor de {sócio}: R$ x" (> 0), "A favor da empresa: R$ x" (< 0), "Zerado".
- **Statement** (AC-10): `opening_balance` = the balance of entries with `occurred_on < from`; entries of `[from, to]` ordered `(occurred_on, created_at, id)`, each with `running_balance`; `closing_balance`. Each entry answers `reversed: { entry_id, occurred_on, reason, by_name } | null` and, for a reversal, `reversal_of`; the screen shows the original "Estornado" (never hidden).
- **Position (S0)** fills `company_owes.ledger_balance` with the signed balance: positive adds to `company_owes.total`, negative adds its absolute value to `shareholder_owes.total` (ADR 0042 D8.3 item 1 read with this rule). Titles settled against the ledger are no longer open, a bill moved by S5 is unmarked (D9.4), and a converted grain debt is no longer negative, so nothing is counted twice (invariant SL-15).

### D2.3 Reversal (AC-8, Q-5)

`POST /shareholder-entries/{id}/reverse` `{ reason, occurred_on?, version }` (`version` = the count of entries of that sócio the client read, D8.2). One commit:
- refused when the entry is a `reversal` (`shareholder_entry_is_reversal`, "Um estorno não pode ser estornado.", proposed) or already reversed (409 `shareholder_entry_already_reversed`, "Este lançamento já foi estornado."; also the unique index under a race);
- `occurred_on` defaults to today (Brasília); not under the ledger horizon, nor under the account's horizon for a cash entry (D5);
- **cash kinds:** a new opposite `Transaction` (origin `shareholder_ledger`, the same account, `occurred_on` of the reversal), never a removal of the original transaction (append-only, and a closed month's balance never moves);
- **`title_settlement` and `history`:** the `ledger` offset is reversed (D4.4) in the same commit; the title reopens;
- **`on_behalf_payment`, `grain_sale`, `grain_debt_charge`:** not through this route: 422 `shareholder_entry_reverse_at_origin` ("Estorne pela operação de origem: {a baixa da conta | a compra | a cobrança da dívida de grão}.", proposed). Their origin's undo posts the reversal (D3.3, D4.3, D6.4);
- writes the `reversal` entry (same amount, opposite direction, `reversal_of`, `reason`, its own date).

No entry is ever updated or deleted, not even a typing mistake (Q-5): reversal plus a new entry.

## D3. Pagamento por conta do sócio (S2; AC-12 to AC-14, AC-31)

### D3.1 Registration

`POST /titles` (manual payable) gains an optional `shareholder: { partner_id, charge: true } | { partner_id, charge: false, reason }`.
- Who: as `title:create` **plus** `shareholder_account:post` (owner always). Without it: 403 with the body unread.
- The partner is a current sócio (422 `not_a_shareholder`); a former sócio is refused (AC-11).
- `charge: true`: the title's category is the system category **"Por conta de sócio"** (system key `shareholder_on_behalf`, kind expense, created lazily like `Impostos retidos`, `categories-and-report.md`); a `category_id` other than it answers `invalid` on `category_id` ("Uma conta por conta do sócio usa a categoria «Por conta de sócio».", proposed). A `planting_id` (talhão) is refused (`invalid`, "Uma conta por conta do sócio não é custo de talhão.", proposed).
- `charge: false` ("Não cobrar", AC-31): the title keeps the category the user chose and is an ordinary company expense; the decision is stored with the reason (10..200, #140's text "Escreva o motivo para não cobrar (pelo menos 10 caracteres)."). **Owner only** (ADR 0042 D4.4): a non-owner with `charge: false` gets 403 and **nothing is written, not even the title** (ADR 0042 D4.2 M-1).
- Only the manual payable register takes the field in this ADR; titles from a fiscal note (ADR 0018) and the assistant's `finance_title_register` refuse it (`invalid` on `shareholder`, "Lance a conta por conta do sócio na tela.", proposed) until an enricher slice opens it (D8.3).

Stored in **`finance.shareholder_bill_links`** (insert-only, D4.1 of this ADR's migrations): one live link per title. Rejected: a nullable column on `finance.titles` (data of one kind of title only belongs in its own table, `database.md`).

### D3.2 Payment → debit

In the same commit as `settlement register` on a title with a live link `charge = true`, for kinds `payment` and `intercompany` (and an `encontro` offset of #126 once built): one `on_behalf_payment` entry, debit, amount = `amount + interest − discount` of that settlement, `occurred_on` = `settled_on`, `settlement_id` set. Each partial payment debits what it paid; an unpaid bill debits nothing (Q-2). A "Não cobrar" (`not_charged`) or "Perdoado pelo credor" settlement on the bill debits nothing. The permission is the settlement's own (`settlement:create`): the decision to charge the sócio was taken at registration.

### D3.3 Undo and corrections

- **Estorno da baixa** (`DELETE /settlements/{id}`, as built: the settlement and its transaction soft-deleted): the same commit posts the `reversal` of its `on_behalf_payment` entry, dated today (Brasília) or, if that month is under the ledger horizon, refused with `period_closed` (a member's action, ADR 0042 D2.R 2).
- **Correction in place** (`PATCH /settlements/{id}`, ADR 0022) on a settlement with a live `on_behalf_payment`: 422 `settlement_in_shareholder_account` ("Esta baixa lançou na conta corrente do sócio: estorne a baixa e lance de novo.", proposed). Reason: the ledger is reversal-only (Q-5); a silent amount change under a debit would break SL-8.
- **Title edits:** `category_id` and `planting_id` changes refused while a live link exists (`title_category_shareholder`, proposed text "A categoria de uma conta por conta do sócio não muda."); removing an unpaid title ends its link in the same commit (`ended_reason` "Conta removida"); the "Por conta de sócio" category can't be picked by hand on any other title (`system_category`).
- **Undo "Não cobrar" on a bill** ("a new launch, never an edit"): `POST /shareholder-bill-links/{id}/end` `{ reason }` then a new link `charge: true` in the same request (`POST /titles/{id}/shareholder-bill` `{ partner_id, charge: true, reason }`, owner only), allowed **only while the title has no live settlement** (422 `shareholder_bill_paid`, "Esta conta já foi paga sem cobrar do sócio; a decisão fica como está.", proposed). After a payment, the past expense stays the company's (reports of a paid month never move from here).
- **Mark (S0) vs link:** a title with a live link can't be marked "Pago em nome do sócio" (409 `shareholder_bill_already_in_account`, "Esta conta já está na conta corrente do sócio.", proposed) and a marked title can't take a link; S5 is the only path from mark to link (D9.4).

### D3.4 Reports (AC-13)

The category report and the expense report leave out every title of system key `shareholder_on_behalf` with every amount of its titles, exactly as the inter-company categories (`categories-and-report.md`, `expense-report.md`). A bill with `charge: false` keeps its own category and stays in both.

## D4. Titles and grain into the ledger: the `ledger` offset (S3, S4; AC-16, AC-20, AC-32)

ADR 0042's single mechanism: a title settled against the ledger is **one `finance.offsets` row, `purpose = 'ledger'`**, its settlements of kind `offset` (no account, no transaction, interest = discount = 0), and **exactly one** ledger entry pointing to it (`offset_id`). The link is stored on the entry only (`database.md`: one side); ADR 0042 D7's `offsets.ledger_entry_id` column is **withdrawn**.

### D4.1 Rules (ADR 0042 D2 applied to `ledger`)

1. No money moves (D2.1). 2. Amount > 0, capped, ≤ the installment's open amount (`settlement_exceeds_installment`). 3. `settled_on` = the entry's `occurred_on`, ≤ today, not under the ledger horizon. 4. `reason`: a fixed system text per entry kind ("Baixa contra a conta corrente", "Venda de grão do sócio", "Dívida de grão cobrada", "Lançamento do histórico"); the member's text goes to the entry's `description`. 5. Never edited (`settlement_is_offset`). 6. Reversed only through the entry (D2.3) or its origin (D4.3, D6.4): `POST /offsets/{id}/reverse` and `DELETE /settlements/{id}` on a `ledger` offset answer 422 `offset_is_shareholder_ledger` ("Esta baixa é da conta corrente de um sócio: estorne pela conta corrente.", proposed). 8. Excluded titles: `employee_payment` ("Salários não entram no acerto do sócio.", `shareholder_bill_salary`), `monthly_withholding`, the inter-company origins (`offset_title_intercompany`), payroll titles, a retired (`title_reversed`) title. 9. Audit with the entry (D10). 11. Titles locked in id order.
- **D2.7 exception (automatic ledger offsets).** A `ledger` offset created by the system (kinds `grain_sale`, `grain_debt_charge`) never blocks undoing its origin: the origin's undo reverses it first, in the same commit, as ADR 0042 D2.R 5 does for `reversal`. A `title_settlement` or `history` offset keeps D2.7: undoing the title's operation answers 422 "Estorne a baixa contra a conta corrente primeiro." (proposed).
- **Commit invariant (database).** A deferred constraint trigger checks at commit, for every `ledger` offset touched: Σ amount of its live settlements = the amount of its entry, exactly one non-reversal entry points to it, and the offset is removed iff that entry is reversed (SL-9).

### D4.2 "Baixar contra a conta corrente" (AC-32, Q-13)

`POST /titles/{id}/shareholder-settlement` `{ installment_number, amount, occurred_on, description?, version }`.
- Who: owner, or `shareholder_account:read` + `shareholder_account:post` + `settlement:create`. Integration key 403.
- Checks, in order, all before any write: permission (403) → body (`invalid`) → title of the company, not removed (404) → D4.1 item 8 exclusions → the title's `partner_id` is a current sócio (422 `not_a_shareholder`; the title must name him; a former sócio is refused, AC-11) → `PeriodGuard` pre-check (D5) → lock (period keys, then the title `FOR UPDATE`), `version` (409) → amount ≤ open (422).
- Writes: the offset (`purpose = 'ledger'`), one settlement, the entry `title_settlement` (credit for a payable, debit for a receivable). One title and installment per request, never automatic.
- Reverse: D2.3 on the entry (reopens the installment).

### D4.3 The sócio's grain sold to the company (S4; AC-20, AC-20a; Q-10, Q-11, F-2)

- **When:** in the commit that creates a purchase's **payable** (the purchase priced: at the movement, at the Settings repricing of `Pending`, at a fixation, at a contract pricing), if the producer is in `shareholder_ids` **at that moment**: the payable is created as for any purchase (net of the withholdings registered, F-2's rule applied by `withholdings` itself) and, in the same commit, fully settled by a `ledger` offset and a `grain_sale` credit of the payable's amount. `occurred_on` = the payable's issue date, or, when that month is under the ledger horizon, the first open month's first day, the reason text gaining " (mês fechado: lançado em dd/mm/aaaa)" (ADR 0042 D2.R 2's event rule: pricing is often an event, never refused).
- **Nothing else changes:** stock, harvest position, the purchase's figures and withholdings are those of any purchase; the payable is "Quitado" by a no-bank settlement, so receiving capacity's "A pagar a produtores" drops by it and "Caixa" doesn't move.
- **Undo of the purchase** (ticket reversal event, cancel, revaluation paths that today refuse a settled payable): the undo reverses the `ledger` offset and posts the `reversal` entry first, then proceeds exactly as for an unsettled payable. Paths that today refuse a **paid** purchase still refuse it when the payable has a `title_settlement` or a cash payment besides.
- **A purchase priced before S4 ships** keeps its payable as is: S4 is a rule forward (`production-data.md`). Existing payables of a sócio go through D4.2 by hand or S5.
- **AC-20a "S/ Nota":** depends on A-7 being written in `withholdings` (spec C-13; ADR 0043 D7.5 designs it). S4 uses whatever net the purchase has; it adds no sócio rule to withholdings.

### D4.4 Reversing a `ledger` offset

Marks the offset and its settlements removed (`deleted_at`, `reversed_by` = the member or the event's `actor_user_id`, `reversal_reason` = the entry reversal's reason or the system text), the installment reopens, in the same commit as the `reversal` entry. Never a hard delete.

## D5. Period close: the ledger is locked up to the last closed month

User rule: **a closed month locks the account up to its last closed month.** For the ledger (which has no bank account of its own) the lock is the company's month close:

- **Ledger horizon:** an entry (and any `ledger` offset) dated on or before the last day of the company's **last live closed month** (`finance.month_closes`, `reopened_at IS NULL`) is refused with 422 `period_closed` (`scope = shareholder_ledger`, "O período está fechado até {mm/aaaa}. Lance com uma data depois do último mês fechado.", proposed). With ADR 0045's contiguous closes (Q-7) and Q-31 (a), this equals "every closed month and every month before it".
- **Race-free (decision 6).** The writer takes `share_periods` on **every month from its entry month to the current month** (Brasília), sorted as strings (ADR 0045 D1, step −1), then probes `EXISTS (SELECT 1 FROM finance.month_closes WHERE company_id = $1 AND month >= date_trunc('month', $2) AND reopened_at IS NULL)`. Any closer of a month that could put the entry under the horizon holds that month's exclusive key, so the two serialize. The number of keys is the months between the entry and today (an entry under the horizon is refused anyway; a typical entry takes 1 or 2). No change to ADR 0045's closer.
- **Through `PeriodTouch`:** the use case adds one `PeriodTouch { company_id, month, account_id: None }` per month of that range; `PgUnitOfWork::commit` gains the ledger probe for touches flagged `ledger: true` (a field added to `PeriodTouch`, default `false`; ADR 0045's owner folds it). A cash entry's transaction additionally meets the account horizon through ADR 0045's transaction trigger.
- **Backstop:** `finance.shareholder_ledger_entries` `BEFORE INSERT` trigger runs the same probe and raises `SC001` (`shareholder_ledger:<yyyy-mm>`); the `ledger` offset's settlements are covered by the entry (D4.1 commit invariant).
- **Reopen.** A month reopened alone ("Reabrir mês") lowers the ledger horizon for that month: the ledger has no account close that would keep it locked. Recorded as a decision (D-A4).
- **Events never refused:** D4.3 and D6.4 move the date to the first open month (ADR 0042 D2.R 2). Member actions are refused.
- **Writer catalog** (ADR 0045 R2.10): every writer of `shareholder_ledger_entries` (D2.1's "Created by" column) goes into `crates/finance/docs/period-close.md` with its refusal test.

## D6. Grain debt into R$ (S3; AC-15 to AC-19, AC-30, AC-31, AC-33; H-5, P-1)

### D6.1 One mechanism (ADR 0042 D6 + ADR 0046 D3.7)

The conversion **is** #127's charge for a sócio: `inventory` moves the whole open quantity of one product and harvest from the company's own stock to the sócio (purpose `ShareholderDebtCharge`, action `shareholder_charge`, `price_per_sack` typed), so the grain debt closes and physical stock adds up; `finance`, on that `MovementRegistered`, creates the `Sale` priced at `p` with no markup and its receivable (ADR 0046 G3a's typed-price branch, `sales.grain_debt_action_id` set), and, **in the same commit**, settles the receivable with a `ledger` offset and posts the `grain_debt_charge` debit = `round_half_up(quantity_grams × price_per_sack / 60_000)` (AC-17). Rejected: a ledger debit with no stock movement (the debt would stay negative in `inventory`, or `inventory` would need a "closed without movement" state that breaks D3.6 of ADR 0046 and the stock total), and a debit with no sale (P-1's reading: delivering company corn to the sócio is a sale).

### D6.2 Routes (`inventory`, owner only, built in S3)

- `POST /grain-debts/shareholder-charge/preview` (writes nothing) and `POST /grain-debts/shareholder-charge`, body `{ owner_id, product_id, harvest_id, price_per_sack, occurred_on, expected_open_quantity }`, the register adds `preview_token` (HMAC as ADR 0046 D3.4, own HKDF label `grain-debt-shareholder-charge-preview`, 15 min). No `quantity` field: always the whole open quantity (Q-1).
- Checks: `require_user`, owner (403, body unread) → body → partner is a **current** sócio (`ShareholderDirectory`; 422 `not_a_shareholder`; AC-11 refuses a former one) → product `Grain` and not residue (ADR 0046 R7.3: quirera answers `residue_debt_grain_only`, "A quirera é cobrada em grão, nunca em dinheiro.") → under the lock: open quantity = `expected_open_quantity` (409 `grain_debt_changed`, AC-16's text "A dívida de grão mudou desde a prévia. Confira e confirme de novo.") → own stock of the same product and harvest ≥ the open quantity (`insufficient_stock`, ADR 0046 D4, pending H-5's outcome, D6.3) → the ledger horizon for `occurred_on` (pre-check through the new port, D6.5).
- **Preview answer** (AC-15): the debt (product, harvest, open sacas), the price (the S0 reference price prefilled by the screen), the value, `own_balance_before/after`, `own_stock_sufficient`, the sócio's ledger balance now and after (`ShareholderLedgerDirectory`, D6.5), and the token.
- **"Não cobrar"** in the same dialog (AC-31) is ADR 0046 D3.4's waive of that debt (the company's loss), never a new mechanism (ADR 0042 D4.3).
- **Reverse:** `POST /grain-debts/shareholder-charges/{action_id}/reverse` `{ reason }`, owner only, reason 10..200: the `Reversal` transfer (the sócio line `Always`, ADR 0046 D3.8). Pre-check through `SaleDirectory::charge_title_state`: any live settlement on the receivable **other than its own `ledger` offset or a `reversal`** → 422 `grain_debt_charge_has_settlements`. The generic `POST /movements/{id}/reverse` on it answers `movement_not_reversible` (`use_grain_debt_route`).

### D6.3 Production gates (H-5, P-1)

- **Simulation first (H-5).** Slice S3-P ships the **preview only**. With it, DevOps runs the preview for S1's real corn debt in production (read-only: a preview writes nothing; the token is discarded) and reports `own_stock_sufficient` and the figures to the user privately. If it is `false` because the corn already left physically, the own-stock rule **goes back to the user** (question Q-26 (sócio), prepared below) before S3-R is built.
- **P-1 (sócio).** The register route is built in S3-R but answers 422 `shareholder_conversion_unavailable` ("A cobrança da dívida de sócio em R$ ainda não está liberada.", proposed) while the `app` setting `SHAREHOLDER_CONVERSION_ENABLED` is off (default off). DevOps turns it on only after the accountant's P-1 answer and the user's go; nothing in production is posted before.
- Until then S0 shows the reference value only (AC-19).

### D6.4 `finance` on the events

- **Charge event** (`Transfer`, purpose `ShareholderDebtCharge`, `grain_debt_action_id`, `price_per_sack`, `actor_user_id`): Sale + receivable (G3a) + `ledger` offset + `grain_debt_charge` entry (`created_by` = `actor_user_id`), one commit; idempotent through the inbox and `sales.grain_debt_action_id`. Date: the movement's business date, moved to the first open month if under the ledger horizon (D5). The sócio check is the route's (an event is never refused); a sócio removed between the route and the event still gets the debit (the owner decided it).
- **Reversal event:** the `ledger` offset reversed and the `reversal` entry posted, then the receivable's full `reversal` with `reason_code = 'grain_debt_charge_reversed'` (ADR 0046 R4.2 1, "Estornado"), the sale `Canceled`, one commit. A late extra settlement (the race of ADR 0046 R4.2 3) leaves the title as is, the sale `Reverted`, and the R2 worklist entry; the ledger reversal still happens.

### D6.5 New port reads

| Port (consumer) | Method | `app` implements with |
|---|---|---|
| `ShareholderLedgerDirectory` (`inventory`) | `balance(company_id, partner_id) -> i64`; `horizon(company_id) -> Option<NaiveDate>` | new `finance::find_shareholder_balance`, `finance::find_closed_horizon` |
| `StockDirectory::negative_partner_balances` (`finance`) | already designed by #140 A5 / N6 | the quirera line of S0 (AC-33) |

### D6.6 Quirera and other residues (G-3, H-6, AC-33)

Owed in grain only: S0 and the statement header show "Quirera devida: {sc} sc", outside every R$ sum; no conversion (D6.2 refuses residue); "Não cobrar" per balance is ADR 0046 D3.4 as decided by R7-Q1 (a) (from the company's own residue stock, after S5 and DF-7). Paid in grain by a delivery of the residue product (ADR 0046 R7.4). This ADR adds nothing in `inventory` for it.

## D7. Fees: sócios exempt always (G-4, H-3, AC-33)

- `Settings::exempts_shareholder(partner_id)` becomes `partner_id ∈ shareholder_ids`, **ignoring** `shareholder_withdrawals_fee_free`. A rule forward: withdrawals created from the release on; existing withdrawals and fee receivables never change (E-9: the office waives them one by one with #140's "Não cobrar").
- The switch stays in the database and in `GET/PATCH /finance/settings` unchanged (no contract break, nothing dropped); the **Settings screen hides it** (frontend). `configuracoes.csv` keeps its column.
- Storage fees: not defined anywhere (`inventory` Pending item 1); when defined, the sócio exemption goes there.
- Amends ADR 0039 D1/D4 (D12).

## D8. Contracts: routes, permissions, assistant classes

All routes live in `shareholder_router` (`GrainMerchant` gate: a farm gets 404, AC-23), except the additions to existing `finance` and `inventory` routes. Bodies `deny_unknown_fields`; texts trimmed; money in cents, quantities in grams. Full shapes: the OpenAPI fragment.

### D8.1 Routes

| Route | `operationId` | Who | Slice |
|---|---|---|---|
| `GET /shareholder-accounts` | `finance_shareholder_account_list` | owner or `shareholder_account:read` | S1-B |
| `GET /shareholder-accounts/{partner_id}/statement?from=&to=&page=&per_page=` | `finance_shareholder_statement_get` | same | S1-B |
| `GET /shareholder-entries/{id}` | `finance_shareholder_entry_get` | same | S1-B |
| `POST /shareholder-accounts/{partner_id}/entries` (`aporte`, `shareholder_draw`, `cash_settlement`) | `finance_shareholder_entry_register` | owner, or `shareholder_account:post` + `shareholder_account:read` | S1-B |
| `POST /shareholder-entries/{id}/reverse` | `finance_shareholder_entry_reverse` | as register; a `history` entry: owner only | S1-B |
| `POST /titles` + `shareholder` | `finance_title_register` (existing) | + `shareholder_account:post`; `charge: false` owner only | S2 |
| `POST /titles/{id}/shareholder-bill` / `POST /shareholder-bill-links/{id}/end` | `finance_shareholder_bill_link_register` / `_end` | owner (D3.3) | S2 |
| `POST /titles/{id}/shareholder-settlement` | `finance_shareholder_title_settle` | owner, or `shareholder_account:read` + `:post` + `settlement:create` | S4-T |
| `POST /grain-debts/shareholder-charge/preview` | `inventory_grain_debt_shareholder_charge_preview` | owner | S3-P |
| `POST /grain-debts/shareholder-charge` | `inventory_grain_debt_shareholder_charge` | owner | S3-R |
| `POST /grain-debts/shareholder-charges/{action_id}/reverse` | `inventory_grain_debt_shareholder_charge_reverse` | owner | S3-R |

- `{partner_id}` on the reads: a current sócio or a partner with entries in the company; anything else 404 (no oracle). Writes for a non-sócio: 422 `not_a_shareholder` ("Só um sócio cadastrado nas configurações tem conta corrente."); for a former sócio, every kind but `cash_settlement` and reversals: the same 422 (AC-11).
- `GET /titles/{id}` gains `shareholder_bill: { link_id, partner_id, partner_name, charge, reason } | null` (filled for an owner or `shareholder_account:read`, `null` otherwise, as ADR 0042 D8.4's `shareholder_mark`). `GET /settlements/{id}` and `GET /transactions/{id}` gain `shareholder_entry_id` under the same rule.
- **Transactions of origin `shareholder_ledger`** and transactions linked by a `history` entry: `PATCH`, `DELETE /transactions/{id}` and their correction answer 422 `transaction_is_shareholder_ledger` (AC-7: "Este lançamento é da conta corrente de um sócio: estorne pela conta corrente.").
- **Statement export (AC-10, Q-7):** CSV and PDF are built **in the browser** from the statement JSON (and the S0 JSON), no download route: nothing new for the assistant to classify, no file stored. The designer fixes the layout. `export_company` gains `socios_conta_corrente.csv` (every entry, reversed and reversals included, with origin ids) and `socios_contas_por_conta.csv` (every bill link, ended ones included).

### D8.2 Concurrency

- Entry register: period keys (D5) → the account row `FOR SHARE` (transaction trigger, ADR 0045 R2.1) → insert transaction and entry. No sócio-level lock: entries of one sócio don't constrain each other (no limit, Q-4).
- Reverse: period keys → the entry row `FOR UPDATE` → its title(s) by id (offset kinds) → inserts. The unique index `(reversal_of)` makes a second concurrent reversal fail (409).
- `version` on reverse is optimistic UI protection only (the entry count the client read for that sócio; a mismatch → 409 `conflict`, "A conta corrente mudou. Atualize e tente de novo."); correctness comes from the locks.
- Lock order extends ADR 0045 step −1 → ADR 0022 C4 (accounts → titles by id → offsets → inserts); the entry row lock sits before the titles. No path takes a title and then an entry.

### D8.3 Assistant (AC-21; ADR 0004 classes)

`shareholder_account:*` stays in `ASSISTANT_NEVER_GRANTED`: only a `full` connection whose member holds the permission reaches anything below.

| `operationId` | Class | Label (pt-BR) | Becomes |
|---|---|---|---|
| `finance_shareholder_account_list` | `full_read` | Listar contas correntes de sócios | — |
| `finance_shareholder_statement_get` | `full_read` | Consultar extrato da conta corrente do sócio | — |
| `finance_shareholder_entry_get` | `full_read` | Consultar lançamento da conta corrente do sócio | — |
| `finance_shareholder_entry_register` | `closed` | Lançar na conta corrente do sócio | `write_s` in S1-A, with its enricher (sócio name, kind in full "Retirada de sócio", account name, amount, date, balance before and after); alone in its confirmation |
| `finance_shareholder_entry_reverse` | `closed` | Estornar lançamento da conta corrente do sócio | `write_s` in S1-A (the entry shown, reason, balance after); a `history` entry stays refused for the assistant (owner on screen) |
| `finance_shareholder_title_settle` | `closed` | Baixar conta contra a conta corrente do sócio | `write_s` in S4-A (title, partner, installment, amount, balance after) |
| `finance_shareholder_bill_link_register`, `_end` | `closed` | Marcar conta por conta do sócio / Encerrar marcação por conta do sócio | stays `closed` (owner decisions) |
| `finance_title_register` with `shareholder` | the operation's class is unchanged (`write_pt`) | — | the API refuses the field from any assistant caller (D3.1) until an enricher slice |
| `finance_settlement_register` on a bill with a live charged link | unchanged (`write_s`) | — | the settlement enricher gains the line "Debita a conta corrente de {sócio}: R$ x" in S2-A; until then the API refuses an assistant settlement on such a bill (422 `invalid`, "Dê baixa desta conta na tela.", proposed) |
| `inventory_grain_debt_shareholder_charge_preview` | `full_read` (allow-listed POST, `preview_token: null` for the assistant, as ADR 0046 D8.3) | Prévia da cobrança da dívida de grão do sócio | — |
| `inventory_grain_debt_shareholder_charge`, `_reverse` | `closed` | Cobrar dívida de grão do sócio em R$ / Estornar cobrança da dívida de grão do sócio | stay `closed` (owner, money, P-1) |

The MCP privacy filter drops every `balance_after` field; the statement's field is named **`running_balance`** and carries no payroll (`employee_payment` titles never enter the ledger), so it is allowed: the developer of S1-A adds `running_balance` to the filter's allow-list with a test that a statement never holds a payroll id.

## D9. History move (S5; AC-24, AC-24a, AC-24b; F-3, F-5, G-1..G-5, H-1, H-2, H-4)

Nothing existing is edited or deleted; past records move by **new rows** (offsets, entries, links, a category change on the bills H-1 approved), through a **dry run** and an **apply** that runs only after the user's "pode aplicar" on a named dry run.

### D9.1 Dry run (`docs/ops/checks/shareholder-history-dry-run.sql`)

Read-only, run exactly as ADR 0043 §12.7 (role `scvc_dryrun`, `BEGIN TRANSACTION READ ONLY`, ids as psql variables from the private ops note, output `0600` outside the repository, never committed). Per company and sócio it lists:

| Id | Check |
|---|---|
| SH-0 | fingerprints before: every account's balance and statement hash; the expense report and category report totals per month of 2026; S1's grain balances; the count and Σ of titles, settlements, transactions, offsets |
| SH-1 | S1's 23/09/2026 purchase payable (AC-24a): open, or settled (by which settlement and account); what the apply will post: a `history` credit through a `ledger` offset of its open amount; a payable found settled on an account is listed with "estorno da baixa needed" and is **never** reversed unless the user approves that line |
| SH-2 | the loan (G-5): every record found for it (company, titles, settlements, transactions, inter-company payments), and what the apply will post: a `history` debit per record of **this** company; records found in another company are listed and not posted (Q-27 (sócio)) |
| SH-3 | each S0 mark of S1: the bill, its live settlements by month, the `on_behalf_payment` debits each will post, the month's state (open/closed); per open month the expense report and category report totals **before and after** the re-categorization (H-1); a bill in a closed month: listed, its category unchanged (Q-28 (sócio)) |
| SH-4 | double counting: any record of SH-2 that is also a marked bill of SH-3, or the same settlement/transaction twice; must be 0 |
| SH-5 | S1's grain: the corn balance (opening corn 0 sc, H-2: "Saldo inicial: 0 sc, nada a lançar"), its reference value at the stored reference price, and the conversion's status (waits for P-1 and H-5; not posted by S5); the quirera owed in sacas (AC-33) |
| SH-6 | S2's aporte (AC-24b, Q-25 (sócio)): the record found (a transaction `In`, or a title), and the `history` credit **linked to it** that the apply will post; never a second `In` |
| SH-7 | the resulting balance of each sócio in R$ and the sacas owed apart |

### D9.2 Apply (ops command, slice S5-A)

`app` ops command `ops shareholder-history-apply --company … --run-id … --member …` calling one `finance` use case `ApplyShareholderHistory` (owner as actor), never raw SQL. It takes the **list approved by the user** (the dry run's output ids, passed as a private file), re-reads every item under the locks, refuses the whole run if anything differs from the approved list (fingerprint per item), and in **one commit per sócio**:
1. SH-1: (only if approved) estorno da baixa of the account settlement; then a `ledger` offset of the payable's open amount + `history` credit (`history_source = title`).
2. SH-2: `history` debits linked to their source records (unique per source: SL-18), or, only with Q-27 (sócio) (b), one source-less `history` debit with its description.
3. SH-3: per marked bill: end the S0 mark (`unmark_reason` "Lançado na conta corrente", ADR 0042 D7), create the bill link `charge: true` with `source = history`, re-categorize to "Por conta de sócio" **only when no live settlement of the title is under a closed horizon** (ADR 0045 refuses the category change otherwise, and the item is then a SH-3 closed-month line), and one `on_behalf_payment` entry per live settlement (`settlement_id` set, `history` flag in the description).
4. SH-6: the `history` credit linked to S2's existing record (`history_source = transaction` or `title`).
- **Dates:** every entry and `ledger` offset of the apply is dated **the apply day** (Brasília); the original date goes in the description ("Compra de 23/09/2026"). Past months' account balances never move; only H-1's category change touches past months' expense figures, which the user approved.
- Audit: one `finance.shareholder_history.apply` per sócio (`after`: every row written, the run id), plus each row's own audit action.
- Then SH-0 runs again; any fingerprint difference other than the listed rows stops the run and is reported (INV SL-13).
- **Ordering risk:** H-1 and AC-24 need the affected months open. #129 (ADR 0045) can close them first. The Maestro schedules S5-A **before** the first month close of 2026 in production, or the user accepts the closed-month lines of SH-3.

### D9.3 What S5 never does

No conversion (that is S3 after P-1); no past retirada (E-3); no salary, no Marco-Filho stored corn, no Hiperagro or CTR2610 (E-6, E-7); no encontro between the Cerealista and the Fazenda (G-1); no opening stock entry (H-2).

## D10. Audit, export, purge, privacy

- **Audit actions** (`ActionPerformed`, subject the sócio, `read_permission = "shareholder_account:read"`): `finance.shareholder_entry.create`, `.reverse`; `finance.shareholder_bill_link.create`, `.end`; `finance.shareholder_title.settle` (the offset, settlement and entry); `finance.shareholder_history.apply`. The bill registration and payment ride in `finance.title.register` and `finance.settlement.register` with the link and entry in `after`. **Personal fields:** `/amount`, `/description`, `/reason`, `/partner_id`, every amount and running balance in `after`/`before` (AC-9).
- **Company purge:** `shareholder_ledger_entries` and `shareholder_bill_links` deleted by `company_id` under the purge bypass (D11.1), before `transactions`, `settlements`, `offsets`, `titles` (FKs).
- **Partner purge (LGPD):** entries keep the partner id (money history, as movements and titles do); free texts are anonymized only through the audit's personal-field path.
- **Single-title purge** (`purge_title`): a title with a live bill link or a `ledger` offset → 422 `title_in_shareholder_account` ("Esta conta está na conta corrente de um sócio e não pode ser excluída definitivamente.", proposed).

## D11. Data model and migrations (additive only)

All versions taken at build time, after every `finance` migration on `main` and on open branches (Delta 11 rule 1); each starts with `SET LOCAL lock_timeout = '5s'`; each down refuses while a row it would lose exists. **No migration changes an existing row**; the history move (D9) is a use case after "pode aplicar". Nothing in production changes before the user says "pode aplicar" for S5, and the conversion stays off until P-1 (D6.3).

### D11.1 Tables

**`finance.shareholder_ledger_entries`** (S1-M)

| Column | Type | Constraint |
|---|---|---|
| id | `uuid` PK | |
| company_id | `uuid NOT NULL` | `UNIQUE (id, company_id)` for composite FKs |
| partner_id | `uuid NOT NULL` | |
| kind | `text NOT NULL` | CHECK in D2.1's nine values |
| direction | `text NOT NULL` | CHECK `credit`/`debit`; per-kind CHECK (`aporte`, `grain_sale` credit; `shareholder_draw`, `on_behalf_payment`, `grain_debt_charge` debit) |
| amount | `bigint NOT NULL` | `> 0 AND <= 10000000000000` |
| occurred_on | `date NOT NULL` | |
| description | `text NULL` | 1..200 when set |
| transaction_id | `uuid NULL` | FK `(transaction_id, company_id)` → `transactions (id, company_id)` |
| settlement_id | `uuid NULL` | FK `(settlement_id, company_id)` → `settlements` (composite key added if missing, DBA) |
| offset_id | `uuid NULL` | FK `(offset_id, company_id)` → `offsets` (same) |
| history_source_kind | `text NULL` | CHECK `title`/`transaction`/`settlement`/`none`; `(kind = 'history') = (history_source_kind IS NOT NULL)` |
| history_source_id | `uuid NULL` | `(history_source_kind IN ('title','transaction','settlement')) = (history_source_id IS NOT NULL)` |
| reversal_of | `uuid NULL` | FK `(reversal_of, company_id)` → self; `(kind = 'reversal') = (reversal_of IS NOT NULL)` |
| reason | `text NULL` | `(kind = 'reversal') = (reason IS NOT NULL)`; trimmed 10..200, no control character (#140's shared guard function) |
| created_by | `uuid NULL` | NOT NULL except kinds `grain_sale`, `grain_debt_charge` and reversals of them (events) |
| created_at | `timestamptz NOT NULL` | |

Shape CHECKs: cash kinds ⇒ `transaction_id NOT NULL AND settlement_id IS NULL AND offset_id IS NULL`; `on_behalf_payment` ⇒ `settlement_id NOT NULL`, the others NULL; `title_settlement`, `grain_sale`, `grain_debt_charge` ⇒ `offset_id NOT NULL`, the others NULL; `history` ⇒ `offset_id` when the source is a title.
Indexes: `(company_id, partner_id, occurred_on, created_at, id)` (statement, balance); `UNIQUE (reversal_of) WHERE reversal_of IS NOT NULL`; `UNIQUE (transaction_id) WHERE transaction_id IS NOT NULL`; `UNIQUE (settlement_id) WHERE settlement_id IS NOT NULL AND kind <> 'reversal'`; `UNIQUE (offset_id) WHERE offset_id IS NOT NULL AND kind <> 'reversal'`; `UNIQUE (history_source_kind, history_source_id) WHERE history_source_id IS NOT NULL` (SL-18: one record enters a ledger once).
Triggers (one function `finance.guard_shareholder_ledger()`): `BEFORE UPDATE` always refused; `BEFORE DELETE` only under the company purge bypass, exactly ADR 0042 D9.R's `finance.purging_company = '<company>:<txid>'` check; `BEFORE TRUNCATE` refused; a `reversal_of` pointing to a `reversal` refused; `BEFORE INSERT` ledger horizon probe (`SC001`, D5).

**`finance.shareholder_bill_links`** (S2-M): `id`, `company_id`, `title_id` FK `(title_id, company_id)` → `titles`, `partner_id`, `charge boolean NOT NULL`, `reason text NULL` (`charge = (reason IS NULL)` for the creation reason; 10..200), `source text NOT NULL DEFAULT 'launch'` CHECK `launch`/`history`, `created_by NOT NULL`, `created_at`, `ended_by`, `ended_at`, `ended_reason` (all three null or all set). `UNIQUE (title_id) WHERE ended_at IS NULL`; index `(company_id, partner_id) WHERE ended_at IS NULL`. `UPDATE` allowed only on the three `ended_*` columns from NULL (trigger, as `account_period_closes`); `DELETE` only under the purge bypass.

### D11.2 Widened shared objects (by content, ADR 0025 Delta 11; no approval needed: widenings)

| Slice | Migration | Content |
|---|---|---|
| S1-M | `<v>_add_shareholder_ledger` | the ledger table, indexes, triggers; `transactions_origin_check` widened with `shareholder_ledger` by content (accepted texts: `main`'s, with/without `credit`, with/without ADR 0043's values, each ± `shareholder_ledger`; any other text raises; down refuses while a row has it) |
| S1-M | `<v>_validate_shareholder_ledger` | `VALIDATE` of the widened CHECK |
| S2-M | `<v>_add_shareholder_bill_links` | the links table; nothing on `titles` (the system category is created lazily by code, `finance.category.register_system`) |
| S4-M | `<v>_add_offsets_ledger_purpose` | `offsets_purpose_check` + `'ledger'`; `offsets_purpose_shape` + branch `purpose = 'ledger' AND contract_id IS NULL AND sale_id IS NULL AND allocation_id IS NULL AND reason IS NOT NULL` (`created_by` may be NULL: event-made); `offsets_reversal_shape` + branch `purpose = 'ledger' AND (deleted_at IS NULL OR reversal_reason IS NOT NULL)` (a system reversal may have no member); the deferred constraint trigger of D4.1; guards by full text over every accepted definition (Q-A's, revision R's `reversal`, S-P's inter-company values, #140's `not_charged`, ADR 0043's `transaction_link`, each ± `ledger`), proof `… IS NOT TRUE` = 0, `NOT VALID`, both-orders tests |
| S4-M | `<v>_validate_offsets_ledger_purpose` | `VALIDATE` |
| S3-M | (ADR 0046) `transfer_purpose` + `shareholder_debt_charge`, `grain_debt_actions.kind` + `shareholder_charge`, by content | built in S3 per ADR 0046 D2.2 |

No `NOT NULL` over existing rows, no unique index over existing rows, no value removed. Every existing offset stays as it is (`barter` and whatever M1 and #140 wrote).

## D12. What other ADRs' owners fold (nothing here edits them)

| ADR | Change |
|---|---|
| 0042 | D7 replaced by this ADR; `offsets.ledger_entry_id` withdrawn (the link is `shareholder_ledger_entries.offset_id`); D1's `ledger` row points here; D2.7 exception for system `ledger` offsets (D4.1); D8.3 item 1's `ledger_balance` rule (D2.2) |
| 0045 | `PeriodTouch` gains `ledger: bool` and the ledger horizon probe (D5); `shareholder_ledger_entries` joins the writer catalog and the purge order; the transaction origin `shareholder_ledger` is a normal locked transaction |
| 0046 | D3.7 detailed by D6 (routes, preview token label, reverse route, `SHAREHOLDER_CONVERSION_ENABLED`); `ShareholderLedgerDirectory` port; R4.2 2's pre-check excludes the receivable's own `ledger` offset |
| 0039 | D1: `exempts_shareholder` ignores the switch (G-4); D4: the switch is hidden on the screen, field and column kept (H-3) |
| #140 amendment | none (the ledger never writes `not_charged`; a bill "Não cobrar" is D3's link) |

## D13. Slices (each ≤ 1 day), entry criteria, owners

`finance` has one owner at a time (root `CLAUDE.md`); the Maestro sequences the finance lane across ADRs 0041–0047. **D-9: no code before #123 is in production** (spec) applies to every finance slice below.

| # | Slice | Owner (`Owns:`) | Size | Entry criteria | Tier |
|---|---|---|---|---|---|
| D-UX | screens: "Financeiro › Conta corrente de sócios" (list, statement with "Estornado", CSV/PDF), entry dialog (three kinds), reversal dialog, "Por conta do sócio" on the payable form with "Não cobrar", "Baixar contra a conta corrente", "Cobrar em R$" preview with own stock and "Não cobrar", Settings without the switch | ux-ui-designer | 1 d | this ADR | fast |
| D-DBA | review D11 | Database Architect | ½ d | this ADR | top |
| D-SEC | review D3.1 (owner gate merged with the register), D8.3, D9.2, D10 | QA [Security] | ½ d | this ADR | top |
| D-PO | SA and module docs aligned with D2–D9 and the proposed texts | product-owner | ½ d | this ADR | fast |
| **S0-F** | D7: `exempts_shareholder` always; test that the switch changes nothing; frontend hides the switch (FE part in S0-FE) | backend-dev (`finance`) | ½ d | #123 in production; finance lane free | fast |
| **S1-M** | D11 ledger table, triggers, origin widening (+ validate) | backend-dev (`finance`) | ½ d | D-DBA; ADR 0045 S1 on `main` for the horizon trigger (else the trigger lands with ADR 0045's migration, as ADR 0043 §15) | top |
| **S1-B** | entity, kinds, cash register, reverse, reads/statement, `PeriodTouch` ledger, transaction-route refusals, position `ledger_balance`, audit, export, purge | backend-dev (`finance`) | 1 d | S1-M | top |
| **S1-A** | Integration: `openapi.json`, `assistant-operations.txt` (3 `full_read`, writes `closed`→`write_s` with enrichers), MCP enrichers and `running_balance` allow-list, `data_export` docs | backend-dev (Integration) | 1 d | S1-B approved by backend-qa | top |
| **S2-M/S2** | links table; register with `shareholder`; system category; debit on payment; estorno; correction refusal; title-edit guards; reports exclusion; link end/re-create; mark vs link | backend-dev (`finance`) | 1 d + ½ d | S1-B | top |
| **S2-A** | settlement enricher line; `finance_title_register` field refusal for assistants | Integration | ½ d | S2 | fast |
| **S4-M/S4-T** | `ledger` purpose migration; `POST /titles/{id}/shareholder-settlement`; offset reversal via entry; D2.7 behaviour | backend-dev (`finance`) | ½ d + 1 d | S1-B; ADR 0042 M1-schema and revision R's `reversal` on `main` | top |
| **S4-G** | grain-sale credit at every pricing point, undo paths, event date rule | backend-dev (`finance`) | 1 d | S4-T; A-7 in `withholdings` for AC-20a's "S/ Nota" case only | top |
| **S3-P** | conversion preview (inventory), `ShareholderLedgerDirectory` port + `finance` queries | backend-dev (`inventory`), then (`finance`) for the two queries | 1 d + ½ d | ADR 0046 G1, G2 on `main` | top |
| S3-SIM | run the preview on S1's real debt in production (read-only), report to the user | DevOps + Maestro | ½ h | S3-P deployed | — |
| **S3-R** | conversion register and reverse (inventory) + `finance` event branches (D6.4) + `SHAREHOLDER_CONVERSION_ENABLED` | inventory, then finance | 1 d + 1 d | S3-SIM's outcome accepted by the user (H-5, Q-26 (sócio)); S4-M; ADR 0046 G3a, G3b (R2 "Estornado") on `main` | top |
| **S5-D** | dry run SQL SH-0..SH-7 | backend-dev (ops query, no `Owns`) | 1 d | can start now on `main`'s schema (S0 marks exist); SH-1/SH-3 "after" columns need S2 and S4-T merged | top |
| **S5-A** | `ApplyShareholderHistory` + ops command | backend-dev (`finance` + `app`) | 1 d | S1-B, S2, S4-T on `main` and in production; the user's "pode aplicar" on a named S5-D run; affected months open | top |
| FE-S1, FE-S2, FE-S4, FE-S3 | screens against the fragment with MSW | frontend-dev (feature `shareholders`) | 1 d each | D-UX; each starts before its backend's integration | fast |
| FE-A | `schema.ts`, menu entry (grain merchant, `shareholder_account:read`), permission labels | frontend-dev (Integration) | ½ d | S1-A | fast |

**In parallel now:** D-UX, D-DBA, D-SEC, D-PO, S5-D (read-only part). Then on the finance lane: S0-F → S1-M → S1-B → (S2 ∥ nothing else on finance) → S4-M/S4-T → S4-G; the inventory lane takes S3-P when ADR 0046 G2 is merged. Every backend slice: backend-qa and Code Reviewer in parallel; QA [Security] on S1-B, S2, S3-R, S5-A; DBA on S1-M, S2-M, S4-M.

## D14. Test invariants (each a test; cited by the slices)

| Id | Statement | Level |
|---|---|---|
| SL-1 | A sócio's balance = Σ credits − Σ debits over all his entries; equals the statement's closing balance; equals S0's `ledger_balance`; checked `i128`, overflow → 422 | unit + Postgres |
| SL-2 | No path updates, deletes or truncates an entry (triggers; outside the purge bypass); no path deletes a bill link; a session-level or other-transaction purge setting opens nothing | Postgres |
| SL-3 | Every cash entry has exactly one transaction of origin `shareholder_ledger`, same amount, `In` ⇔ credit; its reversal has its own opposite transaction; the original transaction is never removed; Σ over the account = the entries' effect | Postgres |
| SL-4 | An entry is reversed at most once, also with two concurrent reversals (one 409); a reversal can't be reversed | Postgres, concurrency |
| SL-5 | An entry or `ledger` offset dated under the ledger horizon is refused (422 by the use case, `SC001` by the trigger for a direct insert); concurrently with a month close of any month in `[entry month, today]`, never a committed entry under a committed close (many runs); a month reopened alone accepts entries in it; events move their date to the first open month | Postgres, concurrency |
| SL-6 | A former sócio takes only `cash_settlement` and reversals; every other kind, and a non-sócio, → 422 `not_a_shareholder`, nothing written | use case |
| SL-7 | A sócio's withdrawal created after the release has no fee whatever the switch; withdrawals and receivables created before are byte-identical after the release; `PATCH /finance/settings` still stores the switch | use case + Postgres |
| SL-8 | A charged bill: each payment (any kind of D3.2) posts one debit = amount + interest − discount; estorno posts its reversal; correction in place refused; an unpaid bill debits nothing; `not_charged` and "Perdoado pelo credor" debit nothing; the bill is in neither report, with every amount; a `charge: false` bill stays in both | use case + Postgres |
| SL-9 | For every `ledger` offset at commit: Σ live settlements = its entry's amount, exactly one non-reversal entry, removed iff that entry is reversed; `POST /offsets/{id}/reverse` and `DELETE /settlements/{id}` on it → 422 | Postgres |
| SL-10 | Company isolation: every read and write of this ADR with another company's partner, title, entry, account or link → 404/422, nothing written; composite FKs refuse a cross-company row | Postgres |
| SL-11 | Permissions and channels: without `shareholder_account:read` → 403 on every read; writes per D8.1; `charge: false` by a non-owner → 403 and **no title**; integration key → 403; a `read` connection never reaches the routes; the `closed` operations refused; the assistant's `shareholder` field and settlement on a charged bill refused until their slices | use case + API |
| SL-12 | Migrations: every existing row of `transactions`, `offsets`, `titles`, `settlements` identical before and after (hash); the widened CHECKs accept every accepted prior text in both orders; downs refuse while a new value exists | migration tests |
| SL-13 | S5: the dry run's "before" equals production; the apply writes exactly the approved list (one extra or missing item → whole sócio refused, nothing written); SH-0 after = before except the listed rows; rehearsed only on a restored backup | ops |
| SL-14 | Conversion: debit = `round_half_up(q × p / 60_000)`; one Sale, one receivable, one `ledger` offset, one entry; reversal → entry reversal, offset removed, receivable "Estornado" (`grain_debt_charge_reversed`), never deleted; quirera refused; own stock short → `insufficient_stock`, nothing written; the register answers `shareholder_conversion_unavailable` while the switch is off | Postgres + use case |
| SL-15 | No double counting on S0: a bill linked is never also a mark; S5 ends the mark in the commit that links it; a title settled against the ledger leaves `open_payables`/`open_receivables`; a converted grain debt leaves `grain_debts` | use case |
| SL-16 | A sócio's purchase priced after S4: payable = net, settled by `ledger` in the same commit, `grain_sale` credit = payable; its undo reverses the credit first; a purchase priced before S4 unchanged | use case + Postgres |
| SL-17 | No path removes a transaction linked by a ledger entry (`transaction_is_shareholder_ledger`); the purge of a title in the ledger is refused | use case |
| SL-18 | A source record (title, transaction, settlement) enters a ledger at most once (unique index), across `history`, `on_behalf_payment` and `title_settlement` | Postgres |

## Consequences

- One ledger, one table, one balance rule; every way money enters it is an existing finance primitive (a transaction, a settlement, the `ledger` offset), so reports, period close and the export see nothing new except the excluded category and the ledger itself.
- The sócio's grain sale and conversion keep their sale/purchase titles, so the harvest position, Funrural and P-1's NF path are unchanged; the cost is two automatic `ledger` offsets with an undo exception (D4.1).
- A month close freezes the ledger up to it; events never fail on it, members do.
- The conversion is two gates away from production (H-5's simulation, P-1); S0's reference value covers the user's need until then.
- Risks: the S5 apply must run before the affected months close (D9.2); the loan's records are unknown until SH-2 (Q-27 (sócio)); the own-stock rule may refuse S1's conversion (Q-26 (sócio)).

## Decisions taken in this ADR (Architect; the user may overturn any)

| # | Decision | Why |
|---|---|---|
| D-A1 | No `ShareholderAccount` table; the ledger is the set of entries | the balance is computed; nothing to keep in sync |
| D-A2 | A cash entry's reversal is a new opposite transaction, never the removal of the original | append-only money rows; a closed month's balance never moves |
| D-A3 | The ledger link to an offset lives on the entry (`offset_id`); ADR 0042 D7's `offsets.ledger_entry_id` withdrawn | one side only (`database.md`) |
| D-A4 | Ledger horizon = the company's last live month close; "Reabrir mês" reopens the ledger for that month | the ledger has no account close; user rule "locked up to its last closed month" |
| D-A5 | Correction in place of a payment that debited a sócio is refused: estorno + new payment | Q-5 (reversal only) applied to its cause |
| D-A6 | "Não cobrar" on a bill can be undone only while the bill is unpaid | a paid month's expense figures never move from here |
| D-A7 | The conversion keeps a Sale and a receivable settled through the ledger | ADR 0042 D6, ADR 0046 D3.7, P-1's reading; harvest position consistent |
| D-A8 | A sócio's purchase payable is created and settled against the ledger in the same commit (S4), at every pricing point | "no cash payment due" (AC-20) with every purchase figure unchanged |
| D-A9 | CSV and PDF of the statement and the position are built in the browser; no download route | nothing new to classify for the assistant, no stored file |
| D-A10 | S5 dates every entry on the apply day, the original date in the description | past months' balances untouched; the ledger needs no back-dated entries |
| D-A11 | Reasons 10..200 with #140's text everywhere in this ADR | one rule with #140 and ADR 0046 |
| D-A12 | The conversion register is off by an `app` setting until P-1 | "nothing in production before the user's go", testable switch |
| D-A13 | Assistant: reads `full_read`; cash entry, reversal and baixa become `write_s` with enrichers; owner decisions stay `closed` | AC-21, ADR 0004 |
| D-A14 | A purchase priced before S4 ships is never moved automatically; only S5 or D4.2 by hand | rules change forward |

## Open items

- **[OPEN] S2's aporte record in production (Q-25 (sócio)).** The spec's H-4 records "an aporte"; the Maestro's brief of 2026-12-15 says how it is recorded is still to be confirmed. SH-6 reads it; the apply links to whatever the user confirms on the dry run.
- **P-1 (sócio)** with the accountant: gates S3-R in production (D6.3).
- **A-1..A-3** with the accountant: none blocks the build (kinds hold; no interest, Q-4).
- **H-5's simulation**: S3-SIM; its outcome may bring Q-26 (sócio).

## Perguntas para o usuário (pt-BR; códigos com sufixo "(sócio)")

1. **Q-25 (sócio). O aporte de R$ 50.000,00 do sócio S2: como está lançado hoje?** O sistema vai mostrar, no relatório de teste, o lançamento que encontrar (uma entrada no banco ou uma conta). **Recomendação:** você confere nesse relatório e confirma qual é; o aporte na conta corrente dele fica ligado a esse lançamento, sem lançar o dinheiro de novo no banco.
2. **Q-26 (sócio) (só se o teste recusar). Se o teste da cobrança em R$ da dívida de milho do S1 mostrar que o estoque próprio da Cerealista não tem esse milho (porque o milho já saiu fisicamente):** (a) primeiro registrar as entradas que faltam no estoque (os acertos do #127) e só depois cobrar; (b) permitir que essa cobrança deixe o estoque próprio negativo, só neste caso, com motivo; (c) adiar a cobrança em R$ e continuar mostrando só o "Valor de referência". **Recomendação: (a)**: o estoque do sistema continua igual ao do armazém; (c) enquanto (a) não termina.
3. **Q-27 (sócio). O empréstimo de R$ 170.570,45 do S1: se o relatório de teste mostrar que parte dele está lançada na Fazenda (e não na Cerealista):** (a) entra na conta corrente dele na Cerealista só o que está lançado na Cerealista, e a parte da Fazenda fica listada para você decidir; (b) entra o valor inteiro na Cerealista como "Lançamento do histórico", com descrição, sem ligar a nenhum lançamento. **Recomendação: (a)**: cada valor na conta dele aponta para o lançamento que o originou, e nada é contado duas vezes.
4. **Q-28 (sócio). Uma conta do S1 paga num mês que já estiver fechado quando a mudança rodar:** (a) entra como débito na conta corrente dele (com a data do dia da mudança) e continua como despesa da empresa naquele mês fechado, que não muda; (b) fica fora da conta dele. **Recomendação: rodar a mudança antes de fechar os meses**; se algum já estiver fechado, **(a)**, porque é o que você decidiu ("as contas passam para a conta dele"), e o relatório de teste mostra cada caso antes.
