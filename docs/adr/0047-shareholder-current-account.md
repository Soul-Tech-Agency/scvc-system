# ADR 0047: The sócio's current account (#128 S1 to S5): ledger, bills on his behalf, titles and grain into the ledger, history move

**Status:** **approved, Revision 6 (2026-12-16)** (Security approved; its two info notes folded in place): contract gaps found by the designer (`agent/ux-socio` @ `769c0ee9`) folded, contract only, section R6. **Revision 5 (2026-12-16)**: round 3 approved (QA [Security]; Database Architect and Code Reviewer provided R1–R3), their text fixes and Security's two lows folded, section R5; no further review round. **Revision 4 (2026-12-16)**: round 2 (DBA/CR changes requested, narrow: N1..N5; QA [Security] approve with changes: N-1..N-4) folded in place, section R4. **Revision 3 (2026-12-16)**: the remaining round-1 findings (DBA/CR F11; Security L-1..L-4, L-7, L-9, I-2, I-3) folded in place, section R3; the Maestro accepted D-A16 (SH-1 without a bank row). **Revision 2 (2026-12-16, America/Sao_Paulo)**: review round 1 (QA [Security] approve with changes; Database Architect and Code Reviewer changes requested) folded in place, with the Maestro's decisions of the round; section "Revision 2" lists finding → change and wins where an earlier text was missed. Revision 1 (2026-12-15) by the Software Architect (arch-socio). Track **Full** (money, bank movements, owner-only actions, personal data, new tables, a shared CHECK widened, a history move in production). Reviews needed: Database Architect (D4, D9), QA [Security] (D7, D8, D10), Code Reviewer on each slice; Software Architect owners of ADRs 0042, 0045 and 0046 fold the deltas of D12.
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
3. `finance.transactions_origin_check` is a Delta 11 shared object: on `main` exactly `intercompany`, `manual`, `settlement`, `transfer` (migration guard text in `finance/migrations`). No open ADR branch adds a transaction origin (ADR 0043's link is an **offset purpose**, `transaction_link`; ADR 0024's `credit` is a **settlement kind**). Removing a settlement (estorno da baixa) soft-deletes it and its transaction (as built).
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
| occurred_on | `NaiveDate` (Brasília) | ≤ today; its month not closed (D5); for an entry that moves an account, not before the account's `opening_on` |
| description | `Option<String>` | trimmed, 1..200, no control character; the screen shows the kind label, then the description |
| transaction_id | `Option<Uuid>` | the `finance.transactions` row the entry created (cash kinds and their reversals) or linked (history kind, S5) |
| settlement_id | `Option<Uuid>` | the bill's settlement that caused it (`on_behalf_payment`) |
| offset_id | `Option<Uuid>` | the `purpose = 'ledger'` offset that settled a title against the ledger (D4) |
| history_source | `Option<{ kind: title \| transaction \| settlement \| none, id }>` | S5 only (D9) |
| reversal_of | `Option<Uuid>` | the reversed entry, for kind `reversal` |
| reason | `Option<String>` | a reversal's reason, required there, 10..200 (#140's rule and text) |
| created_by | `Uuid` | **always a member** (Revision 2, DBA F4): the requester, or, for an entry posted from an event, the event's `actor_user_id`. An event with no member posts **no** ledger row: its effect goes to the worklist of D4.5 for a member to post |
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
| `reversal` | Estorno | opposite of the reversed one | the reversed cash entry's opposite transaction, if any | D2.3 | `reversal_of`, `reason`; `transaction_id` only for a cash reversal (its own opposite transaction); `settlement_id`, `offset_id` and the history source are **always NULL** on a reversal (explicit shape, D11.1; Revision 2, DBA F5) |

Code never uses the bare word "withdrawal" for money (it is the grain `Withdrawal`): `shareholder_draw`; every text says "Retirada de sócio" in full (Q-14).

### D2.2 Balance and reads

- **Balance** = Σ credits − Σ debits over **every** entry, reversals included (a reversal cancels its original, so this equals "credits minus debits not reversed", AC-2). Computed in `i128` with checked sums, converted to `i64` checked; an overflow answers 422 `invalid` (as ADR 0042 D8 L-4). Shown "A favor de {sócio}: R$ x" (> 0), "A favor da empresa: R$ x" (< 0), "Zerado".
- **Statement** (AC-10): `opening_balance` = the balance of entries with `occurred_on < from`; entries of `[from, to]` ordered `(occurred_on, created_at, id)`, each with `running_balance`; `closing_balance`. Each entry answers `reversed: { entry_id, occurred_on, reason, by_name } | null` and, for a reversal, `reversal_of`; the screen shows the original "Estornado" (never hidden).
- **Position (S0)** fills `company_owes.ledger_balance` with the signed balance: positive adds to `company_owes.total`, negative adds its absolute value to `shareholder_owes.total` (ADR 0042 D8.3 item 1 read with this rule). Titles settled against the ledger are no longer open, a bill moved by S5 is unmarked (D9.4), and a converted grain debt is no longer negative, so nothing is counted twice (invariant SL-15).

### D2.3 Reversal (AC-8, Q-5)

`POST /shareholder-entries/{id}/reverse` `{ reason, occurred_on?, version }` (`version` = the count of entries of that sócio the client read, D8.2). One commit:
- **before any lock** (Revision 2, DBA F9): the entry is read without a lock and its kind checked (a reversal, or a kind reversed at its origin, is refused here, so no lock is taken for a request that can only fail); the kind never changes, so the check needs no lock; the state checks below run again under the locks;
- **the original's month** (Revision 2, DBA F3): for `title_settlement` and `history` with an offset, reversing removes the offset's settlements, which changes the month of the original `settled_on`; when that month is closed, the member's reverse answers 422 `period_closed` (`scope = shareholder_ledger`); the member reopens the month or leaves it. Cash kinds don't need this: their reversal is a new transaction in the reversal's own month;
- refused when the entry is a `reversal` (`shareholder_entry_is_reversal`, "Um estorno não pode ser estornado.", proposed) or already reversed (409 `shareholder_entry_already_reversed`, "Este lançamento já foi estornado."; also the unique index under a race);
- `occurred_on` defaults to today (Brasília); its month not closed, nor under the account's horizon for a cash entry (D5);
- **cash kinds:** a new opposite `Transaction` (origin `shareholder_ledger`, the same account, `occurred_on` of the reversal), never a removal of the original transaction (append-only, and a closed month's balance never moves);
- **`title_settlement` and `history`:** the `ledger` offset is reversed (D4.4) in the same commit; the title reopens;
- **`on_behalf_payment`, `grain_sale`, `grain_debt_charge`:** not through this route: 422 `shareholder_entry_reverse_at_origin` ("Estorne pela operação de origem: {a baixa da conta | a compra | a cobrança da dívida de grão}.", proposed). Their origin's undo posts the reversal (D3.3, D4.3, D6.4). **Exception** (Revision 4, DBA N2): a `grain_sale` entry named by an unresolved `grain_sale_undo` item (D4.5) is reversed here, and the item is resolved in the same commit;
- writes the `reversal` entry (same amount, opposite direction, `reversal_of`, `reason`, its own date).

No entry is ever updated or deleted, not even a typing mistake (Q-5): reversal plus a new entry.

## D3. Pagamento por conta do sócio (S2; AC-12 to AC-14, AC-31)

### D3.1 Registration

`POST /titles` (manual payable) gains an optional `shareholder: { partner_id, charge: true } | { partner_id, charge: false, reason }`.
- Who: as `title:create` **plus** `shareholder_account:post` (owner always). Without it: 403 with the body unread.
- The partner is a current sócio (422 `not_a_shareholder`); a former sócio is refused (AC-11).
- **No payroll** (Revision 2, Security M-2): a bill whose payee is an employee partner (type `employee`), whose category is a payroll category (`categories.is_payroll`), or a payroll title (`finance.payroll_titles`, origin `employee_payment`), is refused: 422 `shareholder_bill_payroll` ("Pagamentos de pessoal não entram na conta corrente do sócio.", proposed). The same rule refuses linking such a title (D3.3), the baixa of D4.2, and any SH-3 / apply item (D9).
- `charge: true`: the title's category is the system category **"Por conta de sócio"** (system key `shareholder_on_behalf`, kind expense, created lazily like `Impostos retidos`, `categories-and-report.md`); a `category_id` other than it answers `invalid` on `category_id` ("Uma conta por conta do sócio usa a categoria «Por conta de sócio».", proposed). A `planting_id` (talhão) is refused (`invalid`, "Uma conta por conta do sócio não é custo de talhão.", proposed).
- `charge: false` ("Não cobrar", AC-31): the title keeps the category the user chose and is an ordinary company expense; the decision is stored with the reason (10..200, #140's text "Escreva o motivo para não cobrar (pelo menos 10 caracteres)."). **Owner only** (ADR 0042 D4.4): a non-owner with `charge: false` gets 403 and **nothing is written, not even the title** (ADR 0042 D4.2 M-1).
- Only the manual payable register takes the field in this ADR; titles from a fiscal note (ADR 0018) and the assistant's `finance_title_register` refuse it (`invalid` on `shareholder`, "Lance a conta por conta do sócio na tela.", proposed) until an enricher slice opens it (D8.3).

Stored in **`finance.shareholder_bill_links`** (insert-only, D4.1 of this ADR's migrations): one live link per title. Rejected: a nullable column on `finance.titles` (data of one kind of title only belongs in its own table, `database.md`).

### D3.2 Payment → debit

In the same commit as `settlement register` on a title with a live link `charge = true`, for kinds `payment` and `intercompany` (and an `encontro` offset of #126 once built): one `on_behalf_payment` entry, debit, amount = `amount + interest − discount` of that settlement, `occurred_on` = `settled_on`, `settlement_id` set. Each partial payment debits what it paid; an unpaid bill debits nothing (Q-2). A "Não cobrar" (`not_charged`) or "Perdoado pelo credor" settlement on the bill debits nothing. The permission is the settlement's own (`settlement:create`): the decision to charge the sócio was taken at registration.

### D3.3 Undo and corrections

- **Estorno da baixa** (`DELETE /settlements/{id}`, as built: the settlement and its transaction soft-deleted): the same commit posts the `reversal` of its `on_behalf_payment` entry, dated today (Brasília), in today's month (D5's one key). Today's month is normally open (ADR 0045 takes a statement only for a month that has ended, so a close of the current month is an exceptional early close); if it is closed, the member's estorno is refused with `period_closed`, as every member action (Revision 3, F11). **Who** (Revision 2, Security M-1): on a settlement with a live `on_behalf_payment` entry, `settlement:delete` is not enough: the caller also needs `shareholder_account:post` (owner always); otherwise 403 and nothing written. The assistant's `finance_settlement_remove` on such a settlement is refused (422 `invalid`, "Estorne esta baixa na tela.", proposed) until S2-A's enricher line exists.
- **Removing a bill with a live `charge: true` link** (Revision 2, Security M-6): needs `title:delete` **and** `shareholder_account:post` (owner always); otherwise 403 and nothing written.
- **Correction in place** (`PATCH /settlements/{id}`, ADR 0022) on a settlement with a live `on_behalf_payment`: 422 `settlement_in_shareholder_account` ("Esta baixa lançou na conta corrente do sócio: estorne a baixa e lance de novo.", proposed). Reason: the ledger is reversal-only (Q-5); a silent amount change under a debit would break SL-8.
- **Title edits:** `category_id` and `planting_id` changes refused while a live link exists (`title_category_shareholder`, proposed text "A categoria de uma conta por conta do sócio não muda."); removing an unpaid title ends its link in the same commit (`ended_reason` "Conta removida"); the "Por conta de sócio" category can't be picked by hand on any other title (`system_category`).
- **Undo "Não cobrar" on a bill** ("a new launch, never an edit"): `POST /shareholder-bill-links/{id}/end` `{ reason }` then a new link `charge: true` in the same request (`POST /titles/{id}/shareholder-bill` `{ partner_id, charge: true, reason }`, owner only), allowed **only while the title has no live settlement** (422 `shareholder_bill_paid`, "Esta conta já foi paga sem cobrar do sócio; a decisão fica como está.", proposed). After a payment, the past expense stays the company's (reports of a paid month never move from here).
- **Mark (S0) vs link:** a title with a live link can't be marked "Pago em nome do sócio" (409 `shareholder_bill_already_in_account`, "Esta conta já está na conta corrente do sócio.", proposed) and a marked title can't take a link; S5 is the only path from mark to link (D9.4).

### D3.4 Reports (AC-13)

The category report and the expense report leave out every title of system key `shareholder_on_behalf` with every amount of its titles, exactly as the inter-company categories (`categories-and-report.md`, `expense-report.md`). A bill with `charge: false` keeps its own category and stays in both.

## D4. Titles and grain into the ledger: the `ledger` offset (S3, S4; AC-16, AC-20, AC-32)

ADR 0042's single mechanism: a title settled against the ledger is **one `finance.offsets` row, `purpose = 'ledger'`**, its settlements of kind `offset` (no account, no transaction, interest = discount = 0), and **exactly one** ledger entry pointing to it (`offset_id`). The link is stored on the entry only (`database.md`: one side); ADR 0042 D7's `offsets.ledger_entry_id` column is **withdrawn**.

### D4.1 Rules (ADR 0042 D2 applied to `ledger`)

1. No money moves (D2.1). 2. Amount > 0, capped, ≤ the installment's open amount (`settlement_exceeds_installment`). 3. `settled_on` = the entry's `occurred_on`, ≤ today, its month not closed (D5). 4. `reason`: a fixed system text per entry kind ("Baixa contra a conta corrente", "Venda de grão do sócio", "Dívida de grão cobrada", "Lançamento do histórico"); the member's text goes to the entry's `description`. 5. Never edited (`settlement_is_offset`). 6. Reversed only through the entry (D2.3) or its origin (D4.3, D6.4): `POST /offsets/{id}/reverse` and `DELETE /settlements/{id}` on a `ledger` offset answer 422 `offset_is_shareholder_ledger` ("Esta baixa é da conta corrente de um sócio: estorne pela conta corrente.", proposed). 8. Excluded titles: `employee_payment` ("Salários não entram no acerto do sócio.", `shareholder_bill_salary`), `monthly_withholding`, the inter-company origins (`offset_title_intercompany`), payroll titles, a retired (`title_reversed`) title. 9. Audit with the entry (D10). 11. Titles locked in id order.
- **D2.7 exception (automatic ledger offsets).** A `ledger` offset created by the system (kinds `grain_sale`, `grain_debt_charge`) never blocks undoing its origin: the origin's undo reverses it first, in the same commit, as ADR 0042 D2.R 5 does for `reversal`. A `title_settlement` or `history` offset keeps D2.7: undoing the title's operation answers 422 "Estorne a baixa contra a conta corrente primeiro." (proposed).
- **Commit invariant (database).** A deferred constraint trigger checks at commit, for every `ledger` offset touched: Σ amount of its live settlements = the amount of its entry, exactly one non-reversal entry points to it, and if the offset is removed its entry is reversed. The converse has one exception (Revision 2, DBA F3): an **event** undo whose offset's month is closed keeps the offset live and posts only the append-only `reversal` entry in the first open month (D4.3), so "entry reversed, offset live" is valid **only while an unresolved `shareholder_ledger_pending` row of cause `closed_month_offset` names that offset and that reversal entry** (Revision 4, DBA N1: the exception is persisted, never inferred from a live close, so "Reabrir mês" can't break it). The row is created in the same commit as the reversal entry and resolved by D4.5 (SL-9).
- **Author** (Revision 2, DBA F4): every `ledger` offset has `created_by` (a member) and, when removed, `reversed_by` and `reversal_reason`, exactly as Q-A's non-barter branch already requires; no shape CHECK is widened for `ledger`.

### D4.2 "Baixar contra a conta corrente" (AC-32, Q-13)

`POST /titles/{id}/shareholder-settlement` `{ installment_number, amount, occurred_on, description?, version }`.
- Who: owner, or `shareholder_account:read` + `shareholder_account:post` + `settlement:create`. Integration key 403.
- Checks, in order, all before any write: permission (403) → body (`invalid`) → title of the company, not removed (404) → D4.1 item 8 exclusions → the title's `partner_id` is a current sócio (422 `not_a_shareholder`; the title must name him; a former sócio is refused, AC-11) → `PeriodGuard` pre-check (D5) → lock (period keys, then the title `FOR UPDATE`), `version` (409) → amount ≤ open (422).
- Writes: the offset (`purpose = 'ledger'`), one settlement, the entry `title_settlement` (credit for a payable, debit for a receivable). One title and installment per request, never automatic.
- Reverse: D2.3 on the entry (reopens the installment).

### D4.3 The sócio's grain sold to the company (S4; AC-20, AC-20a; Q-10, Q-11, F-2)

- **When:** in the commit that creates a purchase's **payable** (the purchase priced: at the movement, at the Settings repricing of `Pending`, at a fixation, at a contract pricing), if the producer is in `shareholder_ids` **at that moment**: the payable is created as for any purchase (net of the withholdings registered, F-2's rule applied by `withholdings` itself) and, in the same commit, fully settled by a `ledger` offset and a `grain_sale` credit of the payable's amount. `occurred_on` = the payable's issue date, or, when that month is closed, the first open month's first day, the reason text gaining " (mês fechado: lançado em dd/mm/aaaa)" (ADR 0042 D2.R 2's event rule: pricing is often an event, never refused). `created_by` = the member behind the pricing (the request's member, or the event's `actor_user_id`); **when there is none** (a ticket posted through an integration key), the payable is created as for any producer and goes to the worklist of D4.5 (Revision 2, DBA F4).
- **Nothing else changes:** stock, harvest position, the purchase's figures and withholdings are those of any purchase; the payable is "Quitado" by a no-bank settlement, so receiving capacity's "A pagar a produtores" drops by it and "Caixa" doesn't move.
- **Undo of the purchase** (ticket reversal event, cancel, revaluation paths that today refuse a settled payable): the undo reverses the `ledger` offset and posts the `reversal` entry first, then proceeds exactly as for an unsettled payable. Paths that today refuse a **paid** purchase still refuse it when the payable has a `title_settlement` or a cash payment besides.
- **Undo when the offset's month is closed** (Revision 2, DBA F3): a **member's** undo answers 422 `period_closed`. An **event** undo never changes a closed month: the offset and its settlements stay as they are, the `reversal` entry is posted dated the first open month (reason " (mês fechado: lançado em dd/mm/aaaa)"), the purchase is marked `Reverted` with its payable kept (as a settled payable is today) and listed on the R2 worklist. An event with no member: D4.5.
- **A purchase priced before S4 ships** keeps its payable as is: S4 is a rule forward (`production-data.md`). Existing payables of a sócio go through D4.2 by hand or S5.
- **AC-20a "S/ Nota":** depends on A-7 being written in `withholdings` (spec C-13; ADR 0043 D7.5 designs it). S4 uses whatever net the purchase has; it adds no sócio rule to withholdings.

### D4.4 Reversing a `ledger` offset

Marks the offset and its settlements removed (`deleted_at`, `reversed_by` = the member or the event's `actor_user_id`, never NULL; `reversal_reason` = the entry reversal's reason or the system text), the installment reopens, in the same commit as the `reversal` entry. Never a hard delete. Only when the offset's month is open (D4.3, D2.3).

### D4.5 Worklist "Conta corrente: a lançar" (Revision 2, DBA F4)

An event that would write a ledger row but carries no member (`actor_user_id` absent) writes **no** ledger row and no `ledger` offset; and an event undo in a closed month leaves a live offset behind (D4.3). Each case is a persisted item in **`finance.shareholder_ledger_pending`** (Revision 4: DBA N1, N2; Security N-2): `id`, `company_id`, `partner_id`, `cause`, `title_id`, `entry_id` (the entry concerned, when one exists), `offset_id`, `amount`, `event_id` (unique), `created_at`, `resolved_by`, `resolved_at`, `resolution`, `resolution_reason`, `resolved_entry_id`.

| `cause` | Created when | State while open | Resolutions |
|---|---|---|---|
| `grain_sale` | a sócio's purchase priced by an event with no member (D4.3) | the payable exists, **open**, as for any producer; no entry | `post`: D4.2 for the payable's whole open amount (entry `title_settlement`), `resolved_entry_id` = it · `settled_elsewhere` ("Quitado por outra baixa"): the payable was settled otherwise (cash, encontro); accepted **only when the payable has no open amount** (else 422 `shareholder_pending_title_open`, "Esta conta ainda tem valor em aberto: lance na conta corrente.", proposed; Revision 5, Security low 1); no entry, reason required, audited |
| `grain_sale_undo` | the undo event of a purchase whose `grain_sale` credit exists, with no member | the purchase `Reverted`; its payable **kept settled** by the live `ledger` offset; the credit stands | `post`: the member reverses the credit **through D2.3, which accepts a `grain_sale` entry only when an unresolved item of this cause names it**; when the offset's month is open, D4.4 removes the offset in the same commit and the payable follows the purchase's ordinary undo for an unsettled payable; when it is closed, the entry reversal is posted and the item becomes `closed_month_offset` (new row, this one resolved) |
| `closed_month_offset` | an event undo whose offset's month is closed (D4.3, D6.4), in the same commit as the reversal entry | offset live, entry reversed (D4.1's persisted exception); purchase/sale `Reverted` | `reverse_offset`: only when the offset's month is open (after "Reabrir mês" or a reopen): D4.4 **without a new entry** (the entry is already reversed), then the title follows its ordinary undo (a purchase payable: as an unsettled one; a conversion receivable: full `reversal`, "Estornado") |

- `grain_debt_charge_undo` is **dropped** (Revision 4, DBA N2): the conversion and its reversal always carry the owner as actor (D6.4), so they never land here.
- **Date of a resolution that writes** (Revision 6): `post` and `reverse_offset` take no date: the entry (and any offset change) is dated **today (Brasília), in today's month**, as D3.3; if today's month is closed (an early close), the resolution is refused with `period_closed` like every member action. The dialog shows "Data do lançamento: {hoje}".
- **Who** (aligned with the fragment, Security I-2 of Revision 6): **listing** needs owner or `shareholder_account:read` (read alone); **resolving** needs owner, or `shareholder_account:read` + `shareholder_account:post` (`post` also needs `settlement:create`, as D4.2). A `partner_id` filter naming another company's partner answers an empty page, never another company's data (SL-10). Routes `GET /shareholder-ledger-pending` (`finance_shareholder_ledger_pending_list`, `full_read`) and `POST /shareholder-ledger-pending/{id}/resolve` `{ resolution, reason?, version }` (`finance_shareholder_ledger_pending_resolve`, `closed`).
- **Shown** (Security N-2): unresolved items appear on the statement and on S0 as **"A lançar"** lines with their amounts, **outside** the balance and every total; the conversion preview flags `pending_items: n` for the sócio.
- **Database:** `resolved_entry_id` composite FK `(resolved_entry_id, company_id)` → entries; a trigger checks the resolved entry's `partner_id` and title (through its offset or settlement) match the item's; `resolution` CHECK `post`/`settled_elsewhere`/`reverse_offset` per cause; the `resolved_*`, `resolution*` columns set once together (all null or all set); `DELETE` and `TRUNCATE` only under the purge bypass.
- **Audit:** `finance.shareholder_ledger_pending.create` (cause, `title_id`, `event_id`, amount) and `.resolve` (resolution, reason, entry), `read_permission = shareholder_account:read`, amounts and reason personal.

## D5. Period close: the ledger is locked per month (Revision 2)

User rule: **a closed month locks the account up to its last closed month.** Revision 1 read it as a company-wide horizon with a range of keys. **Maestro's decision for round 1 (DBA F2, option (a)), recorded as D-A4 for the user to overturn:** the ledger is locked **per month**, exactly as ADR 0045 locks every non-account consumer (`fiscal`, `payroll`, `inventory`, offsets of D7.5):

- **One key.** A write takes `share_periods` on the one month of its governing date (the entry's `occurred_on`; for a reversal that removes an offset, also the offset's `settled_on` month, D2.3), as step −1 (ADR 0045 D1), then reads `finance.month_closes` for that month after the lock. A live close → 422 `period_closed` (`scope = shareholder_ledger`, "O mês {mm/aaaa} está fechado. Lance com uma data de um mês aberto.", proposed).
- **Through `PeriodTouch`:** one `PeriodTouch { company_id, month, account_id: None }` per month touched; ADR 0045's unit of work already checks the month close for it. No new field on `PeriodTouch`. A cash entry's transaction also meets the account horizon through ADR 0045's transaction trigger (an account stays locked up to its last closed month, as 0045 decided).
- **"Reabrir mês"** opens that month for the ledger, as for every other module.
- **Differences from the user's literal wording** ("locked up to its last closed month"; Revision 4, DBA N5), both recorded in D-A4: (1) months **before the first close** stay open for the ledger; (2) a month **reopened alone** ("Reabrir mês") is open for the ledger even while a later month is closed. A bank account keeps Revision 1's reading through ADR 0045's account horizon, so a cash entry in such a month is still refused by its account.
- **Late keys (DBA F7).** An event whose date moves to the first open month (D4.3, D6.4) learns that month only after reading the closes: it takes the extra key late, re-checks it after the lock, and repeats once if it closed meanwhile. ADR 0045 D1 accepts late keys (a deadlock only with a multi-month exclusive holder, detected by Postgres: 409 for a request, redelivery for an event).
- **Backstop:** `finance.shareholder_ledger_entries` `BEFORE INSERT` trigger takes the same shared key and raises `SC001` (`shareholder_ledger:<yyyy-mm>`) when the entry's month has a live month close; the `ledger` offset's settlements are covered by the entry (D4.1).
- **Events never refused:** D4.3 and D6.4 move the date to the first open month (ADR 0042 D2.R 2) and never change a closed month (D4.3). Member actions are refused.
- **Writer catalog** (ADR 0045 R2.10): every writer of `shareholder_ledger_entries` and `shareholder_ledger_pending` goes into `crates/finance/docs/period-close.md` with its refusal test.

## D6. Grain debt into R$ (S3; AC-15 to AC-19, AC-30, AC-31, AC-33; H-5, P-1)

### D6.1 One mechanism (ADR 0042 D6 + ADR 0046 D3.7)

The conversion **is** #127's charge for a sócio: `inventory` moves the whole open quantity of one product and harvest from the company's own stock to the sócio (purpose `ShareholderDebtCharge`, action `shareholder_charge`, `price_per_sack` typed), so the grain debt closes and physical stock adds up; `finance`, on that `MovementRegistered`, creates the `Sale` priced at `p` with no markup and its receivable (ADR 0046 G3a's typed-price branch, `sales.grain_debt_action_id` set), and, **in the same commit**, settles the receivable with a `ledger` offset and posts the `grain_debt_charge` debit = `round_half_up(quantity_grams × price_per_sack / 60_000)` (AC-17). Rejected: a ledger debit with no stock movement (the debt would stay negative in `inventory`, or `inventory` would need a "closed without movement" state that breaks D3.6 of ADR 0046 and the stock total), and a debit with no sale (P-1's reading: delivering company corn to the sócio is a sale).

### D6.2 Routes (`inventory`, owner only, built in S3)

- `POST /grain-debts/shareholder-charge/preview` (writes nothing) and `POST /grain-debts/shareholder-charge`, body `{ owner_id, product_id, harvest_id, price_per_sack, occurred_on, expected_open_quantity }`, the register adds `preview_token`. No `quantity` field: always the whole open quantity (Q-1).
- **Token** (Revision 2, Security M-5), #140 A11.5's construction with its own HKDF label `grain-debt-shareholder-charge-preview`:
  - HMAC over `company_id ‖ actor_id ‖ channel ‖ owner_id ‖ product_id ‖ harvest_id ‖ open quantity ‖ own balance of that product and harvest ‖ price_per_sack ‖ occurred_on ‖ the sócio's ledger balance ‖ expires_at` (15 min); fixed-width encoding, ids as bytes, `NULL` harvest as a marker;
  - `actor_id` and `channel` (`session` \| `assistant`) come **only from the `Actor`** the middleware built, never from the body or a header the client sets;
  - the preview answers `preview_token: null` to an assistant caller; the **register** called by an assistant connection answers **403** before reading the body;
  - the register recomputes the HMAC **after taking its locks** (the balance row `FOR UPDATE`, the own-stock row) from the rows it then reads; a different, expired, other-actor, other-channel or missing token → 409 `preview_stale` ("Os valores mudaram desde a prévia. Gere a prévia de novo."), nothing written; comparison in constant time.
- Checks: `require_user`, owner (403, body unread) → body → partner is a **current** sócio (`ShareholderDirectory`; 422 `not_a_shareholder`; AC-11 refuses a former one) → product `Grain` and not residue (ADR 0046 R7.3: quirera answers `residue_debt_grain_only`, "A quirera é cobrada em grão, nunca em dinheiro.") → under the lock: open quantity = `expected_open_quantity` (409 `grain_debt_changed`, AC-16's text "A dívida de grão mudou desde a prévia. Confira e confirme de novo.") → own stock of the same product and harvest ≥ the open quantity (`insufficient_stock`, ADR 0046 D4, pending H-5's outcome, D6.3) → `occurred_on`'s month not closed (pre-check through the new port, D6.5).
- **Preview answer** (AC-15): the debt (product, harvest, open sacas), the price (the S0 reference price prefilled by the screen), the value, `own_balance_before/after`, `own_stock_sufficient`, the sócio's ledger balance now and after (`ShareholderLedgerDirectory`, D6.5), and the token.
- **"Não cobrar"** in the same dialog (AC-31) is ADR 0046 D3.4's waive of that debt (the company's loss), never a new mechanism (ADR 0042 D4.3).
- **Reverse:** `POST /grain-debts/shareholder-charges/{action_id}/reverse` `{ reason }`, owner only, reason 10..200: the `Reversal` transfer (the sócio line `Always`, ADR 0046 D3.8). Pre-check through `SaleDirectory::charge_title_state`: any live settlement on the receivable **other than its own `ledger` offset or a `reversal`** → 422 `grain_debt_charge_has_settlements`. The generic `POST /movements/{id}/reverse` on it answers `movement_not_reversible` (`use_grain_debt_route`).

### D6.3 Production gates (H-5, P-1)

- **Simulation first (H-5).** Slice S3-P ships the **preview only**. With it, **the owner** runs the preview for S1's real corn debt on the screen (a preview writes nothing; the token is discarded), or, if the owner prefers, the Maestro has DevOps run the equivalent read-only SQL under `scvc_dryrun` as ADR 0043 §12.7 (Revision 2, Security L-6); nobody runs the API as the owner on his behalf. The figures go to the user privately. If it is `false` because the corn already left physically, the own-stock rule **goes back to the user** (question Q-26 (sócio), prepared below) before S3-R is built.
- **P-1 (sócio).** The register route is built in S3-R but answers 422 `shareholder_conversion_unavailable` ("A cobrança da dívida de sócio em R$ ainda não está liberada.", proposed) while the `app` setting `SHAREHOLDER_CONVERSION_ENABLED` is off (default off). DevOps turns it on only after the accountant's P-1 answer and the user's go; nothing in production is posted before.
- Until then S0 shows the reference value only (AC-19).

### D6.4 `finance` on the events

- **Charge event** (`Transfer`, purpose `ShareholderDebtCharge`, `grain_debt_action_id`, `price_per_sack`, `actor_user_id`, always set: the owner's route is the only writer): Sale + receivable (G3a) + `ledger` offset + `grain_debt_charge` entry (`created_by` = `actor_user_id`), one commit; idempotent through the inbox and `sales.grain_debt_action_id`. Date: the movement's business date, moved to the first open month if its month is closed (D5, late key). The sócio check is the route's (an event is never refused); a sócio removed between the route and the event still gets the debit (the owner decided it).
- **Reversal event** (its `actor_user_id` is the owner who reversed; the route is the only path): when the offset's month is **open**, the `ledger` offset reversed and the `reversal` entry posted, then the receivable's full `reversal` with `reason_code = 'grain_debt_charge_reversed'` (ADR 0046 R4.2 1, "Estornado"), the sale `Canceled`, one commit. A late extra settlement (the race of ADR 0046 R4.2 3) leaves the title as is, the sale `Reverted`, and the R2 worklist entry; the ledger reversal still happens. When the offset's month is **closed** (Revision 2, DBA F3): the offset, its settlement and the receivable stay as they are (the receivable stays settled through the ledger, never "Estornado" inside a closed month), the `reversal` entry is posted dated the first open month, the sale is `Reverted` and listed on the R2 worklist; the debt is back in `inventory` and the ledger nets to zero for it.

### D6.5 New port reads

| Port (consumer) | Method | `app` implements with |
|---|---|---|
| `ShareholderLedgerDirectory` (`inventory`) | `balance(company_id, partner_id) -> i64` | new `finance::find_shareholder_balance` (the month check uses `inventory`'s existing `ClosedPeriods` port, ADR 0045 D2) |
| `StockDirectory::negative_partner_balances` (`finance`) | already designed by #140 A5 / N6 | the quirera line of S0 (AC-33) |

### D6.6 Quirera and other residues (G-3, H-6, AC-33)

Owed in grain only: S0 and the statement header show "Quirera devida: {sc} sc", outside every R$ sum; no conversion (D6.2 refuses residue); "Não cobrar" per balance is ADR 0046 D3.4 as decided by R7-Q1 (a) (from the company's own residue stock, after S5 and DF-7). Paid in grain by a delivery of the residue product (ADR 0046 R7.4). This ADR adds nothing in `inventory` for it.

## D7. Fees: sócios exempt always (G-4, H-3, AC-33)

- `Settings::exempts_shareholder(partner_id)` becomes `partner_id ∈ shareholder_ids`, **ignoring** `shareholder_withdrawals_fee_free`. A rule forward: withdrawals created from the release on; existing withdrawals and fee receivables never change (E-9: the office waives them one by one with #140's "Não cobrar").
- The switch stays in the database and in `GET/PATCH /finance/settings` unchanged (no contract break, nothing dropped); the **Settings screen hides it** (frontend). `configuracoes.csv` keeps its column.
- Storage fees: not defined anywhere (`inventory` Pending item 1); when defined, the sócio exemption goes there.
- Amends ADR 0039 D1/D4 (D12).

## D8. Contracts: routes, permissions, assistant classes

All routes live in `shareholder_router` (`GrainMerchant` gate: a farm gets 404, AC-23), except the additions to existing `finance` and `inventory` routes. **Company kind of those additions** (Revision 3, Security L-9): `POST /titles` with a `shareholder` field in a farm → 422 `invalid` on `shareholder` ("Conta corrente de sócio é só da cerealista.", proposed), nothing written; the three `/grain-debts/shareholder-charge*` routes are mounted by `app` behind the same `GrainMerchant` gate (a farm gets 404); `POST /titles/{id}/shareholder-settlement` and the bill-link routes are in `shareholder_router`. One router test per addition with a farm company. Bodies `deny_unknown_fields`; texts trimmed; money in cents, quantities in grams. Full shapes: the OpenAPI fragment.

### D8.1 Routes

| Route | `operationId` | Who | Slice |
|---|---|---|---|
| `GET /shareholder-accounts` | `finance_shareholder_account_list` | owner or `shareholder_account:read` | S1-B |
| `GET /shareholder-accounts/{partner_id}/statement?from=&to=&page=&per_page=` | `finance_shareholder_statement_get` | same | S1-B |
| `GET /shareholder-entries/{id}` | `finance_shareholder_entry_get` | same | S1-B |
| `POST /shareholder-accounts/{partner_id}/entries` (`aporte`, `shareholder_draw`, `cash_settlement`) | `finance_shareholder_entry_register` | owner, or `shareholder_account:post` + `shareholder_account:read` + `transaction:create` (Revision 2, Security I-1: the entry creates a bank transaction); body carries a required `version` (Revision 2, DBA F8) | S1-B |
| `POST /shareholder-entries/{id}/reverse` | `finance_shareholder_entry_reverse` | as register; a `history` entry: owner only | S1-B |
| `POST /titles` + `shareholder` | `finance_title_register` (existing) | + `shareholder_account:post`; `charge: false` owner only | S2 |
| `POST /titles/{id}/shareholder-bill` / `POST /shareholder-bill-links/{id}/end` | `finance_shareholder_bill_link_register` / `_end` | owner (D3.3) | S2 |
| `POST /titles/{id}/shareholder-settlement` | `finance_shareholder_title_settle` | owner, or `shareholder_account:read` + `:post` + `settlement:create` | S4-T |
| `POST /grain-debts/shareholder-charge/preview` | `inventory_grain_debt_shareholder_charge_preview` | owner | S3-P |
| `POST /grain-debts/shareholder-charge` | `inventory_grain_debt_shareholder_charge` | owner | S3-R |
| `POST /grain-debts/shareholder-charges/{action_id}/reverse` | `inventory_grain_debt_shareholder_charge_reverse` | owner | S3-R |

- `{partner_id}` on the reads: a current sócio or a partner with entries in the company; anything else 404 (no oracle). Writes for a non-sócio: 422 `not_a_shareholder` ("Só um sócio cadastrado nas configurações tem conta corrente."); for a former sócio, every kind but `cash_settlement` and reversals: the same 422 (AC-11).
- **Title read deltas** (Revision 6): `GET /titles/{id}` also answers `partner_is_shareholder` (`true`/`false` for an owner or a `shareholder_account:read` caller, `null` otherwise; the `null` only keeps the field consistent with the other sócio fields, it is not an identity protection: Settings already lists the sócios to members; Security I-1) and `shareholder_bill_present` (`true` when a live bill link exists, for every `title:read` caller, with **no** sócio data: only that the bill is in a sócio's account, so a reader without the permission understands why the category is fixed); each settlement gains `offset_purpose` (`ledger` visible to every reader of the title, labelled "Baixa contra conta corrente de sócio") and `shareholder_entry_id` (owner or `shareholder_account:read`, `null` otherwise).
- `GET /titles/{id}` gains `shareholder_bill: { link_id, partner_id, partner_name, charge, reason } | null` (filled for an owner or `shareholder_account:read`, `null` otherwise, as ADR 0042 D8.4's `shareholder_mark`). `GET /settlements/{id}` and `GET /transactions/{id}` gain `shareholder_entry_id` under the same rule.
- **Transactions of origin `shareholder_ledger`** (Revision 3, Security I-3): `description` is fixed by kind, with **no name**: "Aporte de sócio", "Retirada de sócio", "Acerto em dinheiro com sócio", "Estorno de lançamento de sócio"; the sócio is reached only through `shareholder_entry_id` (answered under `shareholder_account:read`). `category_id` is the system category **"Conta corrente de sócio"** (system key `shareholder_ledger`, created lazily), which the category report, the expense report and every expense or income figure leave out with every amount, as the inter-company categories, so a retirada is never an expense and an aporte never revenue. Account balances and statements count them, as any transaction.
- **Settlements that are a live source key of a `history` entry** (Revision 5, Security low 2): `DELETE /settlements/{id}` and `PATCH /settlements/{id}` (and the ADR 0022 correction) answer 422 `settlement_in_shareholder_account` ("Esta baixa está na conta corrente de um sócio: estorne pela conta corrente.", proposed), nothing written, as SL-17 for transactions.
- Transactions of origin `shareholder_ledger` and transactions linked by a `history` entry: `PATCH`, `DELETE /transactions/{id}` and their correction answer 422 `transaction_is_shareholder_ledger` (AC-7: "Este lançamento é da conta corrente de um sócio: estorne pela conta corrente.").
- **CSV injection** (Revision 3, Security L-4): the browser CSV (FE-S1) applies `data_export/docs/contents-and-format.md`'s rule (line 48): a **text** cell starting with `=`, `+`, `-`, `@`, tab or CR gets a leading `'`; money and dates are never prefixed. A frontend unit test covers each leading character and a negative amount.
- **Statement export (AC-10, Q-7):** CSV and PDF are built **in the browser** from the statement JSON (and the S0 JSON), no download route: nothing new for the assistant to classify, no file stored. The designer fixes the layout. `export_company` gains `socios_conta_corrente.csv` (every entry, reversed and reversals included, with origin ids) and `socios_contas_por_conta.csv` (every bill link, ended ones included).

### D8.2 Concurrency

**Revision 2 (DBA F8, F9): one explicit order for every writer of a sócio's ledger.**

| Step | Lock | Taken by |
|---|---|---|
| 0 | none: body, permission, existence, **kind checks** (an entry's kind, a title's origin and partner, a former sócio), all before any lock | every writer |
| −1 | `share_periods` on the month(s) of D5 (sorted strings) | every writer |
| 1 | `pg_advisory_xact_lock(hashtextextended('shareholder_ledger:<company_id>:<partner_id>', 0))` (exclusive, one per sócio) | every writer of that sócio's entries (register, reverse, D3 hooks, D4.2, D4.3, D6.4, D9 apply) |
| 2 | the entry row `FOR UPDATE` | reverse only |
| 3 | the account row `FOR SHARE` (ADR 0045 R2.1, through the transaction trigger) | cash kinds and their reversals |
| 4 | titles `FOR UPDATE` in id order (ADR 0022 C4) | D3, D4 |
| 5 | inserts (offset, settlements, transaction, entry, source keys) | all |

- Step −1 before step 1 keeps ADR 0045's rule (period keys first). Step 1 is new and taken by nothing else, so it can't invert any existing order; a path that already holds titles (the settlement register of D3.2, the purchase pricing of D4.3) takes the sócio key **before** its title locks: those use cases know the sócio before locking (the title's partner / the bill link read at step 0). No path takes a title and then the sócio key; a test greps the use cases and runs the two concurrent orders.
- **`version` is required on register and reverse**: the number of entries of that sócio the client read, compared **under the step-1 lock**; a mismatch → 409 `conflict` ("A conta corrente mudou. Atualize e tente de novo."). This stops a double submit from posting twice. Hooks (D3.2, D4.3, D6.4, D9) take the lock but no client version.
- The unique index `(reversal_of)` stays as the database backstop for a second reversal (409).
- **Bill link vs payment** (Revision 4, DBA N3): ending or re-creating a bill link takes the sócio key (step 1) and then the title `FOR UPDATE` (step 4); the settlement register reads the link at step 0 to know the sócio, takes the sócio key, then the title lock, and **re-reads the link under the title lock**: if it changed since step 0 (ended, re-created, `charge` changed) → 409 `conflict`, nothing written. Both orders are in SL-19.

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
| `finance_settlement_remove` on a settlement with a live `on_behalf_payment` | unchanged (`write_s`) | — | refused for the assistant (422 `invalid`, "Estorne esta baixa na tela.") until S2-A's enricher line; a person needs `shareholder_account:post` too (D3.3; Security M-1) |
| `finance_settings_update` changing `shareholder_ids` | unchanged (`write_s`) | — | **refused for any assistant caller** (Revision 2, Security M-4): 422 `invalid` on `shareholder_ids`, "Altere os sócios na tela." (proposed); the other Settings fields stay as today |
| `inventory_grain_debt_shareholder_charge_preview` | `full_read` (allow-listed POST, `preview_token: null` for the assistant, as ADR 0046 D8.3) | Prévia da cobrança da dívida de grão do sócio | — |
| `inventory_grain_debt_shareholder_charge`, `_reverse` | `closed` | Cobrar dívida de grão do sócio em R$ / Estornar cobrança da dívida de grão do sócio | stay `closed` (owner, money, P-1) |

**How the API refuses the assistant inside a `write_s` or `write_pt` operation** (Revision 3, Security L-3): the use case reads `actor.assistant_connection_id()` from the authenticated `Actor` only (as #140 A12.7 L-2), never a header or a body field; refusals: reversing a `history` entry, the `shareholder` field on `finance_title_register`, a settlement and an estorno on a bill with a live charged link, a `shareholder_ids` change. One router test per refusal on a **`full` connection of an owner** (the strongest caller), each nothing written.

The MCP privacy filter drops every `balance_after` field; the statement's field is named **`running_balance`** and carries no payroll (`employee_payment` titles, payroll titles, payroll categories and employee payees never enter the ledger: D3.1, D4.1, D9), so it is allowed: the developer of S1-A adds `running_balance` to the filter's allow-list. **Revision 2 (Security M-2):** if the filter drops **any** entry of a statement (an id it treats as employee or payroll), it drops **every** `running_balance`, `opening_balance` and `closing_balance` of that answer, so consecutive balances can't reveal the dropped entry. Tests: a statement holding a payroll id (forced in a fixture) loses all three; a clean one keeps them; the register's `ledger_balance` follows the same rule.

## D9. History move (S5; AC-24, AC-24a, AC-24b; F-3, F-5, G-1..G-5, H-1, H-2, H-4)

Nothing existing is deleted, and nothing existing is edited **except** the category of the moved bills (H-1); past records move by **new rows** (offsets, entries, links), through a **dry run** and an **apply** that runs only after the user's "pode aplicar" on a named dry run.

- **H-1 is an `UPDATE` of existing titles (Revision 2, DBA F6).** Re-categorizing a bill to "Por conta de sócio" changes `finance.titles.category_id` of rows in production and the expense figures of past months. The user decided the rule (Q-22 (sócio), 2026-12-15), but by `production-data.md` each such update needs the user's **explicit approval of the listed titles**: it stays **pending the user's "pode aplicar" on the SH-3 list** of a named run (titles, months, totals before and after). Without it, the apply posts the ledger rows and leaves every category as it is. It runs through the use case (audited `finance.title.update` per title, before/after), never a migration.

### D9.1 Dry run (`docs/ops/checks/shareholder-history-dry-run.sql`)

Read-only, run exactly as ADR 0043 §12.7 (role `scvc_dryrun`, `BEGIN TRANSACTION READ ONLY`, ids as psql variables from the private ops note, output `0600` outside the repository, never committed). Per company and sócio it lists:

| Id | Check |
|---|---|
| SH-0 | fingerprints before: every account's balance and statement hash; the expense report and category report totals per month of 2026; S1's grain balances; the count and Σ of titles, settlements, transactions, offsets |
| SH-1 | S1's 23/09/2026 purchase payable (AC-24a): open, or settled (by which settlement and account); what the apply will post. **Open part:** a `history` credit through a `ledger` offset of its open amount. **Part already paid from an account** (Revision 2, DBA F6, Security L-5): the past settlement and its transaction are **never** reversed or removed (past account months never move); the apply posts a `history` credit for that part (the purchase, source title) and a `history` debit for the cash paid (source settlement, "Pago em dinheiro em dd/mm/aaaa"), so the ledger shows both facts and nets them, with no bank row on the apply day (see Revision 2 R2.3 for why no opposite transaction) |
| SH-2 | the loan (G-5): every record found for it (company, titles, settlements, transactions, inter-company payments), and what the apply will post: a `history` debit per record of **this** company; records found in another company are listed and not posted (Q-27 (sócio)) |
| SH-3 | each S0 mark of S1 (a payroll title, payroll category or employee payee is listed as **excluded**, never posted: Security M-2): the bill, its live settlements by month, the `on_behalf_payment` debits each will post, the month's state (open/closed); per open month the expense report and category report totals **before and after** the re-categorization (H-1); a bill in a closed month: listed, its category unchanged (Q-28 (sócio)) |
| SH-4 | double counting: every source key (D11.1 `shareholder_entry_sources`) the apply would write, against each other and against the keys already live; a transaction that belongs to a settlement counts as that settlement; a paid title counts as each of its settlements; a settlement of a `ledger` offset is excluded; must be 0 |
| SH-5 | S1's grain: the corn balance (opening corn 0 sc, H-2: "Saldo inicial: 0 sc, nada a lançar"), its reference value at the stored reference price, and the conversion's status (waits for P-1 and H-5; not posted by S5); the quirera owed in sacas (AC-33) |
| SH-6 | S2's aporte (AC-24b, Q-25 (sócio)): the record found (a transaction `In`, or a title), and the `history` credit **linked to it** that the apply will post; never a second `In` |
| SH-7 | the resulting balance of each sócio in R$ and the sacas owed apart |

### D9.2 Apply (ops command, slice S5-A)

`app` ops command `ops shareholder-history-apply --company … --run-id … --member … --approved <file>` calling one `finance` use case `ApplyShareholderHistory`, never raw SQL. **The actor** (Revision 3, Security L-7): the command resolves `--member` and refuses unless he is a **current owner** of `--company` (`OwnerDirectory::is_owner`, read at start and again inside the commit); the audit records channel **`ops`** and the host user; the run is bound to the approved `--run-id` and to the SHA-256 of the approved file (both in the audit; a file whose hash differs from the one recorded when the user said "pode aplicar" is refused); the input file stays `0600` in `~/private/dryruns/`, outside every worktree, and is deleted after SH-0 after-check passes (kept only if the run is refused, for the report). It takes the **list approved by the user** (the dry run's output ids, passed as a private file), re-reads every item under the locks (D8.2 order), **re-runs SH-4 under those locks** (Revision 2, Security M-3) and the payroll exclusion of D3.1, refuses the whole run if anything differs from the approved list (fingerprint per item) or SH-4 finds anything, and in **one commit per sócio**:
1. SH-1: the open part: a `ledger` offset + `history` credit (`history_source = title`); the paid part: the two `history` entries of SH-1, no bank row.
2. SH-2: `history` debits linked to their source records (unique per source: SL-18), or, only with Q-27 (sócio) (b), one source-less `history` debit with its description.
3. SH-3: per marked bill: end the S0 mark (`unmark_reason` "Lançado na conta corrente", ADR 0042 D7), create the bill link `charge: true` with `source = history`, re-categorize to "Por conta de sócio" **only with the user's explicit approval of that title (H-1 above) and only when no live settlement of the title is under a closed account horizon** (ADR 0045 refuses the category change otherwise, and the item is then a SH-3 closed-month line), and one `on_behalf_payment` entry per live settlement (`settlement_id` set, `history` flag in the description).
4. SH-6: the `history` credit linked to S2's existing record (`history_source = transaction` or `title`).
- **Dates:** every entry and `ledger` offset of the apply is dated **the apply day** (Brasília); the original date goes in the description ("Compra de 23/09/2026"). Past months' account balances never move; only H-1's category change touches past months' expense figures, which the user approved.
- Audit: one `finance.shareholder_history.apply` per sócio (`after`: every row written, the run id), plus each row's own audit action.
- Then SH-0 runs again; any fingerprint difference other than the listed rows stops the run and is reported (INV SL-13).
- **Ordering risk:** H-1 and AC-24 need the affected months open. #129 (ADR 0045) can close them first. The Maestro schedules S5-A **before** the first month close of 2026 in production, or the user accepts the closed-month lines of SH-3.

### D9.3 What S5 never does

No conversion (that is S3 after P-1); no past retirada (E-3); no salary, no Marco-Filho stored corn, no Hiperagro or CTR2610 (E-6, E-7); no encontro between the Cerealista and the Fazenda (G-1); no opening stock entry (H-2).

## D10. Audit, export, purge, privacy

- **Audit actions** (`ActionPerformed`, subject the sócio, `read_permission = "shareholder_account:read"`): `finance.shareholder_entry.create`, `.reverse`; `finance.shareholder_bill_link.create`, `.end`; `finance.shareholder_title.settle` (the offset, settlement and entry); `finance.shareholder_history.apply`; `finance.shareholder_ledger_pending.resolve`. **Settings** (Revision 2, Security M-4): `finance.settings.update` carries `shareholder_ids` **before and after** in full (ids and names; personal fields `/shareholders/*/partner_name` and `/shareholder_ids/*` in `before` and `after`, Revision 4, Security N-4), subject each partner added or removed, so who made someone a sócio (and opened his ledger to entries) is always traceable. **Separate records** (Revision 3, Security L-1): a bill registration, a payment and an estorno that touch a ledger emit, in the same commit, their own `finance.shareholder_bill_link.create` / `finance.shareholder_entry.create` / `.reverse` records (`read_permission = shareholder_account:read`); the `finance.title.register`, `finance.settlement.register` and `finance.settlement.remove` records (`title:read` / `settlement:read`) carry **only the ids** (`shareholder_bill_link_id`, `shareholder_entry_id`), never the sócio's id, name, amount or reason. A test reads each record as a `title:read`-only auditor and finds no sócio data.
- **Personal fields** (AC-9; Revision 3, Security L-2): entries: `/amount`, `/description`, `/reason`, `/partner_id`, `/partner_name`, `/running_balance`, `/ledger_balance`; bill links: `/partner_id`, `/partner_name`, `/reason`, `/ended_reason`; `finance.shareholder_title.settle`: the entry's paths plus `/title/description`; `finance.shareholder_history.apply`: `/entries/*/description`, `/entries/*/amount`, `/entries/*/reason`, `/links/*/reason`, `/links/*/ended_reason`, `/marks/*/unmark_reason`, `/titles/*/description`, and `/partner_name` wherever a name is copied; pending items: `/amount`, `/partner_id`. A test asserts each path is in `personal_fields`.
- **No logs** (as #140 A12.3): reasons, descriptions, amounts and partner names of the ledger, links and pending items are never written to logs or tracing spans (ids only); a test captures the spans of each write and finds none of them.
- **Company purge:** `shareholder_ledger_entries` and `shareholder_bill_links` deleted by `company_id` under the purge bypass (D11.1), before `transactions`, `settlements`, `offsets`, `titles` (FKs).
- **Partner purge (LGPD):** entries keep the partner id (money history, as movements and titles do); free texts are anonymized only through the audit's personal-field path. **The ledger's own `description`, `reason`, and the links' `reason`/`ended_reason` can't be anonymized in place** (update-forbidden, legal retention of money records): they are added to the texts scanned by #91's partner-purge name review (Revision 3, Security I-2), so a purge lists any ledger text that names the purged person for the owner's decision.
- **Single-title purge** (`purge_title`): a title with a live bill link or a `ledger` offset → 422 `title_in_shareholder_account` ("Esta conta está na conta corrente de um sócio e não pode ser excluída definitivamente.", proposed).

## D11. Data model and migrations (additive only)

All versions taken at build time, after every `finance` migration on `main` and on open branches (Delta 11 rule 1); each starts with `SET LOCAL lock_timeout = '5s'`; each down refuses while a row it would lose exists. **No migration changes an existing row**; the history move (D9) is a use case after "pode aplicar", and its only `UPDATE` of existing rows (H-1's categories) waits for the user's explicit approval of the listed titles (D9). Nothing in production changes before the user says "pode aplicar" for S5, and the conversion stays off until P-1 (D6.3).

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
| pair_of | `uuid NULL` | Revision 5 (DBA R2): composite self-FK `(pair_of, company_id)` → `(id, company_id)`; `UNIQUE (pair_of)`; CHECK `pair_of IS NULL OR kind = 'history'`; the trigger requires the pair to be mutual, opposite directions, same amount, same commit |
| reversal_of | `uuid NULL` | FK `(reversal_of, company_id)` → self; `(kind = 'reversal') = (reversal_of IS NOT NULL)` |
| reason | `text NULL` | `(kind = 'reversal') = (reason IS NOT NULL)`; trimmed 10..200, no control character (#140's shared guard function) |
| created_by | `uuid NOT NULL` | always a member (Revision 2, DBA F4; D4.5 for events without one) |
| created_at | `timestamptz NOT NULL` | |

Shape CHECKs (Revision 2, explicit per kind, DBA F5):
- `aporte`, `shareholder_draw`, `cash_settlement` ⇒ `transaction_id NOT NULL`, `settlement_id`, `offset_id`, `history_source_*`, `reversal_of`, `reason` NULL;
- `on_behalf_payment` ⇒ `settlement_id NOT NULL`, the other origin columns, `reversal_of`, `reason` NULL;
- `title_settlement`, `grain_sale`, `grain_debt_charge` ⇒ `offset_id NOT NULL`, the other origin columns, `reversal_of`, `reason` NULL;
- `history` ⇒ `history_source_kind NOT NULL`, `reversal_of`, `reason`, `settlement_id` NULL; `pair_of` optional (SH-1 only); `offset_id` set iff it settles an open title amount (source kind `title`); `transaction_id` set iff the source kind is `transaction`;
- `reversal` ⇒ `reversal_of NOT NULL`, `reason NOT NULL`, `settlement_id`, `offset_id`, `history_source_*` NULL; `transaction_id` set iff the reversed entry is a cash kind (checked by the trigger, which reads the reversed row).

Indexes: `(company_id, partner_id, occurred_on, created_at, id)` (statement, balance); `UNIQUE (reversal_of) WHERE reversal_of IS NOT NULL`; `UNIQUE (transaction_id) WHERE transaction_id IS NOT NULL`. The per-column uniques of Revision 1 are replaced by the source table below.

**`finance.shareholder_entry_sources`** (S1-M; Revision 2, DBA F5 + Security M-3): **one normalized source key per record that a ledger entry represents, unique across every kind.** Columns: `company_id`, `source_key text NOT NULL`, `entry_id` FK `(entry_id, company_id)` → entries, `released_by_entry_id uuid NULL` (the reversal that released it). `UNIQUE (company_id, source_key) WHERE released_by_entry_id IS NULL`; `UNIQUE (entry_id)`. Keys, computed by one Rust function and re-checked by the insert trigger from the entry's columns:

| Entry | `source_key` |
|---|---|
| cash kinds | `transaction:<its new transaction>` |
| `on_behalf_payment`, `history` from a settlement | `settlement:<settlement_id>`; a `history` source settlement that belongs to **any** `ledger` offset is refused (`shareholder_history_source_in_ledger`; it already holds `offset:<o>`; Revision 4, Security N-1) |
| `history` from a transaction | `settlement:<id>` when the transaction's origin is `settlement` (normalized to its settlement); refused when its origin is `shareholder_ledger` (already a ledger row); else `transaction:<id>` |
| `title_settlement`, `grain_sale`, `grain_debt_charge`, `history` with an offset | `offset:<offset_id>` (the installment amount is already bounded by the title) |
| `history` from a title with no offset (a part already paid, D9 SH-1) | **one `settlement:<s>` key per live settlement that paid it** (Revision 4, Security N-1: a paid title is normalized to its settlements, so it can't enter again as SH-2's title, SH-3's per-settlement debit or a settlement history entry); SH-1's paired debit (below) holds no key of its own |
| `history` with source `none`, `reversal` | no key; a reversal sets `released_by_entry_id` on its original's key (the only `UPDATE` allowed, from NULL, trigger) |

**Revision 4 (Security N-1, N-3):** `UNIQUE (entry_id)` is dropped (a paid title has one key per covered settlement). A deferred constraint trigger checks at commit that every keyed non-reversal entry has **at least one** row, that a title-paid `history` entry's keys are exactly **the title's live settlements that are not settlements of a `ledger` offset** (Revision 5, DBA R1; the same rule as SH-4) and their `amount + interest − discount` sum to the entry's amount, and every other kind has exactly one. **SH-1's pair:** the paid part is a credit (the purchase, keyed by its settlements) and a debit (the cash already paid) tied by `pair_of` (D11.1 column; both rows in one commit, opposite directions, same amount = Σ over the covered settlements of `amount + interest − discount`, the cash actually paid); the debit holds no key and the trigger requires its pair to hold the key of its source settlement. **Reversing either member through D2.3 reverses both in one commit** (two `reversal` entries; Revision 5, DBA R2). **Release** (Security N-3; Revision 5, DBA R3, pick: the trigger does it): the release is performed **only by the `AFTER INSERT` trigger of a `reversal` entry**, which sets `released_by_entry_id = NEW.id` on the keys of `NEW.reversal_of` (same company); any other `UPDATE` of the column is refused (a `BEFORE UPDATE` trigger allows it only when `pg_trigger_depth() > 1` and the new value is a reversal of this key's entry), so no application path, savepoint or later transaction can release a key; composite FK `(released_by_entry_id, company_id)` → entries; `DELETE` and `TRUNCATE` follow `guard_shareholder_ledger()` (purge bypass only). Every entry of one reversal releases all its keys. Postgres tests, one per cross-kind pair: `on_behalf_payment` × `history`-settlement; `on_behalf_payment` × `history`-transaction of that settlement; `history`-transaction × cash (refused: `shareholder_ledger` origin); `title_settlement` × `history`-title-paid; a released key re-entered after a reversal (allowed); two concurrent writers of the same key (one 409); **Revision 4:** a `history`-title-paid × a `history`-settlement of one of its settlements (refused); a `history`-title-paid × SH-3's `on_behalf_payment` of one of its settlements (refused); a `history`-settlement whose settlement belongs to a `ledger` offset (refused); a release by a reversal of another entry, of another company, or from an earlier transaction (refused).

**`finance.shareholder_ledger_pending`** (S4-G; D4.5): columns and rules as D4.5; `UNIQUE (event_id)`; `UNIQUE (offset_id) WHERE resolved_at IS NULL AND cause = 'closed_month_offset'` (Revision 5, DBA R3). When a `grain_sale_undo` item turns into `closed_month_offset`, the `grain_sale_undo` row is resolved **before** the new row is inserted, in the same commit.
Triggers (one function `finance.guard_shareholder_ledger()`): `BEFORE UPDATE` always refused; `BEFORE DELETE` only under the company purge bypass, exactly ADR 0042 D9.R's `finance.purging_company = '<company>:<txid>'` check; `BEFORE TRUNCATE` refused; a `reversal_of` pointing to a `reversal` refused; `BEFORE INSERT` month-close probe under the shared key (`SC001`, D5).

**`finance.shareholder_bill_links`** (S2-M): `id`, `company_id`, `title_id` FK `(title_id, company_id)` → `titles`, `partner_id`, `charge boolean NOT NULL`, `reason text NULL` (`charge = (reason IS NULL)` for the creation reason; 10..200), `source text NOT NULL DEFAULT 'launch'` CHECK `launch`/`history`, `created_by NOT NULL`, `created_at`, `ended_by`, `ended_at`, `ended_reason` (all three null or all set). `UNIQUE (title_id) WHERE ended_at IS NULL`; index `(company_id, partner_id) WHERE ended_at IS NULL`. `UPDATE` allowed only on the three `ended_*` columns from NULL (trigger, as `account_period_closes`); `DELETE` only under the purge bypass.

### D11.2 Widened shared objects (by content, ADR 0025 Delta 11; no approval needed: widenings)

| Slice | Migration | Content |
|---|---|---|
| S1-M | `<v>_add_shareholder_ledger` | the ledger table, indexes, triggers; `transactions_origin_check` widened with `shareholder_ledger` by content (Revision 2, DBA F10: accepted texts are exactly `main`'s set `{intercompany, manual, settlement, transfer}` and that set + `shareholder_ledger` (idempotent); no open branch adds a transaction origin today; a branch that does later adds its own variants to both guards, owned by that wave's integration task; any other text raises naming it; down refuses while a row has `shareholder_ledger`, then restores `main`'s text) |
| S1-M | `<v>_validate_shareholder_ledger` | `VALIDATE` of the widened CHECK |
| S2-M | `<v>_add_shareholder_bill_links` | the links table; nothing on `titles` (the system category is created lazily by code, `finance.category.register_system`) |
| S4-M | `<v>_add_offsets_ledger_purpose` | **only** `offsets_purpose_check` + `'ledger'` (Revision 2, DBA F4: `ledger` rows fit Q-A's non-barter branch of `offsets_purpose_shape` and `offsets_reversal_shape` as they are, since `created_by`, `reversed_by` and `reversal_reason` are always set; neither shape CHECK is touched). Guard (Revision 2, DBA F1): `CREATE OR REPLACE FUNCTION finance.assert_offsets_checks_known()` (#140 A11.1's shared function) with its accepted set extended by every current variant **± `ledger`**; the migration calls it **before** the change and **after** the re-add; then proof `… IS NOT TRUE` = 0, drop and re-add `NOT VALID`. Down: refuses while a `ledger` row exists, restores the previous function body by `CREATE OR REPLACE` and the previous CHECK text, calls it. Also the deferred constraint trigger of D4.1. Both-orders tests against every other wave touching the function |
| S4-M | `<v>_validate_offsets_ledger_purpose` | `VALIDATE` |
| S3-M | (ADR 0046) `transfer_purpose` + `shareholder_debt_charge`, `grain_debt_actions.kind` + `shareholder_charge`, by content | built in S3 per ADR 0046 D2.2 |

No `NOT NULL` over existing rows, no unique index over existing rows, no value removed. Every existing offset stays as it is (`barter` and whatever M1 and #140 wrote).

## D12. What other ADRs' owners fold (nothing here edits them)

| ADR | Change |
|---|---|
| 0042 | D7 replaced by this ADR; `offsets.ledger_entry_id` withdrawn (the link is `shareholder_ledger_entries.offset_id`); D1's `ledger` row points here; D2.7 exception for system `ledger` offsets (D4.1); D8.3 item 1's `ledger_balance` rule (D2.2) |
| 0045 | the ledger is one more per-month consumer (D5, Maestro's decision on DBA F2): no change to `PeriodTouch`; `shareholder_ledger_entries` and `shareholder_ledger_pending` join the writer catalog and the purge order; the late-key case of D5 is listed with the competence planner's; the transaction origin `shareholder_ledger` is a normal locked transaction |
| 0046 | D3.7 detailed by D6 (routes, preview token label, reverse route, `SHAREHOLDER_CONVERSION_ENABLED`); `ShareholderLedgerDirectory` port; R4.2 2's pre-check excludes the receivable's own `ledger` offset |
| 0039 | D1: `exempts_shareholder` ignores the switch (G-4); D4: the switch is hidden on the screen, field and column kept (H-3) |
| #140 amendment | none (the ledger never writes `not_charged`; a bill "Não cobrar" is D3's link) |
| all ADRs touching `finance.offsets` CHECKs (0042 and its #140 amendment, 0043, 0046, 0047) | Revision 2 (DBA F1): every one widens `offsets_purpose_check` (and any other `offsets_*` CHECK) **only** through the one shared function `finance.assert_offsets_checks_known()`, by `CREATE OR REPLACE` adding its value as an optional variant, called before and after; its down restores the previous body. **The integration task of each wave owns that function** (one writer per wave), and runs the permutation test of every merged order |
| 0044 | Revision 2 (DBA F12): a partner merge **never repoints** `shareholder_ledger_entries.partner_id`, `shareholder_bill_links.partner_id`, `shareholder_entry_sources` or `shareholder_ledger_pending.partner_id`: a merge involving a partner with ledger rows (or a current sócio) is refused (422, text by 0044's owner) until the user decides how a sócio's ledger follows a merge |

## D13. Slices (each ≤ 1 day), entry criteria, owners

`finance` has one owner at a time (root `CLAUDE.md`); the Maestro sequences the finance lane across ADRs 0041–0047. **D-9: no code before #123 is in production** (spec) applies to every finance slice below.

| # | Slice | Owner (`Owns:`) | Size | Entry criteria | Tier |
|---|---|---|---|---|---|
| D-UX | screens: "Financeiro › Conta corrente de sócios" (list, statement with "Estornado", CSV/PDF), entry dialog (three kinds), reversal dialog, "Por conta do sócio" on the payable form with "Não cobrar", "Baixar contra a conta corrente", "Cobrar em R$" preview with own stock and "Não cobrar", Settings without the switch | ux-ui-designer | 1 d | this ADR | fast |
| D-DBA | review D11 | Database Architect | ½ d | this ADR | top |
| D-SEC | review D3.1 (owner gate merged with the register), D8.3, D9.2, D10 | QA [Security] | ½ d | this ADR | top |
| D-PO | SA and module docs aligned with D2–D9 and the proposed texts; **also** (Revision 4, DBA N4) spec AC-24a on `agent/po-socio` and SA's History section rewritten to D-A16 (SH-1's part already paid: two history entries, no bank row, no estorno da baixa) and to H-1 pending explicit approval | product-owner | ½ d | this ADR | fast |
| **S0-F** | D7: `exempts_shareholder` always; test that the switch changes nothing; frontend hides the switch (FE part in S0-FE) | backend-dev (`finance`) | ½ d | #123 in production; finance lane free | fast |
| **S1-M** | D11 ledger table, triggers, origin widening (+ validate) | backend-dev (`finance`) | ½ d | D-DBA; ADR 0045 S1 on `main` for the month-close trigger (else the trigger lands with ADR 0045's migration, as ADR 0043 §15) | top |
| **S1-B** | entity, kinds, cash register, reverse, reads/statement, `PeriodTouch` ledger, transaction-route refusals, position `ledger_balance`, audit, export, purge | backend-dev (`finance`) | 1 d | S1-M | top |
| **S1-A** | Integration: `openapi.json`, `assistant-operations.txt` (3 `full_read`, writes `closed`→`write_s` with enrichers), MCP enrichers and `running_balance` allow-list, `data_export` docs | backend-dev (Integration) | 1 d | S1-B approved by backend-qa | top |
| **S2-M/S2** | links table; register with `shareholder`; system category; debit on payment; estorno; correction refusal; title-edit guards; reports exclusion; link end/re-create; mark vs link | backend-dev (`finance`) | 1 d + ½ d | S1-B | top |
| **S2-A** | settlement enricher line; `finance_title_register` field refusal for assistants | Integration | ½ d | S2 | fast |
| **S4-M/S4-T** | `ledger` purpose migration; `POST /titles/{id}/shareholder-settlement`; offset reversal via entry; D2.7 behaviour | backend-dev (`finance`) | ½ d + 1 d | S1-B; ADR 0042 M1-schema and revision R's `reversal` on `main` | top |
| **S4-G** | grain-sale credit at every pricing point, undo paths, event date rule, closed-month event undo (D4.3), `shareholder_ledger_pending` table and worklist (D4.5) | backend-dev (`finance`) | 1 d | S4-T; A-7 in `withholdings` for AC-20a's "S/ Nota" case only | top |
| **S3-P** | conversion preview (inventory), `ShareholderLedgerDirectory` port + `finance` queries | backend-dev (`inventory`), then (`finance`) for the two queries | 1 d + ½ d | ADR 0046 G1, G2 on `main` | top |
| S3-SIM | the **owner** runs the preview on S1's real debt on the screen, or DevOps runs the equivalent read-only SQL under `scvc_dryrun` (Revision 2, Security L-6); figures to the user privately | owner (or DevOps + Maestro) | ½ h | S3-P deployed | — |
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
| SL-5 | An entry or `ledger` offset dated in a closed month is refused (422 by the use case, `SC001` by the trigger for a direct insert); concurrently with that month's close, never a committed entry in a committed closed month (many runs); a month reopened alone accepts entries in it; an open month before the first close accepts entries (D-A4); a member's reverse of a `title_settlement`/`history` entry whose offset's month is closed → 422, nothing written; an event undo in that case leaves the closed month's offset and settlements byte-identical and posts the `reversal` entry in the first open month; an event date moved to the first open month that closes meanwhile takes the next one (late key) | Postgres, concurrency |
| SL-6 | A former sócio takes only `cash_settlement` and reversals; every other kind, and a non-sócio, → 422 `not_a_shareholder`, nothing written | use case |
| SL-7 | A sócio's withdrawal created after the release has no fee whatever the switch; withdrawals and receivables created before are byte-identical after the release; `PATCH /finance/settings` still stores the switch | use case + Postgres |
| SL-8 | A charged bill: each payment (any kind of D3.2) posts one debit = amount + interest − discount; estorno posts its reversal; correction in place refused; an unpaid bill debits nothing; `not_charged` and "Perdoado pelo credor" debit nothing; the bill is in neither report, with every amount; a `charge: false` bill stays in both; **estorno of a settlement with a live `on_behalf_payment` and removal of a bill with a live `charge: true` link without `shareholder_account:post` → 403, nothing written (owner passes); the assistant's `finance_settlement_remove` on it → refused** (Security M-1, M-6) | use case + Postgres |
| SL-9 | For every `ledger` offset at commit: Σ live settlements = its entry's amount, exactly one non-reversal entry; offset removed ⇒ entry reversed; entry reversed with the offset live only while an unresolved `closed_month_offset` item names both (persisted, DBA N1); **reopen-then-touch:** after "Reabrir mês" the item still holds the invariant, `reverse_offset` removes the offset with no new entry, the item resolves and the title follows its ordinary undo; any other write touching that offset still passes; `POST /offsets/{id}/reverse` and `DELETE /settlements/{id}` on it → 422; every `ledger` offset has `created_by`, and `reversed_by` + `reversal_reason` when removed | Postgres |
| SL-10 | Company isolation: every read and write of this ADR with another company's partner, title, entry, account or link → 404/422, nothing written; composite FKs refuse a cross-company row; `GET /shareholder-ledger-pending?partner_id=` naming another company's partner → 200 with an empty page | Postgres |
| SL-11 | Permissions and channels: without `shareholder_account:read` → 403 on every read; writes per D8.1 (a cash entry also needs `transaction:create`, Security I-1); `charge: false` by a non-owner → 403 and **no title**; integration key → 403; a `read` connection never reaches the routes; the `closed` operations refused; the assistant's `shareholder` field, settlement and estorno on a charged bill refused until their slices; **any assistant `PATCH /finance/settings` changing `shareholder_ids` → 422, nothing written; a person's change is audited with `shareholder_ids` before and after** (Security M-4) | use case + API |
| SL-12 | Migrations: every existing row of `transactions`, `offsets`, `titles`, `settlements` identical before and after (hash); the widened CHECKs accept every accepted prior text in both orders; downs refuse while a new value exists | migration tests |
| SL-13 | S5: the dry run's "before" equals production; the apply writes exactly the approved list (one extra or missing item → whole sócio refused, nothing written); SH-0 after = before except the listed rows; rehearsed only on a restored backup | ops |
| SL-14 | Conversion: debit = `round_half_up(q × p / 60_000)`; one Sale, one receivable, one `ledger` offset, one entry; reversal (open month) → entry reversal, offset removed, receivable "Estornado" (`grain_debt_charge_reversed`), never deleted; reversal event in a closed month → offset and receivable untouched, reversal entry in the first open month, sale `Reverted`; quirera refused; own stock short → `insufficient_stock`, nothing written; the register answers `shareholder_conversion_unavailable` while the switch is off. **Token (Security M-5):** a register with a token of another actor, another channel, another company, an expired one, none, or one whose balance, own stock, price, date or ledger balance changed after the preview → 409 `preview_stale`, nothing written; the check runs after the locks (a change committed between preview and register is caught); an assistant register → 403 before the body; the assistant preview → `preview_token: null`; a body field naming the channel or actor → 422 (`deny_unknown_fields`) | Postgres + use case |
| SL-15 | No double counting on S0: a bill linked is never also a mark; S5 ends the mark in the commit that links it; a title settled against the ledger leaves `open_payables`/`open_receivables`; a converted grain debt leaves `grain_debts` | use case |
| SL-16 | A sócio's purchase priced after S4: payable = net, settled by `ledger` in the same commit, `grain_sale` credit = payable; its undo reverses the credit first; an **event** undo whose offset's month is closed leaves that month byte-identical and posts the reversal in the first open month, the purchase `Reverted`; a member's undo then → 422 `period_closed` (DBA F3); a pricing or undo event with no member writes no ledger row and one `shareholder_ledger_pending` item (once per event); a purchase priced before S4 unchanged | use case + Postgres |
| SL-17 | No path removes a transaction linked by a ledger entry (`transaction_is_shareholder_ledger`); the purge of a title in the ledger is refused; DELETE/PATCH of a settlement that is a live history source key → 422, nothing written (Revision 5) | use case |
| SL-18 | A source record enters a ledger at most once across every kind (Revision 4: paid titles normalized to their settlements; settlements of `ledger` offsets refused as history sources; release pinned to its own reversal), by the normalized key of `shareholder_entry_sources` (a transaction of a settlement counts as that settlement); one Postgres test per cross-kind pair of D11.1; a released key can enter again; the S5 apply re-runs SH-4 under its locks (Security M-3); Revision 5: a title-paid key set excludes settlements of `ledger` offsets; a `pair_of` to a non-history row, a second pair, or a non-mutual pair refused; reversing one pair member reverses both; a direct `UPDATE` of `released_by_entry_id` refused | Postgres |
| SL-19 | Lock order (DBA F9; Revision 4, DBA N3: a link end/re-create racing a payment on the same bill, both orders, ends either with the payment's 409 or with the payment seeing the final link): every writer takes the locks of D8.2 in that order; kind and permission checks run before the first lock (a request refused at step 0 takes no lock); two concurrent writers in opposite flows (a settlement of a charged bill and a reversal of the same sócio's entry; a purchase pricing and a cash entry of the same sócio) never deadlock in many runs; a stale `version` on register or reverse → 409, nothing written | Postgres, concurrency |
| SL-21 | Only the owner-only conversion use case of `inventory` emits a movement with purpose `ShareholderDebtCharge` (enumeration over every writer of `inventory.movements` and the batch; `POST /movements` with it → `invalid`); `finance` trusts that event only with `grain_debt_action_id` of kind `shareholder_charge` (Security I-3) | inventory + finance |
| SL-23 | Pending items (DBA N2, Security N-2): each cause's state while open and each resolution; `post` of `grain_sale_undo` through D2.3 only with the item; `settled_elsewhere` writes no entry and is refused (422) while the payable has an open amount; non-owner without `read`+`post` → 403; mismatched `resolved_entry_id` (other partner, other title, other company) refused by the trigger; items shown "A lançar" outside every balance and total | use case + Postgres |
| SL-22 | Revision 3 tests: audit records of title/settlement carry only ids (L-1); every personal path (L-2); no ledger text in spans (L-2); assistant refusals by router test on a full owner connection (L-3); CSV prefix (L-4); ops command refuses a non-owner member and a changed approved file (L-7); farm: 422 on the `shareholder` field, 404 on the conversion routes (L-9); `shareholder_ledger` transactions have the fixed description and are in no report (I-3) | use case + router + frontend |
| SL-20 | Payroll never enters (Security M-2): an employee payee, a payroll category or a payroll title is refused at bill registration, link, D4.2, SH-3 and apply; a statement or position with any entry dropped by the MCP filter loses every running, opening and closing balance | use case + mcp |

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
| D-A4 | **Revision 2 (Maestro, DBA F2 (a)):** the ledger is locked per month like every non-account consumer of ADR 0045 (one key; "Reabrir mês" opens that month). Two differences from the user's wording (Revision 4, DBA N5): an open month before the first close accepts entries, and a month reopened alone accepts entries while a later month is closed (a cash entry is still refused by its account's horizon). The user may overturn it for Revision 1's horizon (every month up to the last closed one) | one lock model across modules; no late multi-month keys |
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
| D-A15 | Revision 2: an event with no member writes no ledger row; it lands on the D4.5 worklist (DBA F4 required authors on every ledger row) | every money row names a person |
| D-A16 | Revision 2: SH-1's part already paid from an account is shown as two `history` entries (credit and debit), with no bank row on the apply day (Maestro's "opposite transaction" reading not taken; see R2.3) | a transaction must match the bank statement (ADR 0045) |
| D-A17 | Revision 2: one advisory lock per sócio ledger (D8.2 step 1) | the required `version` needs a serialization point |

## Revision 2 (2026-12-16): review round 1

Reviews on `3ba9f846`: QA [Security] **approve with changes** (6 M, 9 L, 3 I); Database Architect and Code Reviewer **changes requested** (2 H, 6 M, 5 L). The Maestro decided F1, F2, F3, F4, F5/M-3, F6/L-5, L-6, L-8 and I-1 for this round (below). Edits are in place; this table maps each finding to its change.

### R2.1 Finding → change

| Finding | Decision | Change |
|---|---|---|
| DBA F1 | Maestro: the shared guard function | D11.2 S4-M: `CREATE OR REPLACE finance.assert_offsets_checks_known()` + `ledger`, called before and after, down restores and refuses while a `ledger` row exists; D12: every ADR touching `offsets` CHECKs goes through that one function, owned by each wave's integration task |
| DBA F2 | Maestro: option (a), per-month lock | D5 rewritten (one key, month close, "Reabrir mês" opens it, no `PeriodTouch` change); D-A4 rewritten as a decision the user can overturn; SL-5; D12 row for 0045 |
| DBA F3 | Maestro: member refused, events append-only in the first open month | D2.3 (member's reverse refused when the offset's month is closed), D4.1 commit invariant exception, D4.3 and D4.4, D6.4 (conversion reversal in a closed month); SL-5, SL-9, SL-14, SL-16 |
| DBA F4 | Maestro: authors required, no shape widening | D2 `created_by` NOT NULL; D4.1 author bullet; D4.3, D6.4 actors; new D4.5 worklist for events without a member; D11.1; D11.2 S4-M widens only `offsets_purpose_check`; SL-9, SL-16; D-A15 |
| DBA F5 + Security M-3 | Maestro: one normalized source key; explicit reversal shape; SH-4 under locks | D11.1 `shareholder_entry_sources` (side table, chosen over a generated column so a transaction of a settlement normalizes to the settlement and a reversal can release a key) and per-kind shape CHECKs; D2.1 reversal row; D9.1 SH-4, D9.2 re-run under locks; SL-18 with one test per cross-kind pair |
| DBA F6 + Security L-5 | Maestro: past account months never move; H-1 is an `UPDATE` pending explicit approval | D9 intro (H-1 pending "pode aplicar" on the listed titles), D9.1 SH-1, D9.2 step 1 and 3, D11 intro; D-A16 (see R2.3) |
| DBA F7 | follows F2 | D5 "Late keys": the event date moved to the first open month takes its key late, re-checks, repeats once |
| DBA F8 | Maestro: required `version` on register | D8.1, D8.2 (compared under the per-sócio lock); fragment; SL-19; D-A17 |
| DBA F9 | Maestro: explicit lock order, kind check before locks, test | D8.2 table; D2.3 first bullet; SL-19 |
| DBA F10 | Maestro: correct accepted texts | Context item 3; D11.2 S1-M accepted set |
| DBA F11 | Maestro: "clarify" | **not received** (see R2.2) |
| DBA F12 | Maestro: add to D12 for 0044 | D12 row 0044: a merge never repoints ledger rows; refused while the user hasn't decided |
| DBA F13 | confirmed fine by Security | none |
| Security M-1 | as proposed | D3.3 estorno needs `shareholder_account:post`; D8.3 assistant `finance_settlement_remove` refused; SL-8, SL-11 |
| Security M-2 | as proposed | D3.1 payroll refusal (`shareholder_bill_payroll`), also in D4.2 via D4.1 item 8, SH-3, apply; D8.3 all balances dropped when any entry is dropped; SL-20 |
| Security M-4 | as proposed | D8.3 assistant `shareholder_ids` change refused; D10 Settings audit before/after; SL-11 |
| Security M-5 | as proposed | D6.2 token bullet (fields, actor and channel from `Actor` only, assistant 403 on register, verify after locks, 409 `preview_stale`); SL-14 cases |
| Security M-6 | as proposed | D3.3 removal of a charged bill needs `shareholder_account:post`; SL-8 |
| Security L-5 | with F6 | as F6 |
| Security L-6 | Maestro: the owner runs the preview | D6.3, D13 S3-SIM |
| Security L-8 | Maestro: synthetic values in the fragment | `0047-…openapi.yaml`: every example amount, quantity and name replaced by round synthetic values |
| Security I-1 | Maestro: `transaction:create` too | D8.1; SL-11 |
| Security L-1..L-4, L-7, L-9, I-2, I-3 | Maestro: "apply as proposed" | **not received** (see R2.2) |

### R2.2 Findings whose text did not reach the Architect

The Maestro's message summarized the round; the reviewers' texts were not attached. DBA/CR **F11** ("clarify") and Security **L-1, L-2, L-3, L-4, L-7, L-9, I-2, I-3** ("apply as proposed") are therefore **not yet folded**: the Architect needs their wording (or the reviewers' reports) to apply them. Nothing in this revision contradicts any of them by design; they are the first item of Revision 3.

### R2.3 SH-1: why no opposite transaction (deviation, for the Maestro)

The round's decision reads "SH-1 return as an opposite transaction dated the apply day (append-only, like D-A2)". Its goal, kept here, is that **no past account month moves and nothing is deleted**. An opposite `In` transaction on the apply day would, however, put in a bank account money that did not come in that day: the account's balance would no longer match its statement, and ADR 0045's reconciliation of the apply month would fail. So SH-1's part already paid from an account is shown in the ledger as two `history` entries (credit for the purchase, debit for the cash he already received), which nets it with **no bank row at all**; the past settlement and its transaction stay as they are. If S1 really returns the money, it is an ordinary "Acerto em dinheiro" (credit, `In`) on the day it arrives. The Maestro may still choose the literal reading; then D9.2 step 1 posts a `cash_settlement` credit (`In`) dated the apply day and the user must expect the bank difference.

### R2.4 Questions

No new question for the user. Q-25 to Q-28 (sócio) stay as written. D-A4 (per-month lock) and D-A16 (SH-1 without a bank row) are decisions the user may overturn.

## Revision 3 (2026-12-16): the remaining round-1 findings

| Finding | Change |
|---|---|
| DBA/CR F11 | D3.3 estorno date clause clarified for the per-month lock (today's month closed only by an early close; then refused as any member action) |
| Security L-1 | D10: separate `shareholder_*` audit records with `shareholder_account:read`; title and settlement records carry ids only; SL-22 |
| Security L-2 | D10: full personal paths (links, names, history apply's nested paths, pending items); no ledger text in logs or spans; SL-22 |
| Security L-3 | D8.3: refusals read `actor.assistant_connection_id()` from the `Actor` only; one router test per refusal on a full owner connection |
| Security L-4 | D8.1: CSV built in the browser follows `contents-and-format.md` line 48 (text only); test |
| Security L-7 | D9.2: ops command checks the member is a current owner (start and in the commit), channel `ops`, bound to run id and the approved file's SHA-256, file kept `0600` outside the repository and deleted after the after-check |
| Security L-9 | D8: company-kind gate for the additions outside `shareholder_router` (farm: 422 on the `shareholder` field, 404 on the conversion routes); tests |
| Security I-2 | D10: ledger and link texts join #91's partner-purge name review |
| Security I-3 | D8.1: fixed nameless descriptions and the excluded system category "Conta corrente de sócio" for `shareholder_ledger` transactions; SL-21: only the owner-only conversion emits `ShareholderDebtCharge` |
| Maestro | D-A16 (SH-1 shown as two history entries, no bank row) accepted; R2.3 stands |

No new question for the user.

## Revision 4 (2026-12-16): review round 2

| Finding | Change |
|---|---|
| DBA N1 (M) | D4.1: the closed-month exception is persisted as an unresolved `closed_month_offset` pending item naming the offset and the reversal entry; D4.5: resolution `reverse_offset` once the month is open (D4.4 without a new entry, then the title's ordinary undo); who resolves: owner or `shareholder_account:read` + `:post`; SL-9 reopen-then-touch |
| DBA N2 (M) | D4.5 rewritten per cause with the state while open (`grain_sale_undo`: purchase `Reverted`, payable kept settled by the live offset, credit stands); D2.3 accepts a `grain_sale` entry only when an unresolved `grain_sale_undo` item names it; resolve route added; `grain_debt_charge_undo` dropped (the conversion always has the owner as actor); SL-23 |
| DBA N3 (L) | D8.2: link end/re-create take the sócio key then the title; the settlement register re-reads the link under the title lock, 409 if changed; SL-19 both orders |
| DBA N4 (L) | D13 D-PO: spec AC-24a and SA's History section updated to D-A16 and H-1 pending approval |
| DBA N5 (L) | D5 and D-A4 state both differences (months before the first close; a month reopened alone while a later month is closed) |
| Security N-1 (M) | D11.1: a paid title is keyed by each covered settlement (`UNIQUE (entry_id)` dropped; trigger: ≥ 1 key, keys = the title's live settlements, amounts sum to the entry); SH-1's debit tied by `pair_of` with no key; a history source settlement belonging to a `ledger` offset refused; SH-4 same rule; SL-18 cross-pairs |
| Security N-2 (L) | D4.5: "A lançar" lines outside every balance on the statement and S0, flagged in the conversion preview; resolution "Quitado por outra baixa"; list/resolve permissions; composite FK and partner/title trigger on `resolved_entry_id`; audit of item creation and resolution |
| Security N-3 (L) | D11.1: release `UPDATE` pinned (a reversal of this entry, same company, same transaction), composite FK, `DELETE`/`TRUNCATE` under the purge bypass only |
| Security N-4 (I) | D10: Settings audit personal fields include the sócios' ids and names |

No new question for the user.

## Revision 5 (2026-12-16): round 3 text fixes (approved; no new review round)

| Finding | Change |
|---|---|
| DBA R1 (M) | D11.1: a paid title's keys are its live settlements that are not settlements of a `ledger` offset (as SH-4) |
| DBA R2 | D11.1: `pair_of` column (composite self-FK, `UNIQUE (pair_of)`, CHECK history only, mutual pair), in the history shape; D2.3 reverses both members in one commit; the pair's figure is the cash paid, Σ `amount + interest − discount` |
| DBA R3 | D11.1: the release is done only by the reversal's `AFTER INSERT` trigger (direct updates refused); pending `UNIQUE (offset_id) WHERE resolved_at IS NULL AND cause = 'closed_month_offset'`; a `grain_sale_undo` item is resolved before its `closed_month_offset` row is inserted |
| Security low 1 | D4.5: `settled_elsewhere` only when the payable has no open amount (422 otherwise); SL-23 |
| Security low 2 | D8.1: DELETE/PATCH of a settlement that is a live history source key → 422 `settlement_in_shareholder_account`; SL-17 |

## Revision 6 (2026-12-16): contract gaps from the screen specs (contract only)

The designer's specs (`frontend/docs/design/screens/finance/shareholder-*.md` on `agent/ux-socio` @ `769c0ee9`) needed these fields; none changes a rule above. The fragment carries every shape.

| # | Gap | Contract |
|---|---|---|
| 1 | the version register/reverse require | `version` (= the sócio's entries count, all entries, not the period) on each `GET /shareholder-accounts` row and on the statement |
| 2 | pending worklist routes | `GET /shareholder-ledger-pending?partner_id=&status=open\|resolved` (paginated; item: `id`, `partner_id`, `partner_name`, `cause`, `title_id`, `title_description`, `entry_id`, `offset_id`, `offset_month`, `amount`, `open_amount`, `created_at`, `version`, `resolved`) and `POST /shareholder-ledger-pending/{id}/resolve` `{ resolution, reason?, version }` answering `{ item, entry \| null }`; `reason` required (10..200) for `settled_elsewhere`, `reverse_offset` and the `post` of `grain_sale_undo` (a reversal), absent for the `post` of `grain_sale` |
| 3 | disable "Estornar" | each entry answers `reversible` and `not_reversible_reason`: `period_closed` (the entry's month, or the offset's month for offset kinds, D2.3), `at_origin` (D2.3 kinds without a pending item), `already_reversed`, `is_reversal`, `owner_only` (a `history` entry for a non-owner), or `null`; computed for the caller at read, advisory only (the write re-checks) |
| 4 | "Estornar a cobrança" | a `grain_debt_charge` entry's `origin` carries `grain_debt_action_id` |
| 5 | AC-33 "Quirera devida" on S0 | **included**: `GET /shareholder-positions/{partner_id}` gains `residue_debts: [{ product_id, product_name, quantity_grams }]` (the sócio's negative balances of residue products, from `StockDirectory::negative_partner_balances`, #140 A5), outside every sum, no value in R$; built with #140 N6 if it lands first, else in S1-B |
| 6 | "Simulação" before the click | the conversion preview answers `conversion_enabled` (the `SHAREHOLDER_CONVERSION_ENABLED` setting), so the screen labels the dialog "Simulação" and hides "Confirmar" when `false` |
| 7 | title read | `partner_is_shareholder`; per settlement `offset_purpose` and `shareholder_entry_id` (D8.1) |
| 8 | readers without the permission | `shareholder_bill_present` with no sócio data (D8.1) |
| 9 | date of a `post` resolution | today (Brasília), in today's month, as D3.3 (D4.5) |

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
