# ADR 0053: Credit and debit cards, with bills (#146)

**Status:** **proposed, Revision 1 (2026-12-24)**, with the user's answers to Q-1..Q-8 of that day. Not built. Code starts only after the DBA's review and the security review. Converting today's card accounts also waits for the preview and the user's own "pode aplicar" for it.
**Spec:** `docs/product/features/credit-and-debit-cards.md` (AC-1..AC-43, Answers). **Contract fragment:** `docs/adr/0053-credit-and-debit-cards.openapi.yaml`.
**Builds on:** ADR 0022 (correction in place, lock order C4), ADR 0025 (card account kind, inter-company payment), ADR 0045 (period lock and close).
**Database:** the DDL, the guards and the bills' query below were run on PostgreSQL 16, on an empty database with the 59 finance migrations of `main` e8d151a7, with a few fictitious rows. No Rust was written and no plan was measured on real volumes.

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
- **Name unique among accounts and cards (AC-1).** Two partial unique indexes can't see each other. Registering or renaming an account or a card takes `pg_advisory_xact_lock(hashtextextended('finance-account-name:' || company_id, 0))`, then checks both tables. 409 `account_name_in_use`. An older binary doesn't take the lock; the risk is two equal names, no money.
- **Never stored (AC-3).** Value objects in the entity layer: `LastDigits` (exactly 4 digits) and `CardName`, which refuses 13 to 19 digits in a row (spaces and dashes ignored) that pass the check digit. Errors carry `field` and the fixed message, never the value. The body has `deny_unknown_fields`, so a `number`, `cvv` or `expiry` field gets 400; that error must not echo the value either.
- **Bank account:** kind `bank`, of the company, not removed; otherwise 404 or 422 `invalid`. The write locks it `FOR SHARE`. Removing an account takes it `FOR UPDATE`, then refuses with 422 `account_has_card` while a card not removed points to it.
- **Removed with a soft delete.** `POST /accounts/{id}/purge` answers the same `account_has_card` while any card row, removed or not, points to the account.
- Existing `card` accounts have no `cards` row. That absence is what "not converted" means; they keep every behaviour of today.
- From C2, `POST /accounts` refuses `kind: card` (422 `invalid`), so no new card is born without bills. Reading and changing the existing ones is unchanged.

## D3. C1: paying with a debit card

A debit payment **is** a payment from the bank account, plus a mark.

- `POST /settlements` gains an optional `card_id`. `account_id` stays required and must be the card's current bank account, otherwise 409 `card_account_changed`: the dialog may have been open while the card changed.
- `finance.transaction_cards` marks the **transaction**, not the settlement. The same mark then serves a manual lançamento (C4) and shows on the statement line.
- **Correction in place** stays (AC-7). `PATCH /settlements/{id}` gains `card_id` (absent keeps, `null` clears). Changing `account_id` without `card_id` clears the mark.
- The mark stores the `account_id` it was made for. A reader shows it only while the transaction is still on that account, so an older binary that moves a payment can't leave a wrong card on it.
- A card whose bank account changes later keeps its old marks: they are about the old account and stay true (AC-5).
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

- A bill row is created when something first enters it (`INSERT … ON CONFLICT (card_id, month) DO NOTHING`). Its dates come from the terms of its month, days clamped to the month's end. New terms start after the current bill and re-date only the later rows, in the same commit.
- `credit_card_terms` is never edited for a month already current or past.
- **The bill of a date** [Q-1]: the first one with `date < closes_on`. One function, used by every writer.
- The starting debt is `opening` entries. For a new card, `controlled_from` is the account's `opening_on` and `opening_balance` is minus their sum, written together. For a converted card, their sum is minus the balance at the end of the day before `controlled_from`.
- `shift` (−1, 0, 1) is how far the user moved an entry from the rule's bill (AC-21).
- The state (Aberta, Fechada, …) is computed when read. So is the credit that passes to the next bill (AC-25): no job, no stored figure.

### The amounts

One query gives every bill's total, paid, taken to other bills, credit in and out, and open amount. The credit left after month *k* is the highest running debt so far, or zero, less the running debt at *k*.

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

Checked with bills of 400,00, −100,00, 40,00 and 200,00 (open 400,00, 0, 0 and 140,00), and with 400,00 taken in 3 parts (the bill owes 0, keeps its total, and the next ones gain 133,34, 133,33 and 133,33). It reads all the company's bills, about 12 a year per card.

The credit passes on as soon as it exists, not only at closing. A later purchase shrinks it by itself.

### The list

**Decision: a bill is not a title.** Contas a pagar reads a new route, `GET /payables`, whose SQL unites the filtered titles and the bills, ordered and paginated together, with one total. `GET /titles` doesn't change.

- **It fails safe.** The {n} places below that read titles don't see a bill unless someone adds it. Forgetting one shows a total without the bill, which is visible. With a title per bill, forgetting one would silently count an expense twice.
- A bill's amount changes with each purchase; a title's doesn't, and its version and its documents depend on that.
- An old tab or the assistant on the previous version keeps working on `GET /titles`.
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

### Undoing and append-only

An entry, an installment, a carry, a refund and a payment are never edited: `amount`, `number`, dates and links are immutable, and `reversed_at` is set once. A trigger enforces it, with `DELETE` allowed only in the company's purge, in the pattern of `transactions_period_guard`. `bill_id` and `shift` may change (a move).

`PATCH /settlements/{id}` on a credit card with bills answers 422 `settlement_on_card`. `DELETE` is the reversal; with a payment on any of its bills, 422 `card_bill_has_payment`.

### Concurrency

Every write to a credit card locks its `credit_cards` row `FOR UPDATE`, right after the period keys (ADR 0045, step −1) and before the title of ADR 0022 C4. Two people paying, moving or reversing the same card run one after the other, and the second one rechecks. A debit payment takes its `cards` row `FOR SHARE` at the same step. **For the DBA:** confirm this step against every writer that also takes titles or accounts.

## D5. Migrations

All additive: new tables, one new nullable column, wider `CHECK`s. The numbers are chosen when each is built. Every widened `CHECK` is added `NOT VALID` and validated by the next migration, in its own transaction.

**M1, with C1.** An older binary ignores both tables, so C1 can be rolled back.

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
DROP TABLE finance.cards;
```

**M2, with C2.** The `CHECK` of `cards.kind` is widened on a table that M1 created.

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.cards DROP CONSTRAINT cards_kind_check;
ALTER TABLE finance.cards
  ADD CONSTRAINT cards_kind_check CHECK (kind IN ('debit', 'credit'));

CREATE TABLE finance.credit_cards (
  card_id         UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  account_id      UUID NOT NULL,
  controlled_from DATE NOT NULL,
  limit_amount    BIGINT,
  CONSTRAINT credit_cards_account_key UNIQUE (account_id),
  CONSTRAINT credit_cards_limit_check CHECK (limit_amount > 0),
  CONSTRAINT credit_cards_card_fkey FOREIGN KEY (card_id, company_id)
    REFERENCES finance.cards (id, company_id),
  CONSTRAINT credit_cards_account_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id)
);
CREATE INDEX credit_cards_company_idx ON finance.credit_cards (company_id);

CREATE TABLE finance.credit_card_terms (
  card_id     UUID NOT NULL REFERENCES finance.credit_cards (card_id),
  company_id  UUID NOT NULL,
  from_month  DATE NOT NULL,
  closing_day SMALLINT NOT NULL,
  due_day     SMALLINT NOT NULL,
  PRIMARY KEY (card_id, from_month),
  CONSTRAINT credit_card_terms_month_check CHECK (EXTRACT(DAY FROM from_month) = 1),
  CONSTRAINT credit_card_terms_days_check
    CHECK (closing_day BETWEEN 1 AND 31 AND due_day BETWEEN 1 AND 31)
);

CREATE TABLE finance.card_bills (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  card_id    UUID NOT NULL REFERENCES finance.credit_cards (card_id),
  month      DATE NOT NULL,
  closes_on  DATE NOT NULL,
  due_on     DATE NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT card_bills_id_company_key UNIQUE (id, company_id),
  CONSTRAINT card_bills_card_month_key UNIQUE (card_id, month),
  CONSTRAINT card_bills_dates_check
    CHECK (date_trunc('month', closes_on)::date = month AND due_on >= closes_on)
);
CREATE INDEX card_bills_company_due_idx ON finance.card_bills (company_id, due_on);

CREATE TABLE finance.card_entries (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  card_id        UUID NOT NULL REFERENCES finance.credit_cards (card_id),
  kind           TEXT NOT NULL,
  transaction_id UUID REFERENCES finance.transactions (id),
  shift          SMALLINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL,
  reversed_at    TIMESTAMPTZ,
  CONSTRAINT card_entries_id_company_key UNIQUE (id, company_id),
  CONSTRAINT card_entries_transaction_key UNIQUE (transaction_id),
  CONSTRAINT card_entries_kind_check CHECK (kind IN ('opening', 'purchase')),
  CONSTRAINT card_entries_origin_check CHECK ((kind = 'opening') = (transaction_id IS NULL)),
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

M2 also creates the two guards of D7 and replaces `transactions_period_guard`:

```sql
CREATE FUNCTION finance.card_installments_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_bill uuid;
  v_company uuid;
  v_account uuid;
  v_month date;
BEGIN
  FOREACH v_bill IN ARRAY CASE TG_OP
    WHEN 'INSERT' THEN ARRAY[NEW.bill_id]
    WHEN 'DELETE' THEN ARRAY[OLD.bill_id]
    ELSE ARRAY[OLD.bill_id, NEW.bill_id] END
  LOOP
    SELECT b.company_id, c.account_id, b.month INTO v_company, v_account, v_month
    FROM finance.card_bills b JOIN finance.credit_cards c ON c.card_id = b.card_id
    WHERE b.id = v_bill;
    IF TG_OP = 'DELETE' AND current_setting('finance.purging_company', true)
         = v_company::text || ':' || txid_current()::text THEN
      CONTINUE;
    END IF;
    PERFORM finance.check_transaction_period(v_company, v_account, v_month);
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
    PERFORM finance.check_transaction_period(NEW.company_id, v_account, v_month);
  END LOOP;
  RETURN NEW;
END
$$;

CREATE TRIGGER card_entries_period_guard
  BEFORE UPDATE OF reversed_at ON finance.card_entries
  FOR EACH ROW EXECUTE FUNCTION finance.card_entries_period_guard();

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
  IF (TG_OP = 'INSERT' OR OLD.origin = 'card_bill')
     AND (TG_OP = 'DELETE' OR NEW.origin = 'card_bill')
     AND (TG_OP <> 'UPDATE' OR OLD.account_id = NEW.account_id)
     AND EXISTS (SELECT 1 FROM finance.credit_cards c
                 WHERE c.account_id = CASE WHEN TG_OP = 'DELETE' THEN OLD.account_id
                                           ELSE NEW.account_id END) THEN
    RETURN CASE WHEN TG_OP = 'DELETE' THEN OLD ELSE NEW END;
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
```

The immutability triggers go in M2 too; their text is written with the slice and reviewed with it.

**M3, with C3** (D8):

```sql
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.card_entries
  DROP CONSTRAINT card_entries_kind_check,
  DROP CONSTRAINT card_entries_origin_check,
  ADD CONSTRAINT card_entries_kind_check
    CHECK (kind IN ('opening', 'purchase', 'charge', 'credit', 'carry')) NOT VALID,
  ADD CONSTRAINT card_entries_origin_check
    CHECK ((kind IN ('opening', 'carry')) = (transaction_id IS NULL)) NOT VALID;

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
```

**M4, with C4** (D9):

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

**M5, with C5** (D10). `titles_origin_check` and `titles_partner_check` also gain `intercompany_refund_receivable` and `intercompany_refund_payable`, and `offsets_purpose_check` gains `intercompany_refund`, with the same guards by content as `20261111190000`:

```sql
SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.intercompany_refunds (
  id                         UUID PRIMARY KEY,
  payment_id                 UUID NOT NULL REFERENCES finance.intercompany_payments (id),
  amount                     BIGINT NOT NULL,
  reduced_amount             BIGINT NOT NULL,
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
```

**Forward-fix only from the first credit card on.** The previous binary refuses an unknown `cards.kind` and an unknown transaction `origin`: an extract with a paid bill would fail to load. A down after that point refuses to run.

**For the DBA:** `transaction_id` references only `transactions (id)`, since a composite key needs a new unique index on a growing table. The company is then guaranteed by the repository and a test. Is that enough, or is the index worth it? The same question for `offsets_id_company_key` in M4, which builds an index on an existing, small table.

## D6. Every reader and writer

From a search of the production code of `main` e8d151a7, tests left out. "Purchase" is a payment with a credit card, "payment" the payment of a bill. A debit payment behaves as its bank account's in every row; only its label is new. **Change** marks what must be touched, in C1 or C2 unless a slice is named.

### Settlements

| Place (`finance`, `infra/database/` unless said) | What it must do | |
|---|---|---|
| `category_repository::report` | purchase counts by its settlement, on its date; payment has no settlement; "realizado" subtracts refunds | **change** in C3: refunds |
| `expense_report_repository` (settlements, transactions, installments) | the same; the payment's interest counts as `manual`; the refund lowers the same supplier | **change** in C3: refunds |
| `title_repository`, `settlement_repository` | the account is Paga or Parcial as today; label "No cartão {nome}" | **change:** label |
| `usecases/settlement/{register,update,remove}` | card, installments, refusals of D4 | **change** |
| `usecases/commercial::settle_paid` (input purchase, employee payment "já pago") | on a credit card it must create the entry, or the bill misses it | **change** in C4; until then it refuses a registered credit card |
| `document_repository`, views `document_counting_links`, `payment_proof_balances`, `titles_missing_receipt`, `titles_receipt_mismatch` | a purchase is kind `payment` and asks for a comprovante as today | no change |
| the same, for the payment of a bill | `document_links.target` accepts only `title` and `settlement` | **change:** a third target, `card_bill_payment`; the bill shows its own "Sem comprovante" |
| views `titles_missing_invoice`, `payroll_titles` | by title, not by account | no change |
| views `document_visible_links`, `restricted_documents`, `document_retention` | must read a link to a bill payment too: a document linked only there can't vanish or lose its retention | **change:** `CREATE OR REPLACE` with the third target |
| `queries::find_salary_payments_since`, `find_payroll_record_ids`, `payroll_queries`, `monthly_withholding_repository`, `competence` | by title and settlement; any account | no change |
| `shareholder_repository` ("Pago em nome do sócio") | a purchase makes the account paid, on the purchase date | no change |
| `intercompany_repository`, `usecases/intercompany/register` | an offered credit card would get an `Out` with no bill | **change** in C5; until then a registered credit card can't be offered |
| `bank_statement_repository::system_side` | the bank side of a payment appears, named by its bill | **change:** origin and label |
| `unit_of_work` | writes and locks of D3 and D4 | **change** |
| `export/mod` | `baixas.csv` gains the card; new files for cards, bills, entries and payments (AC-43) | **change** |
| `company_data_repository` | delete order: payments, installments, entries, bills, terms and credit cards before `transactions`; `cards` before `accounts`; from C3 to C5 also `card_carries`, `expense_refunds`, `offset_card_labels` before `offsets`, `card_labels`, `title_reimbursements` before `titles`, and this side of `intercompany_refunds` before `intercompany_payments`; the count gains the new tables | **change** |

### Transactions

| Place | What it must do | |
|---|---|---|
| `account_repository`, `dashboard_queries` (`ACCOUNT_BALANCE_TOTAL`, `RECEIVING_CAPACITY_TOTALS`), `usecases/receiving_capacity` | each account's own balance doesn't change; which totals count a card is D11 | **change:** the total only |
| `queries::find_category_expenses` (drying cost), `find_planting_expenses` | read titles by due date, plus `manual`; subtract refunds by their date | **change** in C3: refunds |
| `app/adapters/finance_cost_directory` | passes the query above on | no change |
| `transaction_repository`, `usecases/transaction/{update,remove}` | the new origin; the interest's refusal | **change** |
| `usecases/transaction/register`, `usecases/account/transfer` | refuse a registered credit card (AC-26); manual purchases come in C4 | **change** |
| `value_objects/transaction_origin`, `export/labels` | `card_bill`, "Pagamento de fatura" | **change** |
| `period_close_repository` (snapshot), `month_close_repository` | a card with bills compares the bill's total (D7) | **change** |

### Titles and installments

| Place | What it must do | |
|---|---|---|
| `title_repository::list` (`GET /titles`) | titles only | no change |
| `dashboard_queries::find_title_totals` ("A pagar em aberto", "Vencidos a pagar") | add the bills' open and overdue amounts, with the same `due_until` | **change** |
| `usecases/receiving_capacity` | **must never add bills**: "Caixa" already subtracts the card's debt | no change; a test pins it |
| `category_repository` ("previsto"), `expense_report_repository::INSTALLMENTS` | a bill is not an installment of a title | no change |
| `title_repository` (payee filter), the reads that say a partner is in use, the partner's purge | the person to be paid back (D9) | **change** in C4 |
| `commission_repository`, `purchase_withholding_repository`, `fiscal_note_titles`, `ticket_links`, `installment_backfill`; `app/adapters/{finance_grain_debt_directory,finance_operation_directory}` | by the title's origin or document | no change |
| `app/router` (assistant's employee filter) | a purchase that pays a payroll account must hide it in the bill's lines too | **change:** the line keeps its amount, so the total still matches, with no description and no ids |

### Accounts

| Place | What it must do | |
|---|---|---|
| `account_repository`, `usecases/account/{register,update,remove,purge}` | D2's name lock, `account_has_card`; a credit card changes and leaves only by `/cards` | **change** |
| `queries::find_account_names`, `dashboard_catalog_options` | cards with bills leave the picker (D11); debit cards were never in it | **change** |
| `bank_statement_repository`, `value_objects/statement_mode`, `usecases/period_close/settings` | a card never has a statement | no change |
| `usecases/settlement/*`, `not_charged`, `commercial` on `Offset` | the new purposes `paid_by_other` and `intercompany_refund`; the old binary refuses them | **change** in C4, C5 |
| `sharing_repository` | no offer of a registered credit card before C5 | **change** |
| `app/adapters/finance_company_data` | purge and export above | with them |

### Other modules and the frontend

`dashboard` reads through `finance`'s queries and gains the measure of D11. `procurement`'s "Pago" and `farming`'s costs follow the title. In the frontend, `account-form.tsx`, `labels.ts` and the period close's types name the kind `card`; `accounts-page.tsx` sums "Saldo total" by itself and must follow D11.

## D7. The period lock

- Purchase and reversal: the card's month of the purchase date, by the guard that exists.
- Debit: the bank account's month, unchanged.
- **Payment:** only the bank account's month of the payment date (AC-30). Its `In` on the card may fall in a month the card already closed, and changes no bill's total. So `transactions_period_guard` lets a row of origin `card_bill` pass on an account with a `credit_cards` row, and on no other.
- **A bill's content (AC-31):** a second guard, on `card_installments` and on `card_entries.reversed_at`, refuses anything that enters, leaves or moves when the bill's month is closed on the card. Taking the rest **out** of a closed bill passes, since its total doesn't change; the bills that receive it must be open.
- **Closing [Q-5]:** the owner types the printed total. `account_period_closes` stores `compared_source = 'bill'`, with `compared_balance` the typed total and `system_balance` the system's total of the bill whose `month` is the closed one (zero without a bill). They must be equal. The card's balance isn't compared. Screens and the export label the pair by its source.
- **AC-32b:** the closing read returns the entries dated from `closes_on` to the month's end that aren't in that bill, with their total and the due date of the bill they are in.
- The new writers join the catalog of `backend/crates/finance/docs/period-close.md`, each with its refusal test.

## D8. The rest of a bill, charges and refunds (C3)

- **The rest [Q-2].** One `carry` entry with N installments in the next N bills and one `card_carries` row out of the old one. The sums are equal, so the card's balance doesn't move and no transaction exists. Only a closed bill has a rest to take. Undone through `reversed_at`, all parts together, while no receiving bill has a payment.
- **Charge.** An `Out` of origin `manual` on the card, with its expense category, plus a `charge` entry. Reports see an ordinary expense. The transaction's own routes refuse it (422 `transaction_on_card`).
- **Refund [Q-3].** An `In` of the new origin `card_refund`, with no category, plus a `credit` entry with a negative installment, plus one `expense_refunds` row. That row lowers the expense. It points at the settlement or the manual transaction refunded, and reads the category, the supplier and the planting from there, so a later correction of the category moves both. A credit with no purchase points at the chosen category.
- **Why not an `In` with a category:** the category report ignores direction and would raise the expense; and in AC-36b the company with the expense has no account in the operation.
- A category may be negative in a month (AC-24): reports, charts and the export must accept it.
- Refunds of one origin never pass its amount, checked under the card's lock. A purchase with a live refund can't be reversed: 422 `card_purchase_has_refund`.

## D9. Receiving, and someone else's card (C4)

- **Receiving [Q-8].** A receivable settled on a debit card is D3. On a credit card it is a settlement with its `In` on the card, plus a `credit` entry. The income counts by the settlement, once; there is no `expense_refunds` row.
- **Label, not paid back [Q-4].** A no-bank settlement of the new purpose `paid_by_other` (ADR 0042), with `offset_card_labels`. The reports exclude no-bank settlements by naming three purposes, and this isn't one of them, so the expense counts once without a change. It asks for no comprovante and isn't in the sócio's "Pago em nome do sócio", since both read only `payment` and `intercompany`. `reason` holds a fixed text. The month follows the agreement date, as every offset. Its own reversal route.
- **Paid back [Q-4].** `title_reimbursements` says that what is open on an installment is now owed to a partner. **No settlement, no title and no transaction is written**, so nothing can count twice. The title keeps its store for the supplier report and the documents. The company's later payment is an ordinary settlement, and that is when the expense is "realizado". The mark is refused on an inter-company title and on an installment with nothing open, and is undone only while no payment was recorded after it.
- The register asks for `reimburse` explicitly, with no default, so neither the screen nor the assistant can decide it silently.

## D10. The other company (C5)

- **Payment [Q-7].** ADR 0025's operation, unchanged, plus a `purchase` entry on A's `Out` of origin `intercompany`, with the installments. The titles between the companies keep one installment, due on the payment date.
- **Refund (AC-36b).** One commit, one row in `intercompany_refunds`, two-sided like `intercompany_payments`: A's `In` and `credit` entry; B's `expense_refunds` row on its inter-company settlement; the reduction of both titles, a no-bank settlement of purpose `intercompany_refund` on each side, by the smaller open amount; and, for what is left, a pair of titles in the opposite direction, in the same system categories the reports leave out.
- **Checked against ADR 0025.** It moves no bank account and uses D2.2's checks for each side: B with the live common owner, an owner of A without it. Three of its points change: `intercompany_title_has_settlements` doesn't count a refund's own reduction, but the payment can't be reversed while a refund stands; the purge of either side nulls its side here too; the readers of an inter-company title's other company also know the two new origins.
- **What B may learn:** a refusal that comes from A's card is always the same text (D1.4 of ADR 0025), with no bill, date or state.
- Lock order: the payment row, then A's card, then the titles by id.

## D11. The debt counts once [Q-6]

| Figure | A card with bills | A card account not converted |
|---|---|---|
| "Saldo total" of Contas e caixa, "Saldo das contas" | **out** | in, as today |
| "Total devido nos cartões" (new) | in | out |
| "A pagar em aberto", `GET /payables` | its bills | nothing |
| receiving capacity's `cash` | in, as today | in, as today |

- `ACCOUNT_BALANCE_TOTAL` without an account leaves out accounts with a `credit_cards` row. With an account named, it answers that account, as today: a saved dashboard card doesn't break. The picker stops offering credit cards with bills.
- New query `find_cards_owed_total` and measure `finance.cards_owed`, unit R$, `account:read`. It amends ADR 0030's catalog. "A pagar em aberto" already contains it; the catalog's description says so.
- `ReceivingCapacity` keeps `cash` and gains `cards_owed`, so the screen can show both parts. It never reads bills.
- Run on the DDL with R$ 10.000,00 in the bank and R$ 1.200,00 on the card: not converted, balance 8.800,00 and no bill; converted, balance 10.000,00 and bills 1.200,00. "Caixa projetado" is 8.800,00 in both.

## D12. Today's cards (C6)

- The preview is a read-only query, with no table and no write. Its input (kind, bank account, days, starting debt by bill) stays in the request.
- Applying is one commit per card: `cards`, `credit_cards`, terms, bills, `opening` entries for what was owed before `controlled_from`, and one entry of 1 installment for each later purchase. `controlled_from` is the first day after the last month closed on the card, so no closed month is touched.
- A `transfer` into the card after `controlled_from` becomes a bill's payment: `card_bill_payments` points at the two existing transactions, whose origin stays `transfer`. The transfer's own routes then refuse them, as they refuse a payment's.
- The commit recomputes the preview under the card's lock and refuses if any figure differs from the one approved: 409 `preview_changed`. It checks AC-40, and that `ACCOUNT_BALANCE_TOTAL` and the open bills rose by the same amount.
- **No route of C6 is built or run before the user's "pode aplicar" on the preview.**

## Routes

The fragment has C1, C2 and the reads of D11. The routes of C3 to C6 below are fixed here; their bodies join the fragment before each slice starts.

| Route | Slice | Permission |
|---|---|---|
| `GET /cards`, `GET /cards/{id}` | C1 | `account:read` |
| `POST /cards` | C1 | `account:create` |
| `PATCH /cards/{id}` | C1 | `account:update` |
| `DELETE /cards/{id}` | C1 | `account:delete` |
| `POST`, `PATCH /settlements` with `card_id` | C1 | as today |
| `GET /payables` | C2 | `title:read` |
| `GET /cards/{id}/bills`, `GET /card-bills/{id}` | C2 | `title:read` |
| `POST /card-bills/{id}/payments` | C2 | `settlement:create` |
| `DELETE /card-bill-payments/{id}` | C2 | `settlement:delete` |
| `POST /cards/{id}/charges`, `POST /cards/{id}/refunds` | C3 | `transaction:create` |
| `POST /card-entries/{id}/move` | C3 | `settlement:update` |
| `DELETE /card-entries/{id}` (charge, refund, rest) | C3 | `transaction:delete`; for the rest, `settlement:update` |
| `POST /card-bills/{id}/carry` with `parts` | C3 | `settlement:update` |
| `GET`, `POST`, `PATCH`, `DELETE /card-labels` | C4 | as `/cards` |
| `POST /titles/{id}/paid-by-other` with `reimburse` | C4 | `settlement:create` |
| `DELETE /titles/{id}/paid-by-other/{number}` | C4 | `settlement:delete` |
| `POST /intercompany-payments/{id}/refunds`, `DELETE /intercompany-refunds/{id}` | C5 | D2.2 of ADR 0025 |
| preview and conversion of a card account | C6 | an owner |

Another company's card, bill or payment is always 404.

## For the security review

AC-3 (values absent from errors, logs, audit, assistant previews and framework parse errors); `card` in settlement reads without `account:read` (name and kind only); 404 across companies on every new route; the assistant's employee filter on a bill's lines; no permission added; a person's name in labels and in D9 (audit's personal fields, export, purge, partner removal); what each company reads in D10.

## Tests that must exist

- AC-40's equality after random sequences of purchase, payment and reversal, with two connections at once.
- Each report's total before and after paying a bill: equal, except for typed interest.
- The receiving capacity with an open bill: the debt is subtracted once.
- `GET /titles`' totals plus the bills equal `GET /payables`' totals.
- A payment moved to another account by the old route shows no card.
- D11's three rows of figures (AC-41 (d)).
- The R$ 90,00 example of AC-28b: one open account, one expense, at each of its three moments.
- A refund larger than what is open between the companies, and its reversal.
- A payment recorded while the card's month is closed passes; a purchase, a move and the undoing of a carry into that month are refused.

## Consequences

- C1 is small and can be rolled back. C2 carries the money and can't, once a credit card exists.
- `GET /titles` and `GET /payables` give different totals when there are bills. The screen and the dashboard use the second meaning.
- "Saldo das contas" rises on the day a card is converted. It is the same money in another place, and the preview shows it first.
- Three figures about cash exist (accounts, cards, receiving capacity). Their labels carry the difference.
