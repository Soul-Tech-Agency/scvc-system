# ADR 0053: Credit and debit cards, with bills (#146)

**Status:** **proposed, Revision 3 (2026-12-24)**: the user's answers to Q-1..Q-8, and two readings by the DBA, security and the money review. C1 is approved for code. C2 to C6 wait for the check of this revision. Converting today's card accounts also waits for the preview and the user's own "pode aplicar" for it.
**Spec:** `docs/product/features/credit-and-debit-cards.md` (AC-1..AC-43, Answers). **Contract fragment:** `docs/adr/0053-credit-and-debit-cards.openapi.yaml`.
**Builds on:** ADR 0022 (correction in place, lock order C4), ADR 0025 (card account kind, inter-company payment), ADR 0045 (period lock and close).
**Database:** the DDL, the guards and the bills' query below were run on PostgreSQL 16, on an empty database with the 59 finance migrations of `main` e8d151a7, with 36 fictitious cases of the guards, and 120.000 card entries for the bills' query. No Rust was written, no concurrency was run, and no real data was used.

## Context: facts from the code

- A `card` account already works as a debt: a payment on it is a settlement of kind `payment` plus an `Out` on the card on the purchase date. The account paid leaves the open list, the balance goes negative, and "Caixa" and "Saldo das contas" subtract it.
- Reports count an expense from settlements of titles and from transactions of origin `manual`. A `transfer` has no category, so it is in no expense.
- The category report's "realizado" sums transactions by category **without looking at the direction**. An `In` with an expense category would therefore raise the expense. D8 avoids it.
- The receiving capacity subtracts only payables of origin `purchase`, and its "Caixa" already contains the card's debt.
- `finance.transactions` has no `UNIQUE (id, company_id)`.

## D1. A credit card stays an account; the bill is a layer above it

The credit card keeps one `finance.accounts` row of kind `card`. Every purchase is what it is today, settlement plus `Out`, for the **whole** amount, on the purchase date. New tables say which bill each part of that `Out` falls in.

- The expense counts once, on the purchase date, in every reader, with no reader changed.
- "Total devido" is minus the account's balance. AC-40 becomes one equality to test: `−balance = Σ open bills − credit left`.
- The database's period guard (`transactions_period_guard`) already covers a purchase in a closed month (AC-29).
- Converting today's cards (C6) adds rows and rewrites none. A card account **with a `credit_cards` row** has bills; one without is "not converted". Every rule that differs between them asks exactly that.

Rejected:
- **A card outside `accounts`.** Settlements need an account, and every balance reader would need a second source.
- **One payable title per installment.** It counts the expense again, or needs an exclusion in every report, as #47's first idea did.

## D2. The registry

- `finance.cards` holds what both kinds share: brand, last 4 digits, and the bank account that pays the bill or is debited. A debit card has its own `name`; a credit card's name is its account's, so there is one source. The `CHECK` ties them.
- **Name unique among accounts and cards (AC-1).** Two partial unique indexes can't see each other. Registering or renaming an account or a card takes `pg_advisory_xact_lock(hashtextextended('finance-account-name:' || company_id, 0))`, then checks both tables. 409 `account_name_in_use`.
- **Never stored (AC-3).** `LastDigits` takes exactly 4 digits. `NameWithoutCardNumber` refuses 13 to 19 digits that pass the check digit: every sequence of whole neighbouring groups of a run of digits, the 16 digits that start at each group, every window of 16 digits of an unbroken block of 17 to 19, and every window of 13 to 19 of a longer block. Spaces, dashes, dots and underscores join the groups; anything else, a slash included, ends the run; full-width digits count, and U+00AD, U+200B, U+200C, U+200D, U+2060 and U+FEFF are ignored. Accepted limits: a digit written right before a spaced number, a number that doesn't have 16 digits written together with other digits, and other separators or letters inside the number pass; a CNPJ without punctuation, a phone, or a bank, branch and account typed only in digits may be refused. A brand has no digits. It applies on **every write** of a card's name, a brand, a label's name and an account's name. On a `PATCH` it runs only when the body has the name. It doesn't apply to descriptions, reasons or notes, where a CNPJ may pass the check digit.
  - Errors carry `field` and the fixed message, never the value. The bodies have `deny_unknown_fields`: a `number`, `cvv` or `expiry` field gets the fixed 400.
  - The assistant runs the same check before it builds or stores a preview, with the same message.
  - The screen's form keeps no draft in the browser's storage, uses `autoComplete="off"` and no `cc-*` field name.
- **Audit:** `/name` and `/last_digits` are in `personal_fields`.
- **Export:** `cartoes.csv`, the file of the cards, comes with C1.
- **Bank account:** kind `bank`, of the company, not removed; otherwise 404 or 422 `invalid`. The write locks it `FOR SHARE`. Removing an account takes it `FOR UPDATE`, then refuses with 422 `account_has_card` while a card not removed points to it. Changing its kind is refused the same way.
- **Responses.** A card gains `credit` with C2; in C1 the field isn't there.
- **Removed with a soft delete.** `POST /accounts/{id}/purge` answers the same `account_has_card` while any card row, removed or not, points to the account.
- Existing `card` accounts have no `cards` row. That absence is what "not converted" means; they keep every behaviour of today.
- **C2, C3, C4 and C5 are offered together,** in one release. They merge one by one. With fewer of them, a new card would do less than today's card account, or a month could not be closed. Until C5 is in the release, the form doesn't offer "Cartão de crédito", `POST /cards` refuses `kind: credit` (422 `invalid`, the assistant included), and `POST /accounts` keeps accepting `kind: card`. One constant in `finance` turns the three around, not configuration. From then on `POST /accounts` refuses `kind: card`, and `PATCH /accounts/{id}` refuses to turn another account into one; reading and changing the existing ones is unchanged. C1 goes out alone.

## D3. C1: paying with a debit card

A debit payment **is** a payment from the bank account, plus a mark.

- `POST /settlements` gains an optional `card_id`. `account_id` stays required and must be the card's current bank account, otherwise 409 `card_account_changed`: the dialog may have been open while the card changed. A removed card, one of another company, or one that isn't debit answers 404; credit joins in C2.
- `finance.transaction_cards` marks the **transaction**, not the settlement. The same mark then serves a manual lançamento (C4) and shows on the statement line.
- **Correction in place** stays (AC-7). `PATCH /settlements/{id}` gains `card_id` (absent keeps, `null` clears). Changing `account_id` without `card_id` clears the mark. Sending the card it already has, on the same account, keeps it without checking the card again.
- The mark stores the `account_id` it was made for. A reader shows it only while the transaction is still on that account, so an older binary that moves a payment can't leave a wrong card on it.
- A card whose bank account changes later keeps its old marks: they are about the old account and stay true (AC-5).
- The payment takes the card's row `FOR SHARE` at the card's step of the lock order (D4), re-reads its bank account there, and only then compares. Changing the card takes it `FOR UPDATE`.
- A trigger checks that the mark, its card and its transaction are of one company, and that the account is the transaction's.
- The bank account of a card may have been removed by an older binary during a deploy; every read of a card tolerates it, and a payment with it answers 404.
- Removing the settlement needs nothing: the mark follows the transaction, which is only soft-deleted.
- `SettlementResponse` and the statement line gain `card: { id, name, kind } | null`. The last digits come only from `/cards`, with `account:read`.

## D4. Bills: how one reaches Contas a pagar without being an expense

### The rows

| Table | One row is |
|---|---|
| `credit_cards` | the card's account and optional limit |
| `credit_card_terms` | closing and due days, from a month on |
| `card_bills` | one bill: card and calendar month of closing, with its dates |
| `card_entries` | one thing on the card: starting debt, purchase, charge, credit, or the rest of another bill |
| `card_installments` | the part of an entry in one bill |
| `card_bill_payments` | one payment of a bill |
| `card_carries` | the rest taken out of a bill (D8) |

- A bill row is created when something first enters it (`INSERT … ON CONFLICT (card_id, month) DO NOTHING`). Its dates come from the terms of its month, days clamped to the month's end. New terms start after the current bill and re-date only the later rows, in the same commit, with "current" computed under the card's lock and the dates audited. The month of a bill never changes. The payment's transaction doesn't store the due date in its description: the reader composes "Pagamento da fatura {cartão}, vence {data}".
- `credit_card_terms` is never edited for a month already current or past. The first row starts at the earliest bill the card may have, the `opening` ones and `shift = −1` included.
- **The bill of a date** [Q-1]: the first one with `date < closes_on`. One function, used by every writer.
- The starting debt is `opening` entries. For a new card, `controlled_from` is the account's `opening_on` and `opening_balance` is minus their sum, written together. For a converted card, their sum is minus the balance at the end of the day before `controlled_from`.
- `shift` (−1, 0, 1) is how far the user moved an entry from the rule's bill (AC-21).
- The state (Aberta, Fechada, …) is computed when read. So is the credit that passes to the next bill (AC-25): no job, no stored figure.

### The amounts

For the lists, one query gives every bill's total, paid, taken to other bills, credit in and out, and open amount. The credit left after month *k* is the highest running debt so far, or zero, less the running debt at *k*.

```sql
WITH lines AS (
  SELECT i.bill_id, SUM(i.amount) AS total
  FROM finance.card_installments i
  JOIN finance.card_entries e ON e.id = i.entry_id AND e.reversed_at IS NULL
  WHERE i.company_id = $1 GROUP BY i.bill_id
), paid AS (
  SELECT bill_id, SUM(amount) AS paid FROM finance.card_bill_payments
  WHERE company_id = $1 AND reversed_at IS NULL GROUP BY bill_id
), taken AS (
  SELECT r.from_bill_id AS bill_id, SUM(r.amount) AS taken FROM finance.card_carries r
  JOIN finance.card_entries e ON e.id = r.entry_id AND e.reversed_at IS NULL
  WHERE r.company_id = $1 GROUP BY r.from_bill_id
), base AS (
  SELECT b.id, b.card_id, b.month, b.closes_on, b.due_on,
         COALESCE(l.total, 0) AS total, COALESCE(p.paid, 0) AS paid, COALESCE(t.taken, 0) AS taken,
         SUM(COALESCE(l.total, 0) - COALESCE(p.paid, 0) - COALESCE(t.taken, 0))
           OVER (PARTITION BY b.card_id ORDER BY b.month) AS running
  FROM finance.card_bills b
  LEFT JOIN lines l ON l.bill_id = b.id
  LEFT JOIN paid p ON p.bill_id = b.id
  LEFT JOIN taken t ON t.bill_id = b.id
  WHERE b.company_id = $1
), credit AS (
  SELECT base.*,
         GREATEST(0, MAX(running) OVER (PARTITION BY card_id ORDER BY month)) - running AS credit_out
  FROM base
), bills AS (
  SELECT credit.*,
         COALESCE(LAG(credit_out) OVER (PARTITION BY card_id ORDER BY month), 0) AS credit_in
  FROM credit
)
SELECT id, card_id, month, closes_on, due_on, total::bigint, paid::bigint, taken::bigint,
       credit_in::bigint, credit_out::bigint,
       GREATEST(0, total - paid - taken - credit_in)::bigint AS open_amount
FROM bills ORDER BY card_id, month;
```

Checked with bills of 400,00, −100,00, 40,00 and 200,00 (open 400,00, 0, 0 and 140,00), and with 400,00 taken in 3 parts (the bill owes 0, keeps its total, and the next ones gain 133,34, 133,33 and 133,33).

For one card, the database function `finance.card_bill_figures(card_id)` (M2) has the same query with the card's filter inside each step. Every write, `/cards/{id}` and the closing use it, so nothing decides on another formula.

| 10 cards, 10 years, 100 purchases a month each, in 2 installments (120.000 entries) | Time |
|---|---|
| the company's bills | about 150 ms, custom and generic plan |
| one card | about 56 ms |

Measured in this container, warm, with parallel workers. C2 repeats the EXPLAIN before its merge. No new index now.

The credit passes on as soon as it exists, not only at closing. A later purchase shrinks it by itself, and may leave a later bill owing again: bill 1 with −100,00, bill 2 with 140,00 and 40,00 paid; a late purchase of 100,00 in bill 1 makes bill 2 owe 100,00. The screen says so before saving.

### The list

**Decision: a bill is not a title.** Contas a pagar reads a new route, `GET /payables`, whose SQL unites the filtered titles and the bills, ordered and paginated together, with one total. `GET /titles` doesn't change.

- **It fails safe.** The places below that read titles don't see a bill unless someone adds it. Forgetting one shows a total without the bill, which is visible. With a title per bill, forgetting one would silently count an expense twice.
- A bill's amount changes with each purchase; a title's doesn't, and its version and its documents depend on that.
- An old tab or the assistant on the previous version keeps working on `GET /titles`.
- **One order for paging:** next open due date (last when nothing is open), then `created_at` and `id`, both descending, for titles and bills alike. The count and the sums come from the same filtered union, in the same snapshot.
- `GET /payables` has the filters of `GET /titles` that apply to payables. A filter by payee, category, origin, planting or document leaves bills out (AC-15).

Rejected: a title with a hidden system category, as the inter-company titles have. It would work for the reports excluded today, but every future reader would have to remember it.

### Paying a bill

One commit writes `card_bill_payments` and:

| Transaction | Account | Origin | Category |
|---|---|---|---|
| `Out` of the amount | the bank or cash account | `card_bill` | none |
| `In` of the amount | the card | `card_bill` | none |
| `Out` of the interest, when typed | the bank or cash account | `manual` | the chosen expense category |

- `card_bill` is a new origin instead of `transfer`, so the transfer routes can't edit or undo half of it. `origin_id` is the payment. Every expense reader asks for `manual` or for a category, so it is in none.
- The interest is a normal manual expense, seen by every report unchanged. `PATCH` and `DELETE /transactions/{id}` refuse it while the payment stands, with 422 `transaction_of_card_bill`.
- **Reconciliation:** the bank prints one line, R$ 1.020,00; the system has 1.000,00 and 20,00. The manual match already accepts one line to several transactions. The automatic one won't find it; accepted.
- The amount can't pass the bill's open amount, read under the card's lock: 422 `card_bill_overpaid`.
- **Twice the same click.** The body requires `expected_open_amount`, what the screen showed. Compared under the lock; different answers 409 `conflict`. Two equal payments of a part can't both pass. Taking the rest of a bill (D8) requires it too.
- The answer is only the payment. Who may pay and not read the bill learns nothing else.
- **Comprovante:** the third target of `document_links`. Read with `settlement:read`, attach with `settlement:create`. `restricted_documents` counts every link, so a document that also serves a restricted record stays hidden.
- A payment never changes the credit of any bill, since it can't pass what is open. Its undoing may: see D7.

### Undoing and append-only

`DELETE /settlements/{id}` of a purchase is its reversal; with a payment on any of its bills, 422 `card_bill_has_payment`. `PATCH /settlements/{id}` on a card with bills answers 422 `settlement_on_card`.

| Table | What may change |
|---|---|
| `card_entries` | `reversed_at`, once; `shift` |
| `card_installments` | `bill_id` (a move) |
| `card_bill_payments`, `expense_refunds` | `reversed_at`, once |
| `card_bills` | `closes_on` and `due_on`, while both the old and the new closing are in the future |
| `credit_card_terms` | the days, while the month is in the future |
| `credit_cards` | `limit_amount` |
| `card_carries`, `offset_card_labels` | nothing |
| `title_reimbursements` | `undone_at`, once |
| `intercompany_refunds` | its reversal, once; one side becomes null in that company's purge |

- One trigger compares the whole row less the allowed columns, so a new column is immutable by default. After a reversal nothing changes any more. `DELETE` passes only in the company's purge, `TRUNCATE` never. SQLSTATE `SC002`.
- On insert, triggers check the company, the card's account, that an entry and its bill are of one card, and that a reversed entry gains no installment. SQLSTATE `SC003`.

### Money on a card always has its entry

**One deferred trigger** checks, at commit, every transaction written on a card with bills, every entry, every installment and every payment:

- A live transaction on the card has exactly one live use: an entry of a card of **that** account whose installments add up to its signed amount, or the card's side of a payment with the same amount and date.
- A live use that no longer matches its transaction is refused too: a purchase moved to a bank account, an amount changed, an installment added later. For a payment both sides are compared, a transfer used as a payment included (D12).
- A removed transaction has no live use. A `card_bill` transaction needs its payment. The interest of a payment isn't removed while the payment stands, and a payment doesn't take one already removed; a changed amount is refused by the route alone.

A writer that nobody listed then fails instead of breaking AC-40 in silence.

**Nothing before the start.** On a card with bills, no transaction dated before `controlled_from` is created, corrected or removed: what came before is in the starting debt. The use cases refuse with 422 `card_before_start`, and `transactions_period_guard` is behind them. Only its account, direction, amount, date and removal count for this rule: its text, category or planting may still be corrected while its month is open. What was wrong before the start is set right by a charge or a credit on a bill (D8).

**How the guards leave `commit`.** The use cases refuse first, so a guard that fires is a bug or an older binary. `SC003`, and `SC001` with the detail `card_credit:`, answer 409 `conflict` and log an error with the detail, never a silent 500.

The writers that could do it refuse first, with a clear message:

| Writer | Refusal |
|---|---|
| `PATCH /transactions/{id}` and transfers, moving either account to a card with bills | 422 `card_has_bills` |
| `PATCH /settlements/{id}`, moving a payment to a card with bills | 422 `card_has_bills` |
| `POST /settlements` of a receivable, or `settle_paid`, on a card with bills, in a build without C4 | 422 `card_has_bills` |

### Lock order

**The only place that states it.** Every write that touches a card follows it:

1. **Period keys** (ADR 0045, step −1), sorted: the months of the transactions **and the month of every bill** an installment enters, leaves or is reversed in. When the bills are known only from a read (a move, a reversal, an undoing), the use case reads them, takes the keys, locks the card, reads again, and answers 409 if the set changed. The triggers then ask for keys already held. A bill's month is a key **plus** the probe of the closes with source `bill`: a third kind of `PeriodTouch`, beside the account's and the company's, so a month closed by counted balance never refuses it.
2. **The name key** of D2, when a card or an account is registered or renamed.
3. **Between companies:** the inter-company payment's row, or the link and then the offer.
4. **The cards,** by `card_id`: `credit_cards` `FOR UPDATE`; for a debit payment, `cards` `FOR SHARE`.
5. **The salary month,** then the rest of ADR 0028 and ADR 0022 C4: competence, titles, settlements, transactions by id, accounts.

- A reversal between companies takes the payment's row (`lock_reversed_payments`), then the cards, then the titles (`lock_reversed_titles`).
- **The company's purge** takes its `credit_cards` by `card_id` `FOR UPDATE` right after the links, before the first `DELETE`.
- **Closing a card's month** takes its `credit_cards` row at step 4 too, after its keys and before the account. It computes the figure after that and keeps it in the snapshot it writes (D7).
- A limit that depends on the card (open amount, refunds, credit) is always read under step 4.
- After its account's `FOR SHARE`, every writer asks again whether the account has a `credit_cards` row, and answers 409 if that changed since its read (D12).

## D5. Migrations

All additive: new tables, two new nullable columns, wider `CHECK`s. The numbers are chosen when each is built. Every widened `CHECK` is added `NOT VALID` and validated by the next migration, in its own transaction. A `CHECK` is replaced only after a `DO` block recognises its present text; a value added by another branch stops the migration instead of being lost.

**M1, with C1. Só para a frente.** An older `api` that is already running ignores both tables, but one that starts after M1 has run does not come up. On start it runs every module's migrations before it opens its port, and `finance` finds in `finance._sqlx_migrations` a version its binary doesn't have. It applies no `finance` migration, logs `stopped error=migration 20261224100000 was previously applied but is missing in the resolved migrations`, exits with an error, and Docker restarts it in a loop. This doesn't depend on any card being registered. The two ways back are those of [easypanel.md](../deploy/easypanel.md), "Voltar para uma versão anterior":

- **Fix forward (preferred):** deploy a new commit with the fix. If the `api` is down because only the code went back, deploying the new version again brings it up. Nothing is lost.
- **Restore the dump taken before M1, together with the older commit.** Everything recorded after that dump is lost.

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.cards (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  kind            TEXT NOT NULL,
  name            TEXT,
  brand           TEXT NOT NULL,
  last_digits     TEXT NOT NULL,
  bank_account_id UUID NOT NULL,
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT cards_id_company_key UNIQUE (id, company_id),
  CONSTRAINT cards_kind_check CHECK (kind = 'debit'),
  CONSTRAINT cards_name_check CHECK ((kind = 'debit') = (name IS NOT NULL)),
  CONSTRAINT cards_last_digits_check CHECK (last_digits ~ '^[0-9]{4}$'),
  CONSTRAINT cards_bank_account_fkey FOREIGN KEY (bank_account_id, company_id)
    REFERENCES finance.accounts (id, company_id)
);
CREATE UNIQUE INDEX cards_name_key ON finance.cards (company_id, name)
  WHERE deleted_at IS NULL AND name IS NOT NULL;
CREATE INDEX cards_bank_account_idx ON finance.cards (bank_account_id);

CREATE TABLE finance.transaction_cards (
  transaction_id UUID PRIMARY KEY REFERENCES finance.transactions (id) ON DELETE CASCADE,
  company_id     UUID NOT NULL,
  card_id        UUID NOT NULL,
  account_id     UUID NOT NULL,
  CONSTRAINT transaction_cards_card_fkey FOREIGN KEY (card_id, company_id)
    REFERENCES finance.cards (id, company_id)
);
CREATE INDEX transaction_cards_card_idx ON finance.transaction_cards (card_id);
CREATE INDEX transaction_cards_company_idx ON finance.transaction_cards (company_id);

CREATE FUNCTION finance.transaction_cards_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM finance.transactions t
    WHERE t.id = NEW.transaction_id AND t.company_id = NEW.company_id
      AND t.account_id = NEW.account_id
  ) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_mismatch', DETAIL = TG_TABLE_NAME;
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER transaction_cards_check
  BEFORE INSERT OR UPDATE ON finance.transaction_cards
  FOR EACH ROW EXECUTE FUNCTION finance.transaction_cards_check();
```

Down, for development:

```sql
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.cards) THEN
    RAISE EXCEPTION 'finance.cards holds rows: roll forward';
  END IF;
END $$;
DROP TABLE finance.transaction_cards;
DROP FUNCTION finance.transaction_cards_check();
DROP TABLE finance.cards;
```

**M2, with C2.** It starts by locking the five existing tables it changes, `finance.cards` first, so it never upgrades a lock while a writer waits. No table is rewritten.

```sql
SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.cards, finance.accounts, finance.transactions,
  finance.account_period_closes, finance.document_links IN ACCESS EXCLUSIVE MODE;

ALTER TABLE finance.cards DROP CONSTRAINT cards_kind_check;
ALTER TABLE finance.cards
  ADD CONSTRAINT cards_kind_check CHECK (kind IN ('debit', 'credit')),
  ADD CONSTRAINT cards_id_company_kind_key UNIQUE (id, company_id, kind);
ALTER TABLE finance.accounts
  ADD CONSTRAINT accounts_id_company_kind_key UNIQUE (id, company_id, kind);

CREATE TABLE finance.credit_cards (
  card_id         UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  account_id      UUID NOT NULL,
  controlled_from DATE NOT NULL,
  limit_amount    BIGINT,
  card_kind       TEXT NOT NULL DEFAULT 'credit',
  account_kind    TEXT NOT NULL DEFAULT 'card',
  CONSTRAINT credit_cards_card_company_key UNIQUE (card_id, company_id),
  CONSTRAINT credit_cards_account_key UNIQUE (account_id),
  CONSTRAINT credit_cards_limit_check CHECK (limit_amount > 0),
  CONSTRAINT credit_cards_card_kind_check CHECK (card_kind = 'credit'),
  CONSTRAINT credit_cards_account_kind_check CHECK (account_kind = 'card'),
  CONSTRAINT credit_cards_card_fkey FOREIGN KEY (card_id, company_id, card_kind)
    REFERENCES finance.cards (id, company_id, kind),
  CONSTRAINT credit_cards_account_fkey FOREIGN KEY (account_id, company_id, account_kind)
    REFERENCES finance.accounts (id, company_id, kind)
);
CREATE INDEX credit_cards_company_idx ON finance.credit_cards (company_id);

CREATE TABLE finance.credit_card_terms (
  card_id     UUID NOT NULL,
  company_id  UUID NOT NULL,
  from_month  DATE NOT NULL,
  closing_day SMALLINT NOT NULL,
  due_day     SMALLINT NOT NULL,
  PRIMARY KEY (card_id, from_month),
  CONSTRAINT credit_card_terms_card_fkey FOREIGN KEY (card_id, company_id)
    REFERENCES finance.credit_cards (card_id, company_id),
  CONSTRAINT credit_card_terms_month_check CHECK (EXTRACT(DAY FROM from_month) = 1),
  CONSTRAINT credit_card_terms_days_check
    CHECK (closing_day BETWEEN 1 AND 31 AND due_day BETWEEN 1 AND 31)
);

CREATE TABLE finance.card_bills (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  card_id    UUID NOT NULL,
  month      DATE NOT NULL,
  closes_on  DATE NOT NULL,
  due_on     DATE NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT card_bills_id_company_key UNIQUE (id, company_id),
  CONSTRAINT card_bills_card_fkey FOREIGN KEY (card_id, company_id)
    REFERENCES finance.credit_cards (card_id, company_id),
  CONSTRAINT card_bills_card_month_key UNIQUE (card_id, month),
  CONSTRAINT card_bills_dates_check
    CHECK (date_trunc('month', closes_on)::date = month AND due_on >= closes_on)
);
CREATE INDEX card_bills_company_due_idx ON finance.card_bills (company_id, due_on);

CREATE TABLE finance.card_entries (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  card_id        UUID NOT NULL,
  kind           TEXT NOT NULL,
  transaction_id UUID REFERENCES finance.transactions (id),
  shift          SMALLINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL,
  reversed_at    TIMESTAMPTZ,
  CONSTRAINT card_entries_id_company_key UNIQUE (id, company_id),
  CONSTRAINT card_entries_card_fkey FOREIGN KEY (card_id, company_id)
    REFERENCES finance.credit_cards (card_id, company_id),
  CONSTRAINT card_entries_transaction_key UNIQUE (transaction_id),
  CONSTRAINT card_entries_kind_check
    CHECK (kind IN ('opening', 'purchase', 'charge', 'credit', 'carry')),
  CONSTRAINT card_entries_origin_check
    CHECK ((kind IN ('opening', 'carry')) = (transaction_id IS NULL)),
  CONSTRAINT card_entries_shift_check CHECK (shift BETWEEN -1 AND 1)
);
CREATE INDEX card_entries_card_idx ON finance.card_entries (card_id);
CREATE INDEX card_entries_company_idx ON finance.card_entries (company_id);

CREATE TABLE finance.card_installments (
  entry_id   UUID NOT NULL,
  number     SMALLINT NOT NULL,
  company_id UUID NOT NULL,
  bill_id    UUID NOT NULL,
  amount     BIGINT NOT NULL,
  PRIMARY KEY (entry_id, number),
  CONSTRAINT card_installments_number_check CHECK (number >= 1),
  CONSTRAINT card_installments_amount_check CHECK (amount <> 0),
  CONSTRAINT card_installments_entry_fkey FOREIGN KEY (entry_id, company_id)
    REFERENCES finance.card_entries (id, company_id),
  CONSTRAINT card_installments_bill_fkey FOREIGN KEY (bill_id, company_id)
    REFERENCES finance.card_bills (id, company_id)
);
CREATE INDEX card_installments_bill_idx ON finance.card_installments (bill_id);
CREATE INDEX card_installments_company_idx ON finance.card_installments (company_id);

CREATE TABLE finance.card_carries (
  entry_id     UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  from_bill_id UUID NOT NULL,
  amount       BIGINT NOT NULL,
  CONSTRAINT card_carries_amount_check CHECK (amount > 0),
  CONSTRAINT card_carries_entry_fkey FOREIGN KEY (entry_id, company_id)
    REFERENCES finance.card_entries (id, company_id),
  CONSTRAINT card_carries_bill_fkey FOREIGN KEY (from_bill_id, company_id)
    REFERENCES finance.card_bills (id, company_id)
);
CREATE INDEX card_carries_bill_idx ON finance.card_carries (from_bill_id);
CREATE INDEX card_carries_company_idx ON finance.card_carries (company_id);

CREATE TABLE finance.card_bill_payments (
  id                      UUID PRIMARY KEY,
  company_id              UUID NOT NULL,
  bill_id                 UUID NOT NULL,
  amount                  BIGINT NOT NULL,
  paid_on                 DATE NOT NULL,
  bank_transaction_id     UUID NOT NULL REFERENCES finance.transactions (id),
  card_transaction_id     UUID NOT NULL REFERENCES finance.transactions (id),
  interest_transaction_id UUID REFERENCES finance.transactions (id),
  created_at              TIMESTAMPTZ NOT NULL,
  reversed_at             TIMESTAMPTZ,
  CONSTRAINT card_bill_payments_id_company_key UNIQUE (id, company_id),
  CONSTRAINT card_bill_payments_amount_check CHECK (amount > 0),
  CONSTRAINT card_bill_payments_bank_key UNIQUE (bank_transaction_id),
  CONSTRAINT card_bill_payments_card_key UNIQUE (card_transaction_id),
  CONSTRAINT card_bill_payments_interest_key UNIQUE (interest_transaction_id),
  CONSTRAINT card_bill_payments_bill_fkey FOREIGN KEY (bill_id, company_id)
    REFERENCES finance.card_bills (id, company_id)
);
CREATE INDEX card_bill_payments_bill_idx ON finance.card_bill_payments (bill_id);
CREATE INDEX card_bill_payments_company_idx ON finance.card_bill_payments (company_id);

DO $$
DECLARE
  def TEXT;
  origins TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.transactions'::regclass AND contype = 'c'
    AND conname = 'transactions_origin_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO origins
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF origins IS DISTINCT FROM ARRAY['intercompany', 'manual', 'settlement', 'transfer'] THEN
    RAISE EXCEPTION 'transactions_origin_check is not in a known shape (origins %): %', origins, def;
  END IF;
  ALTER TABLE finance.transactions
    RENAME CONSTRAINT transactions_origin_check TO transactions_origin_check_old;
  ALTER TABLE finance.transactions ADD CONSTRAINT transactions_origin_check
    CHECK (origin IN ('manual', 'settlement', 'transfer', 'intercompany', 'card_bill',
                      'card_refund')) NOT VALID;
  ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check_old;
END $$;

DO $$
DECLARE
  item record;
  def TEXT;
BEGIN
  FOR item IN SELECT * FROM (VALUES
    ('finance.account_period_closes', 'account_period_closes_compared_source_check',
     $t$CHECK ((compared_source = ANY (ARRAY['ledger'::text, 'typed'::text, 'counted'::text])))$t$),
    ('finance.document_links', 'document_links_target_check',
     $t$CHECK ((target = ANY (ARRAY['title'::text, 'settlement'::text])))$t$),
    ('finance.document_links', 'document_links_target_shape_check',
     $t$CHECK ((((target = 'title'::text) AND (title_id IS NOT NULL) AND (settlement_id IS NULL)) OR ((target = 'settlement'::text) AND (settlement_id IS NOT NULL) AND (title_id IS NULL))))$t$),
    ('finance.document_links', 'document_links_type_target_check',
     $t$CHECK ((((target = 'title'::text) AND (doc_type = ANY (ARRAY['nota_fiscal'::text, 'boleto'::text, 'cupom'::text, 'contrato'::text, 'pedido'::text, 'outro'::text]))) OR ((target = 'settlement'::text) AND (doc_type = ANY (ARRAY['comprovante'::text, 'recibo'::text, 'outro'::text])))))$t$)
  ) AS known (rel, name, expected)
  LOOP
    SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
    WHERE conrelid = item.rel::regclass AND contype = 'c' AND conname = item.name;
    IF def IS DISTINCT FROM item.expected THEN
      RAISE EXCEPTION '% is not in a known shape: %', item.name, def;
    END IF;
  END LOOP;
END $$;

ALTER TABLE finance.account_period_closes
  DROP CONSTRAINT account_period_closes_compared_source_check,
  ADD CONSTRAINT account_period_closes_compared_source_check
    CHECK (compared_source IN ('ledger', 'typed', 'counted', 'bill')) NOT VALID;

ALTER TABLE finance.document_links ADD COLUMN card_bill_payment_id UUID;
ALTER TABLE finance.document_links
  ADD CONSTRAINT document_links_card_bill_payment_fkey
    FOREIGN KEY (card_bill_payment_id, company_id)
    REFERENCES finance.card_bill_payments (id, company_id) NOT VALID,
  DROP CONSTRAINT document_links_target_check,
  DROP CONSTRAINT document_links_target_shape_check,
  DROP CONSTRAINT document_links_type_target_check,
  ADD CONSTRAINT document_links_target_check
    CHECK (target IN ('title', 'settlement', 'card_bill_payment')) NOT VALID,
  ADD CONSTRAINT document_links_target_shape_check CHECK (
    (target = 'title') = (title_id IS NOT NULL)
    AND (target = 'settlement') = (settlement_id IS NOT NULL)
    AND (target = 'card_bill_payment') = (card_bill_payment_id IS NOT NULL)) NOT VALID,
  ADD CONSTRAINT document_links_type_target_check CHECK (
    (target = 'title'
      AND doc_type IN ('nota_fiscal', 'boleto', 'cupom', 'contrato', 'pedido', 'outro'))
    OR (target IN ('settlement', 'card_bill_payment')
      AND doc_type IN ('comprovante', 'recibo', 'outro'))) NOT VALID;
CREATE UNIQUE INDEX document_links_live_card_bill_payment_key
  ON finance.document_links (document_id, card_bill_payment_id)
  WHERE unlinked_at IS NULL AND card_bill_payment_id IS NOT NULL;
CREATE INDEX document_links_card_bill_payment_idx
  ON finance.document_links (card_bill_payment_id) WHERE card_bill_payment_id IS NOT NULL;
```

The figures of one card, the two guards of D7 and the change to `transactions_period_guard`:

```sql
CREATE FUNCTION finance.card_bill_figures(p_card_id uuid)
RETURNS TABLE (id uuid, month date, closes_on date, due_on date, total bigint, paid bigint,
               taken bigint, credit_in bigint, credit_out bigint, open_amount bigint)
LANGUAGE sql STABLE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
  WITH lines AS (
    SELECT i.bill_id, SUM(i.amount) AS total
    FROM finance.card_installments i
    JOIN finance.card_entries e ON e.id = i.entry_id AND e.reversed_at IS NULL
    WHERE e.card_id = p_card_id GROUP BY i.bill_id
  ), paid AS (
    SELECT y.bill_id, SUM(y.amount) AS paid FROM finance.card_bill_payments y
    JOIN finance.card_bills k ON k.id = y.bill_id
    WHERE k.card_id = p_card_id AND y.reversed_at IS NULL GROUP BY y.bill_id
  ), taken AS (
    SELECT r.from_bill_id AS bill_id, SUM(r.amount) AS taken FROM finance.card_carries r
    JOIN finance.card_entries e ON e.id = r.entry_id AND e.reversed_at IS NULL
    WHERE e.card_id = p_card_id GROUP BY r.from_bill_id
  ), base AS (
    SELECT b.id, b.card_id, b.month, b.closes_on, b.due_on,
           COALESCE(l.total, 0) AS total, COALESCE(p.paid, 0) AS paid, COALESCE(t.taken, 0) AS taken,
           SUM(COALESCE(l.total, 0) - COALESCE(p.paid, 0) - COALESCE(t.taken, 0))
             OVER (PARTITION BY b.card_id ORDER BY b.month) AS running
    FROM finance.card_bills b
    LEFT JOIN lines l ON l.bill_id = b.id
    LEFT JOIN paid p ON p.bill_id = b.id
    LEFT JOIN taken t ON t.bill_id = b.id
    WHERE b.card_id = p_card_id
  ), credit AS (
    SELECT base.*,
           GREATEST(0, MAX(running) OVER (PARTITION BY card_id ORDER BY month)) - running AS credit_out
    FROM base
  ), bills AS (
    SELECT credit.*,
           COALESCE(LAG(credit_out) OVER (PARTITION BY card_id ORDER BY month), 0) AS credit_in
    FROM credit
  )
  SELECT id, month, closes_on, due_on, total::bigint, paid::bigint, taken::bigint,
         credit_in::bigint, credit_out::bigint,
         GREATEST(0, total - paid - taken - credit_in)::bigint AS open_amount
  FROM bills ORDER BY month
$$;

CREATE FUNCTION finance.check_card_bill_month(
  p_company_id uuid, p_account_id uuid, p_month date
) RETURNS void
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  PERFORM pg_advisory_xact_lock_shared(
    hashtextextended(finance.period_key(p_company_id, p_month), 0));
  IF EXISTS (
    SELECT 1 FROM finance.account_period_closes
    WHERE company_id = p_company_id AND account_id = p_account_id AND month >= p_month
      AND compared_source = 'bill' AND reopened_at IS NULL
  ) THEN
    RAISE EXCEPTION USING
      ERRCODE = 'SC001',
      MESSAGE = 'period_closed',
      DETAIL = 'account:' || p_account_id::text || ':' || to_char(p_month, 'YYYY-MM');
  END IF;
END
$$;

CREATE FUNCTION finance.card_installments_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  item record;
BEGIN
  IF TG_OP = 'DELETE' AND current_setting('finance.purging_company', true)
       = OLD.company_id::text || ':' || txid_current()::text THEN
    RETURN OLD;
  END IF;
  FOR item IN
    SELECT b.company_id, c.account_id, b.month
    FROM finance.card_bills b JOIN finance.credit_cards c ON c.card_id = b.card_id
    WHERE b.id = ANY (CASE TG_OP
      WHEN 'INSERT' THEN ARRAY[NEW.bill_id]
      WHEN 'DELETE' THEN ARRAY[OLD.bill_id]
      ELSE ARRAY[OLD.bill_id, NEW.bill_id] END)
    ORDER BY b.month
  LOOP
    PERFORM finance.check_card_bill_month(item.company_id, item.account_id, item.month);
  END LOOP;
  RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
END
$$;

CREATE TRIGGER card_installments_period_guard
  BEFORE INSERT OR DELETE OR UPDATE OF bill_id, amount ON finance.card_installments
  FOR EACH ROW EXECUTE FUNCTION finance.card_installments_period_guard();

CREATE FUNCTION finance.card_entries_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_account uuid;
  v_month date;
BEGIN
  SELECT account_id INTO v_account FROM finance.credit_cards WHERE card_id = NEW.card_id;
  FOR v_month IN
    SELECT DISTINCT b.month FROM finance.card_installments i
    JOIN finance.card_bills b ON b.id = i.bill_id WHERE i.entry_id = NEW.id ORDER BY 1
  LOOP
    PERFORM finance.check_card_bill_month(NEW.company_id, v_account, v_month);
  END LOOP;
  RETURN NEW;
END
$$;

CREATE TRIGGER card_entries_period_guard
  BEFORE UPDATE OF reversed_at ON finance.card_entries
  FOR EACH ROW EXECUTE FUNCTION finance.card_entries_period_guard();

CREATE FUNCTION finance.check_card_start(
  p_company_id uuid, p_account_id uuid, p_on date
) RETURNS void
LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM finance.credit_cards
    WHERE account_id = p_account_id AND company_id = p_company_id AND controlled_from > p_on
  ) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_before_start',
      DETAIL = 'account:' || p_account_id::text;
  END IF;
END
$$;

CREATE OR REPLACE FUNCTION finance.transactions_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'period_guard', DETAIL = TG_TABLE_NAME;
  END IF;
  IF TG_OP = 'DELETE'
     AND current_setting('finance.purging_company', true)
           = OLD.company_id::text || ':' || txid_current()::text THEN
    RETURN OLD;
  END IF;
  IF TG_OP = 'UPDATE'
     AND OLD.account_id IS NOT DISTINCT FROM NEW.account_id
     AND OLD.direction IS NOT DISTINCT FROM NEW.direction
     AND OLD.amount IS NOT DISTINCT FROM NEW.amount
     AND OLD.occurred_on IS NOT DISTINCT FROM NEW.occurred_on
     AND OLD.deleted_at IS NOT DISTINCT FROM NEW.deleted_at
     AND OLD.category_id IS NOT DISTINCT FROM NEW.category_id
     AND OLD.planting_id IS NOT DISTINCT FROM NEW.planting_id
     AND OLD.origin IS NOT DISTINCT FROM NEW.origin
     AND OLD.origin_id IS NOT DISTINCT FROM NEW.origin_id
     AND OLD.company_id IS NOT DISTINCT FROM NEW.company_id THEN
    RETURN NEW;
  END IF;
  IF TG_OP <> 'UPDATE'
     OR (OLD.account_id, OLD.direction, OLD.amount, OLD.occurred_on, OLD.deleted_at)
        IS DISTINCT FROM
        (NEW.account_id, NEW.direction, NEW.amount, NEW.occurred_on, NEW.deleted_at) THEN
    IF TG_OP IN ('UPDATE', 'DELETE') THEN
      PERFORM finance.check_card_start(OLD.company_id, OLD.account_id, OLD.occurred_on);
    END IF;
    IF TG_OP IN ('INSERT', 'UPDATE') THEN
      PERFORM finance.check_card_start(NEW.company_id, NEW.account_id, NEW.occurred_on);
    END IF;
  END IF;
  IF TG_OP = 'INSERT' AND NEW.origin = 'card_bill' AND NEW.direction = 'in'
     AND EXISTS (SELECT 1 FROM finance.credit_cards c
                 WHERE c.account_id = NEW.account_id AND c.company_id = NEW.company_id) THEN
    PERFORM pg_advisory_xact_lock_shared(hashtextextended(finance.period_key(
      NEW.company_id, date_trunc('month', NEW.occurred_on)::date), 0));
    RETURN NEW;
  END IF;
  IF TG_OP = 'UPDATE' AND OLD.deleted_at IS NULL AND NEW.deleted_at IS NOT NULL
     AND to_jsonb(OLD) - ARRAY['deleted_at', 'version'] = to_jsonb(NEW) - ARRAY['deleted_at', 'version']
     AND EXISTS (SELECT 1 FROM finance.card_bill_payments p
                 WHERE p.card_transaction_id = OLD.id AND p.company_id = OLD.company_id) THEN
    PERFORM pg_advisory_xact_lock_shared(hashtextextended(finance.period_key(
      OLD.company_id, date_trunc('month', OLD.occurred_on)::date), 0));
    RETURN NEW;
  END IF;
  IF TG_OP IN ('UPDATE', 'DELETE') THEN
    PERFORM finance.check_transaction_period(OLD.company_id, OLD.account_id, OLD.occurred_on);
  END IF;
  IF TG_OP IN ('INSERT', 'UPDATE') THEN
    PERFORM finance.check_transaction_period(NEW.company_id, NEW.account_id, NEW.occurred_on);
    RETURN NEW;
  END IF;
  RETURN OLD;
END
$$;

CREATE FUNCTION finance.card_closed_bills_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_card uuid;
  v_month date;
BEGIN
  IF TG_TABLE_NAME = 'card_entries' THEN
    v_card := NEW.card_id;
  ELSE
    SELECT card_id INTO v_card FROM finance.card_bills WHERE id = NEW.bill_id;
  END IF;
  IF NOT EXISTS (
    SELECT 1 FROM finance.credit_cards c
    JOIN finance.account_period_closes p
      ON p.account_id = c.account_id AND p.company_id = c.company_id
    WHERE c.card_id = v_card AND p.compared_source = 'bill' AND p.reopened_at IS NULL
  ) THEN
    RETURN NULL;
  END IF;
  SELECT f.month INTO v_month
  FROM finance.card_bill_figures(v_card) f
  JOIN finance.credit_cards c ON c.card_id = v_card
  JOIN finance.account_period_closes p
    ON p.account_id = c.account_id AND p.company_id = c.company_id AND p.month = f.month
   AND p.compared_source = 'bill' AND p.reopened_at IS NULL
  WHERE p.system_balance <> f.total - f.credit_in
  ORDER BY f.month LIMIT 1;
  IF v_month IS NOT NULL THEN
    RAISE EXCEPTION USING ERRCODE = 'SC001', MESSAGE = 'period_closed',
      DETAIL = 'card_credit:' || v_card::text || ':' || to_char(v_month, 'YYYY-MM');
  END IF;
  RETURN NULL;
END
$$;

CREATE CONSTRAINT TRIGGER card_bill_payments_closed_check
  AFTER INSERT OR UPDATE ON finance.card_bill_payments
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.card_closed_bills_check();
CREATE CONSTRAINT TRIGGER card_entries_closed_check
  AFTER UPDATE ON finance.card_entries
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.card_closed_bills_check();
```

The checks of D4:

```sql
CREATE FUNCTION finance.card_rows_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_ok boolean;
BEGIN
  IF TG_TABLE_NAME = 'card_entries' THEN
    v_ok := NEW.transaction_id IS NULL OR EXISTS (
      SELECT 1 FROM finance.transactions t JOIN finance.credit_cards c ON c.card_id = NEW.card_id
      WHERE t.id = NEW.transaction_id AND t.company_id = NEW.company_id
        AND t.account_id = c.account_id);
  ELSIF TG_TABLE_NAME = 'card_carries' THEN
    v_ok := EXISTS (
      SELECT 1 FROM finance.card_entries e JOIN finance.card_bills b ON b.id = NEW.from_bill_id
      WHERE e.id = NEW.entry_id AND e.kind = 'carry' AND e.card_id = b.card_id);
  ELSIF TG_TABLE_NAME = 'card_installments' THEN
    v_ok := EXISTS (
      SELECT 1 FROM finance.card_entries e JOIN finance.card_bills b ON b.id = NEW.bill_id
      WHERE e.id = NEW.entry_id AND e.card_id = b.card_id AND e.reversed_at IS NULL);
  ELSE
    v_ok := EXISTS (
      SELECT 1 FROM finance.card_bills b
      JOIN finance.credit_cards c ON c.card_id = b.card_id
      JOIN finance.transactions i ON i.id = NEW.card_transaction_id
        AND i.company_id = NEW.company_id AND i.account_id = c.account_id AND i.direction = 'in'
      JOIN finance.transactions o ON o.id = NEW.bank_transaction_id
        AND o.company_id = NEW.company_id AND o.account_id <> c.account_id AND o.direction = 'out'
      WHERE b.id = NEW.bill_id)
      AND (NEW.interest_transaction_id IS NULL OR EXISTS (
        SELECT 1 FROM finance.transactions t JOIN finance.transactions o
          ON o.id = NEW.bank_transaction_id AND o.account_id = t.account_id
        WHERE t.id = NEW.interest_transaction_id AND t.company_id = NEW.company_id
          AND t.direction = 'out'));
  END IF;
  IF NOT v_ok THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_mismatch', DETAIL = TG_TABLE_NAME;
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER card_entries_check BEFORE INSERT ON finance.card_entries
  FOR EACH ROW EXECUTE FUNCTION finance.card_rows_check();
CREATE TRIGGER card_carries_check BEFORE INSERT ON finance.card_carries
  FOR EACH ROW EXECUTE FUNCTION finance.card_rows_check();
CREATE TRIGGER card_installments_check BEFORE INSERT OR UPDATE OF bill_id ON finance.card_installments
  FOR EACH ROW EXECUTE FUNCTION finance.card_rows_check();
CREATE TRIGGER card_bill_payments_check BEFORE INSERT ON finance.card_bill_payments
  FOR EACH ROW EXECUTE FUNCTION finance.card_rows_check();

CREATE FUNCTION finance.check_card_transaction(p_id uuid) RETURNS void
LANGUAGE plpgsql STABLE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  t finance.transactions%ROWTYPE;
  v_live integer;
  v_valid integer;
BEGIN
  SELECT * INTO t FROM finance.transactions WHERE id = p_id;
  IF NOT FOUND THEN
    RETURN;
  END IF;
  SELECT count(*), count(*) FILTER (WHERE valid) INTO v_live, v_valid
  FROM (
    SELECT c.account_id = t.account_id
             AND (SELECT SUM(i.amount) FROM finance.card_installments i WHERE i.entry_id = e.id)
               = CASE WHEN t.direction = 'out' THEN t.amount ELSE -t.amount END AS valid
    FROM finance.card_entries e JOIN finance.credit_cards c ON c.card_id = e.card_id
    WHERE e.transaction_id = t.id AND e.reversed_at IS NULL
    UNION ALL
    SELECT p.amount = t.amount AND p.paid_on = t.occurred_on
             AND CASE WHEN p.card_transaction_id = t.id
                 THEN t.direction = 'in' AND t.account_id = c.account_id
                 ELSE t.direction = 'out' AND NOT EXISTS (
                   SELECT 1 FROM finance.credit_cards o WHERE o.account_id = t.account_id) END
    FROM finance.card_bill_payments p
    JOIN finance.card_bills b ON b.id = p.bill_id
    JOIN finance.credit_cards c ON c.card_id = b.card_id
    WHERE t.id IN (p.card_transaction_id, p.bank_transaction_id) AND p.reversed_at IS NULL
  ) uses;
  IF v_live <> v_valid
     OR t.deleted_at IS NOT NULL AND v_live > 0
     OR t.deleted_at IS NOT NULL AND EXISTS (
       SELECT 1 FROM finance.card_bill_payments p
       WHERE p.interest_transaction_id = t.id AND p.reversed_at IS NULL)
     OR t.deleted_at IS NULL AND v_live <> 1 AND EXISTS (
       SELECT 1 FROM finance.credit_cards c
       WHERE c.account_id = t.account_id AND t.occurred_on >= c.controlled_from)
     OR t.origin = 'card_bill' AND NOT EXISTS (
       SELECT 1 FROM finance.card_bill_payments p
       WHERE p.id = t.origin_id AND p.company_id = t.company_id
         AND t.id IN (p.bank_transaction_id, p.card_transaction_id)
         AND p.amount = t.amount AND p.paid_on = t.occurred_on
         AND (p.reversed_at IS NULL) = (t.deleted_at IS NULL)) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_entry_missing',
      DETAIL = 'transaction:' || t.id::text;
  END IF;
END
$$;

CREATE FUNCTION finance.card_transactions_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  e finance.card_entries%ROWTYPE;
  v_expected bigint;
BEGIN
  IF TG_TABLE_NAME = 'transactions' THEN
    PERFORM finance.check_card_transaction(NEW.id);
    RETURN NULL;
  ELSIF TG_TABLE_NAME = 'card_bill_payments' THEN
    PERFORM finance.check_card_transaction(NEW.card_transaction_id);
    PERFORM finance.check_card_transaction(NEW.bank_transaction_id);
    PERFORM finance.check_card_transaction(NEW.interest_transaction_id);
    RETURN NULL;
  ELSIF TG_TABLE_NAME = 'card_installments' THEN
    SELECT * INTO e FROM finance.card_entries WHERE id = NEW.entry_id;
  ELSE
    e := NEW;
  END IF;
  IF e.kind = 'carry' THEN
    SELECT amount INTO v_expected FROM finance.card_carries WHERE entry_id = e.id;
  ELSIF e.transaction_id IS NOT NULL THEN
    SELECT CASE WHEN direction = 'out' THEN amount ELSE -amount END INTO v_expected
    FROM finance.transactions WHERE id = e.transaction_id;
  ELSE
    RETURN NULL;
  END IF;
  IF v_expected IS DISTINCT FROM
     (SELECT SUM(amount) FROM finance.card_installments WHERE entry_id = e.id) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_entry_sum',
      DETAIL = 'entry:' || e.id::text;
  END IF;
  IF e.transaction_id IS NOT NULL THEN
    PERFORM finance.check_card_transaction(e.transaction_id);
  END IF;
  RETURN NULL;
END
$$;

CREATE CONSTRAINT TRIGGER transactions_card_check
  AFTER INSERT OR UPDATE OF account_id, direction, amount, occurred_on, origin, origin_id, deleted_at
  ON finance.transactions DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.card_transactions_check();
CREATE CONSTRAINT TRIGGER card_entries_transaction_check
  AFTER INSERT OR UPDATE ON finance.card_entries DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.card_transactions_check();
CREATE CONSTRAINT TRIGGER card_installments_transaction_check
  AFTER INSERT ON finance.card_installments DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.card_transactions_check();
CREATE CONSTRAINT TRIGGER card_bill_payments_transaction_check
  AFTER INSERT OR UPDATE ON finance.card_bill_payments DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW EXECUTE FUNCTION finance.card_transactions_check();

CREATE FUNCTION finance.card_append_only() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_ended text;
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
  END IF;
  IF TG_OP = 'DELETE' THEN
    IF current_setting('finance.purging_company', true)
         = OLD.company_id::text || ':' || txid_current()::text THEN
      RETURN OLD;
    END IF;
    IF TG_TABLE_NAME = 'title_reimbursements' AND to_jsonb(OLD) ->> 'undone_at' IS NOT NULL THEN
      RETURN OLD;
    END IF;
  ELSE
    IF TG_TABLE_NAME = 'card_installments' THEN
      SELECT reversed_at::text INTO v_ended FROM finance.card_entries
      WHERE id = (to_jsonb(OLD) ->> 'entry_id')::uuid;
    ELSE
      v_ended := COALESCE(to_jsonb(OLD) ->> 'reversed_at', to_jsonb(OLD) ->> 'undone_at');
    END IF;
    IF v_ended IS NULL AND to_jsonb(OLD) - COALESCE(TG_ARGV, '{}')
                       = to_jsonb(NEW) - COALESCE(TG_ARGV, '{}') THEN
      RETURN NEW;
    END IF;
  END IF;
  RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
END
$$;

CREATE FUNCTION finance.card_dates_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_today CONSTANT date := (now() AT TIME ZONE 'America/Sao_Paulo')::date;
BEGIN
  IF TG_TABLE_NAME = 'card_bills'
        AND (to_jsonb(OLD) ->> 'closes_on')::date > v_today
        AND (to_jsonb(NEW) ->> 'closes_on')::date > v_today
     OR TG_TABLE_NAME = 'credit_card_terms'
        AND (to_jsonb(OLD) ->> 'from_month')::date > date_trunc('month', v_today)::date THEN
    RETURN NEW;
  END IF;
  RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
END
$$;

DO $$
DECLARE
  item record;
BEGIN
  FOR item IN SELECT * FROM (VALUES
    ('credit_cards', '''limit_amount'''),
    ('credit_card_terms', '''closing_day'', ''due_day'''),
    ('card_bills', '''closes_on'', ''due_on'''),
    ('card_entries', '''reversed_at'', ''shift'''),
    ('card_installments', '''bill_id'''),
    ('card_carries', ''),
    ('card_bill_payments', '''reversed_at''')
  ) AS t (name, allowed)
  LOOP
    EXECUTE format('CREATE TRIGGER %1$s_append_only BEFORE UPDATE OR DELETE ON finance.%1$s
      FOR EACH ROW EXECUTE FUNCTION finance.card_append_only(%2$s)', item.name, item.allowed);
    EXECUTE format('CREATE TRIGGER %1$s_append_only_truncate BEFORE TRUNCATE ON finance.%1$s
      FOR EACH STATEMENT EXECUTE FUNCTION finance.card_append_only()', item.name);
  END LOOP;
END $$;

CREATE TRIGGER card_bills_dates_check BEFORE UPDATE ON finance.card_bills
  FOR EACH ROW EXECUTE FUNCTION finance.card_dates_check();
CREATE TRIGGER credit_card_terms_dates_check BEFORE UPDATE ON finance.credit_card_terms
  FOR EACH ROW EXECUTE FUNCTION finance.card_dates_check();
```

**M2 is two files, each in its own transaction and with its own `lock_timeout`:** the one above, then the one that validates what it added as `NOT VALID` (the `CHECK`s of `transactions`, `account_period_closes` and `document_links`, and the foreign key of `document_links`). The down of the second does nothing.

**Only a credit card on a `card` account has bills.** `credit_cards` keeps both kinds as fixed columns, and its foreign keys carry them, so the database refuses a debit card, a bank or cash account, and a later change of either kind. The unique key this needs on `finance.accounts` covers rows in production: it can't fail, because `id` alone is already unique, and the user approved it on 2026-12-24.

**The views come in a migration of C2's own, before any code saves the third target.** It replaces `document_visible_links` and `restricted_documents`; their text is written with C2 and reviewed with it.

- **Order:** M2, its validation, the views, and only then the code that links a document to a bill's payment. They are released together, never the code without the views. A test of C2 proves that such a link can't be saved while the views don't read it.
- `restricted_documents`: the document of a bill's payment is restricted when any purchase in the bill is payroll. **Proposed; the user confirms it with C2's texts.**
- `document_retention` already reads every link, whatever its target, so it doesn't change. A test of M2 says so.

**M3, with C3** (D8):

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.expense_refunds (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  origin      TEXT NOT NULL,
  origin_id   UUID NOT NULL,
  amount      BIGINT NOT NULL,
  refunded_on DATE NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  reversed_at TIMESTAMPTZ,
  CONSTRAINT expense_refunds_id_company_key UNIQUE (id, company_id),
  CONSTRAINT expense_refunds_origin_check CHECK (origin IN ('settlement', 'transaction', 'category')),
  CONSTRAINT expense_refunds_amount_check CHECK (amount > 0)
);
CREATE INDEX expense_refunds_company_date_idx ON finance.expense_refunds (company_id, refunded_on);
CREATE INDEX expense_refunds_origin_idx ON finance.expense_refunds (origin, origin_id);

CREATE FUNCTION finance.expense_refunds_check() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF NOT (CASE NEW.origin
    WHEN 'settlement' THEN EXISTS (SELECT 1 FROM finance.settlements
      WHERE id = NEW.origin_id AND company_id = NEW.company_id AND deleted_at IS NULL)
    WHEN 'transaction' THEN EXISTS (SELECT 1 FROM finance.transactions
      WHERE id = NEW.origin_id AND company_id = NEW.company_id AND origin = 'manual'
        AND direction = 'out' AND deleted_at IS NULL)
    ELSE EXISTS (SELECT 1 FROM finance.categories
      WHERE id = NEW.origin_id AND company_id = NEW.company_id AND kind = 'expense') END) THEN
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_mismatch', DETAIL = TG_TABLE_NAME;
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER expense_refunds_check BEFORE INSERT ON finance.expense_refunds
  FOR EACH ROW EXECUTE FUNCTION finance.expense_refunds_check();
CREATE TRIGGER expense_refunds_append_only BEFORE UPDATE OR DELETE ON finance.expense_refunds
  FOR EACH ROW EXECUTE FUNCTION finance.card_append_only('reversed_at');
CREATE TRIGGER expense_refunds_append_only_truncate BEFORE TRUNCATE ON finance.expense_refunds
  FOR EACH STATEMENT EXECUTE FUNCTION finance.card_append_only();
```

The same migration replaces `finance.restricted_documents` with more branches, after the table: the document of a bill's payment is restricted also when the bill ever had the refund of a payroll title's purchase, or a charge or a refund of a payroll category. **The part about the category is proposed, on the stricter side; the user confirms it.** Its way back restores the view before it drops the table.

**M4, with C4** (D9). `finance.assert_offsets_checks_known()` is replaced first, its text copied whole, with `paid_by_other` among the known purposes; the same list grows in the export.

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.card_labels (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  version    BIGINT NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT card_labels_id_company_key UNIQUE (id, company_id)
);
CREATE UNIQUE INDEX card_labels_name_key ON finance.card_labels (company_id, name)
  WHERE deleted_at IS NULL;

ALTER TABLE finance.offsets ADD CONSTRAINT offsets_id_company_key UNIQUE (id, company_id);

CREATE TABLE finance.offset_card_labels (
  offset_id  UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  label_id   UUID NOT NULL,
  CONSTRAINT offset_card_labels_offset_fkey FOREIGN KEY (offset_id, company_id)
    REFERENCES finance.offsets (id, company_id),
  CONSTRAINT offset_card_labels_label_fkey FOREIGN KEY (label_id, company_id)
    REFERENCES finance.card_labels (id, company_id)
);
CREATE INDEX offset_card_labels_label_idx ON finance.offset_card_labels (label_id);
CREATE INDEX offset_card_labels_company_idx ON finance.offset_card_labels (company_id);

CREATE TABLE finance.title_reimbursements (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL,
  title_id           UUID NOT NULL,
  installment_number SMALLINT NOT NULL,
  partner_id         UUID NOT NULL,
  paid_on            DATE NOT NULL,
  created_at         TIMESTAMPTZ NOT NULL,
  undone_at          TIMESTAMPTZ,
  CONSTRAINT title_reimbursements_title_fkey FOREIGN KEY (title_id, company_id)
    REFERENCES finance.titles (id, company_id)
);
CREATE UNIQUE INDEX title_reimbursements_live_key
  ON finance.title_reimbursements (title_id, installment_number) WHERE undone_at IS NULL;
CREATE INDEX title_reimbursements_partner_idx ON finance.title_reimbursements (company_id, partner_id);

CREATE TRIGGER title_reimbursements_append_only BEFORE UPDATE OR DELETE ON finance.title_reimbursements
  FOR EACH ROW EXECUTE FUNCTION finance.card_append_only('undone_at');
CREATE TRIGGER title_reimbursements_append_only_truncate BEFORE TRUNCATE ON finance.title_reimbursements
  FOR EACH STATEMENT EXECUTE FUNCTION finance.card_append_only();
CREATE TRIGGER offset_card_labels_append_only BEFORE UPDATE OR DELETE ON finance.offset_card_labels
  FOR EACH ROW EXECUTE FUNCTION finance.card_append_only();
CREATE TRIGGER offset_card_labels_append_only_truncate BEFORE TRUNCATE ON finance.offset_card_labels
  FOR EACH STATEMENT EXECUTE FUNCTION finance.card_append_only();

DO $$
DECLARE
  def TEXT;
  purposes TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.offsets'::regclass AND contype = 'c' AND conname = 'offsets_purpose_check';
  SELECT array_agg(DISTINCT m[1] ORDER BY m[1]) INTO purposes
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS m;
  IF purposes IS NULL OR NOT purposes @> ARRAY['barter', 'encontro', 'not_charged', 'creditor_forgave']
     OR purposes && ARRAY['paid_by_other'] THEN
    RAISE EXCEPTION 'offsets_purpose_check is not in a known shape (purposes %): %', purposes, def;
  END IF;
  ALTER TABLE finance.offsets RENAME CONSTRAINT offsets_purpose_check TO offsets_purpose_check_old;
  EXECUTE format('ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(p), ', ' ORDER BY p) FROM unnest(purposes || 'paid_by_other'::text) AS p));
  ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check_old;
END $$;
```

**M5, with C5** (D10). `titles_origin_check` and `titles_partner_check` also gain `intercompany_refund_receivable` and `intercompany_refund_payable`, and `offsets_purpose_check` gains `intercompany_refund`, with the same recognition by content and the same replacement of `assert_offsets_checks_known()`. The three `CHECK`s enter `NOT VALID`, after the table below, and the next migration validates them. **C4 goes out before C5 or in the same release, never after:** M4 replaces the known purposes of `assert_offsets_checks_known()` without `intercompany_refund`, so it would refuse a database that already has M5, and the `api` wouldn't start:

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.intercompany_payments ADD COLUMN payroll BOOLEAN;
UPDATE finance.intercompany_payments p
SET payroll = EXISTS (
  SELECT 1 FROM finance.payroll_titles t
  WHERE t.title_id = s.title_id AND t.company_id = s.company_id)
FROM finance.settlements s
WHERE s.id = p.settlement_id AND s.company_id = p.expense_company_id;

CREATE TABLE finance.intercompany_refunds (
  id                         UUID PRIMARY KEY,
  payment_id                 UUID NOT NULL REFERENCES finance.intercompany_payments (id),
  amount                     BIGINT NOT NULL,
  reduced_amount             BIGINT NOT NULL,
  payroll                    BOOLEAN NOT NULL,
  refunded_on                DATE NOT NULL,
  expense_company_id         UUID,
  expense_refund_id          UUID,
  expense_reduction_id       UUID,
  expense_receivable_id      UUID,
  account_company_id         UUID,
  account_transaction_id     UUID,
  account_reduction_id       UUID,
  account_payable_id         UUID,
  created_by                 UUID NOT NULL,
  created_at                 TIMESTAMPTZ NOT NULL,
  reversed_by                UUID,
  reversed_at                TIMESTAMPTZ,
  CONSTRAINT intercompany_refunds_amount_check
    CHECK (amount > 0 AND reduced_amount BETWEEN 0 AND amount),
  CONSTRAINT intercompany_refunds_expense_side CHECK (
    (expense_company_id IS NULL) = (expense_refund_id IS NULL)
    AND (expense_reduction_id IS NOT NULL) = (expense_company_id IS NOT NULL AND reduced_amount > 0)
    AND (expense_receivable_id IS NOT NULL) = (expense_company_id IS NOT NULL AND reduced_amount < amount)),
  CONSTRAINT intercompany_refunds_account_side CHECK (
    (account_company_id IS NULL) = (account_transaction_id IS NULL)
    AND (account_reduction_id IS NOT NULL) = (account_company_id IS NOT NULL AND reduced_amount > 0)
    AND (account_payable_id IS NOT NULL) = (account_company_id IS NOT NULL AND reduced_amount < amount)),
  CONSTRAINT intercompany_refunds_one_side
    CHECK (expense_company_id IS NOT NULL OR account_company_id IS NOT NULL),
  CONSTRAINT intercompany_refunds_reversed CHECK ((reversed_at IS NULL) = (reversed_by IS NULL))
);
CREATE INDEX intercompany_refunds_payment_idx ON finance.intercompany_refunds (payment_id);
CREATE INDEX intercompany_refunds_expense_idx ON finance.intercompany_refunds (expense_company_id)
  WHERE expense_company_id IS NOT NULL;
CREATE INDEX intercompany_refunds_account_idx ON finance.intercompany_refunds (account_company_id)
  WHERE account_company_id IS NOT NULL;

CREATE FUNCTION finance.intercompany_refunds_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  expense_side CONSTANT text[] := ARRAY['expense_company_id', 'expense_refund_id',
    'expense_reduction_id', 'expense_receivable_id'];
  account_side CONSTANT text[] := ARRAY['account_company_id', 'account_transaction_id',
    'account_reduction_id', 'account_payable_id'];
  v_purging CONSTANT text := current_setting('finance.purging_company', true);
BEGIN
  IF TG_OP = 'INSERT' THEN
    IF EXISTS (SELECT 1 FROM finance.intercompany_payments p
               WHERE p.id = NEW.payment_id AND p.expense_company_id = NEW.expense_company_id
                 AND p.account_company_id = NEW.account_company_id AND p.deleted_at IS NULL
               FOR SHARE) THEN
      RETURN NEW;
    END IF;
    RAISE EXCEPTION USING ERRCODE = 'SC003', MESSAGE = 'card_mismatch', DETAIL = TG_TABLE_NAME;
  END IF;
  IF TG_OP = 'DELETE' THEN
    IF OLD.account_company_id IS NULL
         AND v_purging = OLD.expense_company_id::text || ':' || txid_current()::text
       OR OLD.expense_company_id IS NULL
         AND v_purging = OLD.account_company_id::text || ':' || txid_current()::text THEN
      RETURN OLD;
    END IF;
  ELSIF TG_OP = 'UPDATE' THEN
    IF OLD.reversed_at IS NULL AND NEW.reversed_at IS NOT NULL
       AND to_jsonb(OLD) - ARRAY['reversed_at', 'reversed_by']
         = to_jsonb(NEW) - ARRAY['reversed_at', 'reversed_by'] THEN
      RETURN NEW;
    END IF;
    IF v_purging = OLD.expense_company_id::text || ':' || txid_current()::text
         AND NEW.expense_company_id IS NULL
         AND to_jsonb(OLD) - expense_side = to_jsonb(NEW) - expense_side
       OR v_purging = OLD.account_company_id::text || ':' || txid_current()::text
         AND NEW.account_company_id IS NULL
         AND to_jsonb(OLD) - account_side = to_jsonb(NEW) - account_side THEN
      RETURN NEW;
    END IF;
  END IF;
  RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
END
$$;

CREATE TRIGGER intercompany_refunds_guard
  BEFORE INSERT OR UPDATE OR DELETE ON finance.intercompany_refunds
  FOR EACH ROW EXECUTE FUNCTION finance.intercompany_refunds_guard();
CREATE TRIGGER intercompany_refunds_guard_truncate BEFORE TRUNCATE ON finance.intercompany_refunds
  FOR EACH STATEMENT EXECUTE FUNCTION finance.intercompany_refunds_guard();
```

**With the cards offered,** `20261226100900` adds one index while `intercompany_refunds` is empty: `intercompany_refunds_transaction_live_key`, unique on `account_transaction_id` `WHERE reversed_at IS NULL`, so a transaction is of one standing refund. A purged side is null there.

**Down files,** for development, one per migration. M2's refuses to run when there is a card of kind `credit`, any row in `credit_cards`, a transaction of origin `card_bill` or `card_refund`, a document link of the third target, or a close with source `bill`; otherwise it drops the unique keys with the kind and restores the exact text of `transactions_period_guard` and of the `CHECK`s. The migration of the views has its own down, which refuses while a link of the third target exists and restores their text. M3 to M5 refuse while their tables or their new values have rows, and restore the `CHECK`s and `assert_offsets_checks_known()`.

**Forward-fix only from the first credit card on.** The previous binary refuses an unknown `cards.kind` and an unknown transaction `origin`. Credit cards are registered only when no older binary is serving.

**Accepted by the DBA:** single-column references to `transactions`, with no index added there. The insert triggers check company and account, which a composite key would not. `offsets_id_company_key` (M4) is built on a small table.

## D6. Every reader and writer

From a search of the production code of `main` e8d151a7, tests left out. "Purchase" is a payment with a credit card, "payment" the payment of a bill. A debit payment behaves as its bank account's in every row; only its label is new. **Change** marks what must be touched, in C1 or C2 unless a slice is named.

### Settlements

| Place (`finance`, `infra/database/` unless said) | What it must do | |
|---|---|---|
| `category_repository::report` | purchase counts by its settlement, on its date; payment has no settlement; "realizado" subtracts refunds; what was paid by someone else's card has its own column | **change** in C3 (refunds) and C4 (column) |
| `category_repository::in_use` | a category used only by a refund is in use: removing it would drop the refund from the report | **change** in C3 |
| `expense_report_repository`, `usecases/expense_report` | the same; the payment's interest counts as `manual`; the refund lowers the same supplier. Suppliers with a **negative** total stay, so the parts add up to the total: ordered last, drawn with no bar. `paid_by_other` has its own figure and isn't in `offset_paid` | **change** in C3 (refunds, negatives) and C4 (`paid_by_other`) |
| `title_repository`, `settlement_repository` | the account is Paga or Parcial as today; label "Com {nome}" | **change:** label |
| `usecases/settlement/{register,update,remove}` | card, installments, refusals of D4 (moving to a card with bills; a receivable) | **change** |
| `usecases/commercial::settle_paid` (input purchase, employee payment "já pago") | on a credit card it creates the entry | **change** in C4; until then it refuses (D4) |
| `document_repository`, views `document_counting_links`, `payment_proof_balances`, `titles_missing_receipt`, `titles_receipt_mismatch` | a purchase is kind `payment` and asks for a comprovante as today | no change |
| the same, for the payment of a bill | `document_links.target` accepts only `title` and `settlement` | **change:** a third target, `card_bill_payment`; the bill shows its own "Sem comprovante" |
| views `titles_missing_invoice`, `payroll_titles` | by title, not by account | no change |
| views `document_visible_links`, `restricted_documents` | must read a link to a bill payment too: a document linked only there can't vanish | **change:** `CREATE OR REPLACE` with the third target, in C2's own migration (D5) |
| view `document_retention` | reads every link, whatever its target | no change |
| `queries::find_salary_payments_since`, `payroll_queries`, `monthly_withholding_repository`, `competence` | by title and settlement; any account | no change |
| `queries::find_payroll_record_ids` | also returns the card entries that pay or refund a payroll title (below, The assistant) | **change** |
| `shareholder_repository` | "Pago em nome do sócio" counts a purchase on its date and subtracts its refunds. What is open is grouped by title **and creditor**: the installments marked to be paid back count for the person, the others for the partner. The payee filter shows amounts by the same rule | **change** in C3 (refunds) and C4 (person) |
| `intercompany_repository`, `usecases/intercompany/register`, `usecases/intercompany/remove` | the entry on A's card | **change** in C5 |
| `bank_statement_repository::system_side` | the bank side of a payment appears, named by its bill | **change:** origin and label |
| `unit_of_work` | writes and locks of D3 and D4 | **change** |
| `export/mod` | `baixas.csv` gains the card; new files for cards (C1), bills, entries, payments and carries (C2), refunds (C3), labels and accounts to pay back (C4), inter-company refunds (C5), each with only this company's ids and the other company's name. The export's own list of purposes gains each new one in the same slice: an unknown one stops the whole export | **change**, by slice |
| `company_data_repository` | delete order: payments, installments, entries, bills, terms and credit cards before `transactions`; `cards` before `accounts`; from C3 to C5 also `card_carries`, `expense_refunds`, `offset_card_labels` before `offsets`, `card_labels`, `title_reimbursements` before `titles`, and this side of `intercompany_refunds` before `intercompany_payments`; the cards locked as in D4; the count gains the new tables | **change** |

### Transactions

| Place | What it must do | |
|---|---|---|
| `account_repository`, `dashboard_queries` (`ACCOUNT_BALANCE_TOTAL`, `RECEIVING_CAPACITY_TOTALS`), `usecases/receiving_capacity` | each account's own balance doesn't change; which totals count a card is D11 | **change:** the total only |
| `queries::find_category_expenses` (drying cost), `find_planting_expenses` | read titles by due date, plus `manual`; subtract refunds by their date | **change** in C3: refunds |
| `app/adapters/finance_cost_directory` | passes the query above on | no change |
| `transaction_repository`, `usecases/transaction/{update,remove}` | the new origins; the refusals of D4; the interest's refusal; a bill payment's line names the other account, as a transfer's does. `period_balances` keeps listing the card with its balance | **change** |
| `usecases/transaction/register`, `usecases/account/transfer` | refuse a registered credit card (AC-26); manual purchases come in C4 | **change** |
| `value_objects/transaction_origin`, `export/labels` | `card_bill`, "Pagamento de fatura"; `card_refund`, "Reembolso no cartão" | **change** |
| `period_close_repository` (snapshot), `month_close_repository` | a card with bills compares the bill's total (D7) | **change** |

### Titles and installments

| Place | What it must do | |
|---|---|---|
| `title_repository::list` (`GET /titles`) | titles only | no change |
| `dashboard_queries::find_title_totals` ("A pagar em aberto", "Vencidos a pagar") | add the bills' open and overdue amounts, with the same `due_until` | **change** |
| `usecases/receiving_capacity` | **must never add bills**: its cash already subtracts the card's debt | no change here (the cash is D11); a test pins it |
| `category_repository` ("previsto"), `expense_report_repository::INSTALLMENTS` | a bill is not an installment of a title | no change |
| `title_repository` (payee filter), the reads that say a partner is in use, the partner's purge | the person to be paid back (D9) | **change** in C4 |
| `commission_repository`, `purchase_withholding_repository`, `fiscal_note_titles`, `ticket_links`, `installment_backfill`; `app/adapters/{finance_grain_debt_directory,finance_operation_directory}` | by the title's origin or document | no change |
| `usecases/title/purge` | an account with a live mark to pay back refuses with a clear message; undone marks go with the title | **change** in C4 |

### Accounts

| Place | What it must do | |
|---|---|---|
| `account_repository`, `usecases/account/{register,update,remove,purge}` | D2's name lock and name check, `account_has_card`; a credit card changes and leaves only by `/cards` | **change** |
| `queries::find_account_names`, `dashboard_catalog_options` | cards with bills leave the picker (D11); debit cards were never in it | **change** |
| `bank_statement_repository`, `value_objects/statement_mode`, `usecases/period_close/settings` | a card never has a statement | no change |
| `usecases/settlement/*`, `not_charged`, `commercial` on `Offset` | the new purposes `paid_by_other` and `intercompany_refund`; the old binary refuses them | **change** in C4, C5 |
| `sharing_repository` | offers a card with bills like any account | **change** in C5 |
| `app/adapters/finance_company_data` | purge and export above | with them |

### Other modules and the frontend

`dashboard` reads through `finance`'s queries and gains the measure of D11. `procurement`'s "Pago" and `farming`'s costs follow the title. In the frontend, `account-form.tsx`, `labels.ts` and the period close's types name the kind `card`, and these pages change:

| Page | What it must do |
|---|---|
| `accounts-page.tsx` | sums "Saldo total" by itself; follows D11 |
| `titles-page.tsx` | the list, the totals and the overdue warning read `GET /payables` on the payables tab |
| `receiving-capacity-page.tsx` | the two parts of D11 |
| `account-select.tsx`, `transaction-form.tsx` | a card with bills shows what it owes, not a balance, and asks the installments; the bank side of a payment never offers one |
| `category-report-page.tsx`, `lib/expense-report.ts` | negative values: they lower the total and have no bar |

### The assistant

- `find_payroll_record_ids` gains the ids of the card entries that pay or refund a payroll title, with the refund's transaction, and in C5, by the mark D10 stores, those of an inter-company payment of a payroll title and of its refund: for A, the transaction, the card entry, the receivable title and its settlements; for B, the payable title and its settlements. Those records follow the payroll rule when the mark is true or null, or when the title paid is a payroll one now, as a category may become or stop being payroll after the payment. The read filter and the refusal of writes then cover them by the rule they already apply to titles and settlements.
- **A bill with a payroll line** answers the assistant with `lines: null` and `lines_restricted: true`, and keeps only the bill's figures. This hides the line, not the arithmetic: the card's other entries stay in the transaction list, and the bill's total less those gives the payroll part.
- `finance_payable_list` follows every rule of `finance_title_list` in the filter of `backend/mcp`, totals included. The description of `finance_title_list` says that "what the company owes" is `finance_payable_list`.
- A bill's total includes payroll paid by card, inside the sum, so whoever adds up the other lines can work it out. **For the user to know.**

## D7. The period lock

- Purchase and reversal: the card's month of the purchase date, by the guard that exists.
- Debit: the bank account's month, unchanged.
- **Payment:** only the bank account's month of the payment date (AC-30). Its `In` on the card may fall in a month the card already closed. The guard lets through only two things, and still takes the month's key: the insertion of an `In` of origin `card_bill` on a card with bills of the same company; and a removal that changes only `deleted_at` and the row's `version`, on a row that is the card's side of a payment. The second is found by the payment's row, not by the origin, so a payment converted from a transfer (D12) follows the same rule. Every other change is checked as before.
- **The same exemption in Rust.** `usecases::period_lock` and `unit_of_work::lock_periods` keep taking the key of the card's side and skip only its probe. Without it, the use case would refuse before the trigger ran.
- **A bill's content (AC-31):** a second guard, on `card_installments` and on `card_entries.reversed_at`, refuses anything that enters, leaves or moves when the bill's month is closed on the card. It looks only at closes with source `bill`. A close by counted balance never compared a bill, and a card converted with a closed month and an unpaid bill needs that bill (D12). Taking the rest **out** of a closed bill passes, since its figure doesn't change.
- **The figure of a bill** is `total − credit_in`: what the bank prints, with the credit of the bill before. Payments and the rest taken out don't count in it. It may be negative.
- **Closing [Q-5]:** the owner types the printed total and it must equal that figure. `account_period_closes` stores `compared_source = 'bill'`, with the typed value in `compared_balance` and the system's in `system_balance`. When the month has no bill row, the closing creates it first (`ON CONFLICT DO NOTHING`) and uses the same function: the figure is zero less the credit of the bill before, so a card with a credit of 100,00 and no purchase closes with −100,00. The typed total may be negative. The dialog shows the credit apart. The card's balance isn't compared. Screens and the export label the pair by its source.
- **A closed bill's figure never changes afterwards.** Only one thing could still change it: undoing a payment of an earlier bill, or a rest taken from it, that shrinks the credit it passed on. That is refused with 422 `card_credit_in_closed_bill`, computed under the card's lock with the same function; a deferred trigger is the net behind it. A payment can't do it (D4). The way out is to reopen the month, as with any correction.
- **Reading before closing.** `GET /accounts/{id}/bill-to-close/{month}` writes nothing. It asks the permission of closing the month, and answers 404 for another company's account or an account with no bills. When the month has no bill row, it answers `total` 0, `credit_in` equal to the credit the card's last bill before that month passes on (0 without one), and `closes_on` by the terms of the month: the figure the closing itself will find.
- **AC-32b:** the closing read returns the entries dated from `closes_on` to the month's end that aren't in that bill, with their total and the due date of the bill they are in.
- The new writers join the catalog of `backend/crates/finance/docs/period-close.md`, each with its refusal test.

## D8. The rest of a bill, charges and refunds (C3)

- **The rest [Q-2].** One `carry` entry with N installments in the next N bills and one `card_carries` row out of the old one. The sums are equal, so the card's balance doesn't move and no transaction exists. Only a closed bill has a rest to take. Undone through `reversed_at`, all parts together, while no receiving bill has a payment. It requires `expected_open_amount`.
- **Charge.** An `Out` of origin `manual` on the card, with its expense category, plus a `charge` entry. Reports see an ordinary expense. The transaction's own routes refuse it (422 `transaction_on_card`).
- **`Idempotency-Key`** is required on charges and refunds, those of `POST /intercompany-payments/{id}/refunds` (D10) included, with the rules of ADR 0016. The hash covers the route, the card's or payment's id and the body: the same request answers the same entry; the same key with any other request, 422 `idempotency_key_reused`.
- **Amendment (C3): no `card_idempotency` table.** The keys of charges and refunds live in `finance.write_idempotency`, which arrived with the retries of the other registers. Its hash already covers the method, the route with its id, and the body, its keys are per company and caller, and its job removes them after 7 days. Without the header these two routes answer 400 `bad_request`.
- **Refund [Q-3].** An `In` of the new origin `card_refund`, with no category, plus a `credit` entry with a negative installment, plus one `expense_refunds` row. That row lowers the expense. It points at the settlement or the manual transaction refunded, and reads the category, the supplier and the planting from there, so a later correction of the category moves both. A credit with no purchase points at the chosen category.
- **Why not an `In` with a category:** the category report ignores direction and would raise the expense; and in AC-36b the company with the expense has no account in the operation.
- A category may be negative in a month (AC-24): reports, charts and the export must accept it.
- **What may be refunded:** a live `purchase` or `charge` entry of **this** card, in the active company; anything else is 404. The limit is the net amount that entered this card for it, read under the card's lock, so two cards can't refund the same purchase twice. An inter-company settlement is refunded only by D10's route.
- `origin_id` is looked up by the actor's company, and a trigger checks it again. A purchase with a live refund can't be reversed: 422 `card_purchase_has_refund`.

## D9. Receiving, and someone else's card (C4)

- **Receiving [Q-8].** A receivable settled on a debit card is D3. On a credit card it is a settlement with its `In` on the card, plus a `credit` entry. The income counts by the settlement, once; there is no `expense_refunds` row.
- **Label, not paid back [Q-4].** A no-bank settlement of the new purpose `paid_by_other` (ADR 0042), with `offset_card_labels`. The reports exclude no-bank settlements by naming three purposes, and this isn't one of them, so the expense counts once without a change. It asks for no comprovante and isn't in the sócio's "Pago em nome do sócio", since both read only `payment` and `intercompany`. `reason` holds a fixed text, never the label's name. The month follows the agreement date, as every offset. Its own reversal route.
- **The label's name** is a third person's: audited in `personal_fields`, and it can be renamed after the label is removed, so it can be anonymized.
- **Paid back [Q-4].** `title_reimbursements` says that what is open on an installment is now owed to a partner. **No settlement, no title and no transaction is written**, so nothing can count twice. The title keeps its store for the supplier report and the documents. The company's later payment is an ordinary settlement, and that is when the expense is "realizado". The mark is refused on an inter-company title and on an installment with nothing open, and is undone only while no payment was recorded after it. Marking and undoing change the title's `version`, as a settlement does, so marking and paying at once gives one of them 409. The partner is looked up by the actor's company; the audit has the person in `subject_ids` and any name in `personal_fields`.
- The register asks for `reimburse` explicitly, with no default, so neither the screen nor the assistant can decide it silently. The assistant's preview prints the choice ("A companhia vai devolver: sim" or "não") and the person.

## D10. The other company (C5)

- **Payment [Q-7].** ADR 0025's operation, unchanged, plus a `purchase` entry on A's `Out` of origin `intercompany`, with the installments. The titles between the companies keep one installment, due on the payment date. Salary may be paid with another company's account or card, as any account to pay. The payment stores, when it is recorded, whether the title it pays is a payroll one, and so does its refund: each side answers by the stored mark. M5 fills it on the payments that exist, from the title each one's settlement pays, reversed settlements included. A payment without the mark (its settlement already gone, or recorded by an older binary) follows the payroll rule. Its records on both sides follow the assistant's payroll rule (D6).
- **What the routes gain for a payment.** `POST /intercompany-payments` takes `installments`, only on a credit card. `GET /offered-accounts` says `credit_card` (true or false) and nothing else of the card, so B can choose the installments. A's bill line carries `intercompany { payment_id, company_name }`.
- **B's closed month (AC-36).** A payment with A's credit card, and its reversal by either side, is refused when B's month of the payment date is closed, with ADR 0045's text between companies. A payment with any other account still doesn't check it: that belongs to #129.
- **Refund (AC-36b).** One commit, one row in `intercompany_refunds`, two-sided like `intercompany_payments`: A's `In` and `credit` entry; B's `expense_refunds` row on its inter-company settlement; the reduction of both titles, a no-bank settlement of purpose `intercompany_refund` on each side, by the smaller open amount; and, for what is left, a pair of titles in the opposite direction, in the same system categories the reports leave out.
- **How the refund is stored.** A's `In` keeps the payment's own origin, `intercompany`, so it can't be changed or reversed by itself. `expense_reduction_id` and `account_reduction_id` are the offsets' ids; `titles.origin_id` of the opposite pair is the refund's, because a payment may have more than one. The commit takes the payment's row `FOR UPDATE` where a reversal takes it, and only then sums its live refunds; a reversal looks for a live refund under the same lock. Only a payment with a credit card takes one. When the payment's mark is payroll or isn't known, no description is copied. `GET /intercompany-payments` answers the live `refunds` of each payment; A's transaction and bill line carry `intercompany.refund_id`, the live refund's, and every inter-company title carries `intercompany_payment_id`, so nothing is matched by date and amount.
- **A's bill with B's payroll.** A line that B paid, or was refunded, of a payroll title follows A's payroll rule as any other: its description is hidden without `payroll:read`, the assistant doesn't get the bill's lines, and the document of that bill's payment is restricted. `20261226100800` replaces `restricted_documents` with one more branch for it, by the payment's mark (true or absent) or the title paid being a payroll one now. **Proposed with the rest of that rule (D5); the user confirms it.**
- **Checked against ADR 0025.** It moves no bank account and uses D2.2's checks for each side: B with the live common owner, an owner of A without it. Three of its points change: `intercompany_title_has_settlements` doesn't count a refund's own reduction, but the payment can't be reversed while a refund stands; the purge of either side nulls its side here too; the readers of an inter-company title's other company also know the two new origins.
- **Who refunds.**

| | While the offer is live | After it was withdrawn or the link removed |
|---|---|---|
| B | record: `settlement:create` and `shared_account:use`; undo: `settlement:delete` and `shared_account:use`; the companies share an owner | only an **owner** of B, and the companies still share an owner |
| A | only an owner of A | only an owner of A |

- **What B may learn.** With a card with bills, every refusal caused by A (closed month, paid bill, date before `controlled_from`) has one code, `card_unavailable_in_other_company`, and one text for the payment, one for its reversal and one for the refund. It carries no `month`, `scope` or `account_id`, and runs last, after everything that depends on B. B never receives "Entra na fatura…", "Esta fatura já foi paga…" or the limit's warning. What remains: a refused reversal tells B that the bill has a payment (AC-36). A learns of B only its name and the account's description, as in ADR 0025.
- **`Idempotency-Key`** is required on the refund (D8): a repeated request records it once.
- A trigger checks that a refund's two companies are its payment's. A company's purge clears its side, and only the last side to go deletes the row. The locks follow D4.

## D11. The debt counts once [Q-6]

| Figure | A card with bills | A card account not converted |
|---|---|---|
| "Saldo total" of Contas e caixa, "Saldo das contas" | **out** | in, as today |
| "Total devido nos cartões" (new) | in | out |
| "A pagar em aberto", `GET /payables` | its bills | nothing |
| receiving capacity's `cash` | what it owes, never below zero | its balance, as today |

- `ACCOUNT_BALANCE_TOTAL` without an account leaves out accounts with a `credit_cards` row. With an account named that is a card with bills, `finance.account_balance` answers the state `unavailable` with the reason `card_has_bills`, never a number: a saved formula such as "Saldo(Banco) + Saldo(Cartão) − A pagar em aberto" would count the debt twice. The whole formula is then unavailable, with the text "Este cartão agora tem faturas. Use Total devido nos cartões.". The picker stops offering these cards.
- New query `find_cards_owed_total` and measure `finance.cards_owed`, unit R$, `account:read`. It amends ADR 0030's catalog. "A pagar em aberto" already contains it; the catalog's description says so.
- "Total devido nos cartões" is the sum, card by card, of what each one owes, never below zero. One card's credit doesn't reduce another's debt. The credit shows on its own card.
- **Receiving capacity.** Today it sums every balance, so a credit left on a card would raise it. Per card with bills it now takes `LEAST(balance, 0)`. Two places compute it and both change: `RECEIVING_CAPACITY_TOTALS` (`dashboard_queries.rs`) and `usecases/receiving_capacity.rs`. A test compares them on the same data. It never reads bills.
- **Its two parts always add up to the line:** `cash = cash_in_accounts − cash_on_cards`. `cash_on_cards` is what every card owes, converted or not. `cash_in_accounts` is the rest: bank and cash balances, plus the positive balance of a card account not converted, which counts as today. `cash` keeps its name. The two parts come only to who also has `account:read`; the others get `cash` alone, as today, and both parts null.

```sql
WITH balances AS (
  SELECT a.kind, c.card_id IS NOT NULL AS has_bills,
         a.opening_balance + COALESCE((
           SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
           FROM finance.transactions t
           WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0) AS balance
  FROM finance.accounts a
  LEFT JOIN finance.credit_cards c ON c.account_id = a.id
  WHERE a.company_id = $1 AND a.deleted_at IS NULL
)
SELECT COALESCE(SUM(CASE WHEN kind <> 'card' THEN balance
                         WHEN has_bills THEN 0
                         ELSE GREATEST(balance, 0) END), 0)::bigint AS cash_in_accounts,
       COALESCE(SUM(CASE WHEN kind = 'card' THEN GREATEST(-balance, 0) ELSE 0 END), 0)::bigint
         AS cash_on_cards
FROM balances
```

  | Bank | Card with bills | Other card | In accounts | On cards | `cash` |
  |---|---|---|---|---|---|
  | 10.000,00 | credit of 100,00 | none | 10.000,00 | 0,00 | **10.000,00** |
  | 10.000,00 | owes 1.200,00 | with bills, credit of 100,00 | 10.000,00 | 1.200,00 | **8.800,00** |
  | 10.000,00 | owes 500,00 | not converted, owes 1.200,00 | 10.000,00 | 1.700,00 | **8.300,00** |
  | 10.000,00 | none | not converted, balance of 100,00 | 10.100,00 | 0,00 | **10.100,00** |

- A formula that limits "A pagar em aberto" by due date subtracts only the bills due until then. That is the meaning of the filter, and the conversion's preview says it.
- A credit only moves forward (D4). When an earlier bill is still open and a later one is in credit, "A pagar em aberto" shows the whole open bill, and "Total devido" of that card is smaller by the credit.
- Run on the DDL with R$ 10.000,00 in the bank and R$ 1.200,00 on the card: not converted, balance 8.800,00 and no bill; converted, balance 10.000,00 and bills 1.200,00. "Caixa projetado" is 8.800,00 in both.

## D12. Today's cards (C6)

- The preview is a read-only query, with no table and no write. Its input (kind, bank account, days, starting debt by bill) stays in the request.
- Applying is one commit per card: `cards`, `credit_cards`, terms, bills, `opening` entries for what was owed before `controlled_from`, and one entry of 1 installment for each later purchase. `controlled_from` is the first day after the last month closed on the card, so no closed month is touched. When no month was ever closed, it is the account's opening date: every transaction of the account becomes an entry or a payment, and only the opening balance is starting debt.
- A `transfer` into the card from a **bank or cash** account, from `controlled_from` on, becomes a bill's payment: `card_bill_payments` points at the two existing transactions, whose origin stays `transfer`. The transfer's own routes then refuse them, as they refuse a payment's.
- **What is never guessed (AC-37).** Manual income, a transfer out of the card and a transfer from another card stay "a decidir". A card with any of them dated from `controlled_from` on is not converted.
- **Opening entries in a bill already closed.** The usual case: the card closed 11/2026 by counted balance, and the bill that closed on 25/11 is still unpaid. Its `opening` entry goes to the bill of 11/2026, which D7's guard allows, since that close never compared a bill.
- **One transfer against several bills.** A payment has one bill and one pair of transactions, so the transfer goes whole to the oldest bill that owes. The conversion skips the overpaid rule; what passes becomes credit for the next bills, and the preview shows it.
- **Not convertible while any credit is left after the last bill,** even when the card owes: with 1.000,00 open in one bill and a credit of 100,00 in the next, the balance is 900,00 and "A pagar em aberto" would rise by 1.000,00. The preview says it and stops there.
- **Locks.** The `credit_cards` row doesn't exist yet, so the order is: period keys, the card's transactions and the other half of each transfer, all by id, the account `FOR UPDATE`, then everything is read again. Any figure different from the approved preview: 409 `preview_changed`. The other writers ask again after their account's `FOR SHARE` (D4), so none slips an entry in between.
- The commit checks this card's own figures, not the company's: AC-40, and that what leaves the balance equals what enters the bills. A payment on another account at that moment doesn't disturb it.
- **The preview also shows** the date each card starts from, how many bills it makes and how many entries, and says that closing old months first moves the start forward. It shows how many saved dashboard cards name this account and will stop showing a number, without their titles or owners. It doesn't block the conversion.
- The deferred checks run once per payment. C6 measures, before its merge, a card with 12,000 purchases and 120 transfers converted together, starting from empty card tables.
- Preview and conversion need an owner's own session: never an integration key, never the assistant.
- **What may be built before the user's word.** The user said on 2026-12-24 that converting today's card accounts waits for the preview and for their "pode aplicar". So the read-only preview may be built and run. Nothing that converts an account, in whole or in part, is built or run before that word: no route, no usecase, no migration, not even an unused one.
- **The preview's route.** `POST /card-accounts/preview`, in the fragment, in a router of its own. Its usecase receives only the reader, which runs in one `REPEATABLE READ, READ ONLY` transaction, and the port that counts the saved dashboard cards of current members. An account with no answer comes with its figures alone.
- **Someone else's card. Open for the user.** When the owner says that an account is someone else's card, the preview shows only the account's figures (balance, how many entries, period, saved dashboard cards), without reading what each entry would become, and says that nothing is converted for it. What to do with such an account is not decided.
- **Two accounts that may be the same card. For the user, on the preview.** Two card accounts can stand for the same physical card, by their names or by the same brand and last 4 digits typed. Converted apart, they would be two cards, each with its own bills. The preview doesn't look for them: the owner checks it before any "pode aplicar". What to do with them is not decided.
- **The later conversion reuses the preview's plan.** It gets the bills and the bill of each payment from `ConversionPlan::new`, the same function the preview uses. It never replays the account's movements one by one in date order: a transfer dated before a purchase would meet other bills and give other figures.
- **"The approved preview" is a fingerprint.** The preview the user approved is compared with the data of the moment of applying by a fingerprint of the movements read (each one's id, date, direction, amount and reading), with the balance, the start and the answers. If it differs, 409 `preview_changed`, even when the totals are equal. Text only: today's preview answers no fingerprint.
- **Money a receivable brought** to a card account is also "a decidir". AC-37 doesn't name it, and it is never guessed.

## Routes

The fragment has C1, C2, C3 and the reads of D11. The routes of C4 and C5 below are fixed here; their bodies join the fragment before each slice starts. Of C6, the fragment has the preview only.

| Route | Slice | Permission |
|---|---|---|
| `GET /cards`, `GET /cards/{id}` | C1 | `account:read` |
| `POST /cards` | C1 | `account:create` |
| `PATCH /cards/{id}` | C1 | `account:update` |
| `DELETE /cards/{id}` | C1 | `account:delete` |
| `POST`, `PATCH /settlements` with `card_id` | C1 | as today |
| `GET /payables` | C2 | `title:read` |
| `GET /cards/{id}/bills`, `GET /card-bills/{id}` | C2 | `title:read` |
| `GET /cards/{id}/purchase-bills` | C2 | `settlement:create` |
| `GET /accounts/{id}/bill-to-close/{month}` | C2 | as closing the month |
| `POST /card-bills/{id}/payments` | C2 | `settlement:create` |
| `DELETE /card-bill-payments/{id}` | C2 | `settlement:delete` |
| `POST /cards/{id}/charges`, `POST /cards/{id}/refunds` | C3 | `transaction:create` |
| `POST /card-entries/{id}/move` | C3 | `settlement:update` |
| `DELETE /card-entries/{id}` (charge, refund, rest) | C3 | `transaction:delete`; for the rest, `settlement:update` |
| `POST /card-bills/{id}/carry` with `parts` | C3 | `settlement:update` |
| `GET`, `POST`, `PATCH`, `DELETE /card-labels` | C4 | as `/cards` |
| `POST /titles/{id}/paid-by-other` with `reimburse` | C4 | `settlement:create` |
| `DELETE /titles/{id}/paid-by-other/{number}` | C4 | `settlement:delete` |
| `POST /intercompany-payments/{id}/refunds`, `DELETE /intercompany-refunds/{id}` | C5 | D10's table |
| `POST /card-accounts/preview` | C6 | an owner's session |
| conversion of a card account | C6, not built before the user's word | an owner's session |

| Assistant's class | Operations |
|---|---|
| `read` | cards, bills, payables, labels |
| as `finance_account_register`, `_update`, `_remove` | cards and labels |
| `write_s` | paying and undoing a bill, charges, refunds, moves, the rest of a bill, `paid-by-other` and its undoing |
| `closed` | the bill to close (`finance_card_bill_to_close`); inter-company refund and its undoing; preview and conversion (C6) |

Another company's card, bill, payment, entry, label, partner, account or category is always 404. With `title:read` alone, a member sees a bill's charges and the purchases without an account to pay. **For the user to know.** Balances and limits stay behind `account:read`, the two parts of the receiving capacity included (D11).

## Tests that must exist

- AC-40's equality after random sequences of purchase, payment and reversal, with two connections at once.
- Each report's total before and after paying a bill: equal, except for typed interest.
- The receiving capacity with an open bill: the debt is subtracted once.
- `GET /titles`' totals plus the bills equal `GET /payables`' totals.
- A payment moved to another account by the old route shows no card.
- D11's rows of figures (AC-41), in both computations: one card owing and one in credit, and one not converted.
- The R$ 90,00 example of AC-28b: one open account, one expense, at each of its three moments.
- A refund larger than what is open between the companies, and its reversal.
- A payment recorded while the card's month is closed passes; a purchase, a move and the undoing of a carry into that month are refused.

- **Locks,** two connections: a late purchase against the closing of the bill's month; the closing of a month against the undoing of an earlier bill's payment; an inter-company payment on a card against the purge of either company; an employee payment "já pago" on a card against a payment of the same title.
- The 39 cases of the guards run for this revision, as database tests, with every removal and change going through the repository and not through plain SQL: a transaction before `controlled_from`, a purchase moved off the card, an installment added later, a transfer used as a payment, no entry, moved account, wrong sum, payment without its row, changed amount, closed month in every direction, credit of a closed bill, append-only, purge.
- The bill to close: the read and the closing find the same figure, with and without the month's bill row, and the read writes nothing.
- An entry dated before the start: its category and planting may be corrected with the month open; its value, date or card may not.
- **Measured in C2:** the plan of `check_card_transaction`'s search by `card_transaction_id` or `bank_transaction_id` with 100 thousand payments, custom and generic, since it runs at the commit of every transaction.
- Two identical payments of a part: one 201, one 409. The same `Idempotency-Key` twice: one entry.
- The figure at closing: a bill of 500,00 after a credit of 100,00 closes with 400,00; undoing the payment behind that credit is refused.
- A full card number in each name field, by the API and by the assistant: refused, in no log, audit or stored preview.
- Another company's `card_id`, `account_id`, `interest_category_id`, `label_id`, `partner_id` and settlement: 404 each.
- A refund of a purchase made on another card: 404. Refunds in two connections up to the limit.
- An assistant that may not see payroll: no payroll line, id or amount, on `/payables` and on a bill; a write on such an entry refused.
- The offer withdrawn: B's member can't refund, B's owner can.
- The export with every new purpose; the supplier block with a negative supplier adds up to its total.
- A dashboard formula naming a converted card is unavailable, not a number.

## Consequences

- C1 is small, but its migration makes it só para a frente: an older `api` doesn't start on the new database (M1). C2 to C5 are built one by one and offered at once. They only go forward too, and from the first credit card on the older code couldn't read the data either.
- `GET /titles` and `GET /payables` give different totals when there are bills. The screen and the dashboard use the second meaning.
- "Saldo das contas" rises on the day a card is converted. It is the same money in another place, and the preview shows it first.
- Three figures about cash exist (accounts, cards, receiving capacity). Their labels carry the difference.
