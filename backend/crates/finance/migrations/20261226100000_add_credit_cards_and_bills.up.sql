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
