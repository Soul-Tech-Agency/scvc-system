-- ADR 0053 M5, slice C5: refunds of what one company paid for another, and whether it was payroll.
SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE FUNCTION finance.assert_offsets_checks_known()
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  known_purposes CONSTANT text[] := ARRAY[
    'barter', 'encontro', 'not_charged', 'creditor_forgave', 'intercompany_not_charged',
    'intercompany_offset', 'reversal', 'transaction_link', 'ledger', 'paid_by_other',
    'intercompany_refund'
  ];
  purpose_shapes CONSTANT text[] := ARRAY[
    $t$CHECK ((((purpose = 'barter'::text) AND (contract_id IS NOT NULL) AND (sale_id IS NOT NULL)) OR ((purpose <> 'barter'::text) AND (contract_id IS NULL) AND (sale_id IS NULL) AND (allocation_id IS NULL) AND (reason IS NOT NULL) AND (created_by IS NOT NULL))))$t$,
    $t$CHECK ((((purpose = 'barter'::text) AND (contract_id IS NOT NULL) AND (sale_id IS NOT NULL)) OR ((purpose <> 'barter'::text) AND (contract_id IS NULL) AND (sale_id IS NULL) AND (allocation_id IS NULL) AND (reason IS NOT NULL) AND (created_by IS NOT NULL)) OR ((purpose = 'reversal'::text) AND (contract_id IS NULL) AND (reason IS NOT NULL) AND (reason_code IS NOT NULL) AND ((allocation_id IS NULL) OR (sale_id IS NOT NULL)) AND (deleted_at IS NULL) AND (reversed_by IS NULL) AND (reversal_reason IS NULL))))$t$
  ];
  reversal_shape CONSTANT text :=
    $t$CHECK (((purpose = 'barter'::text) OR (deleted_at IS NULL) OR ((reversed_by IS NOT NULL) AND (reversal_reason IS NOT NULL))))$t$;
  intercompany_shape CONSTANT text :=
    $t$CHECK (((intercompany_settlement_id IS NOT NULL) = (purpose = ANY (ARRAY['intercompany_offset'::text, 'intercompany_not_charged'::text]))))$t$;
  reason_bound CONSTANT text :=
    $t$CHECK (((reason IS NULL) OR ((length(reason) >= 1) AND (length(reason) <= 200))))$t$;
  reversal_reason_bound CONSTANT text :=
    $t$CHECK (((reversal_reason IS NULL) OR ((length(reversal_reason) >= 1) AND (length(reversal_reason) <= 200))))$t$;
  not_charged_reason CONSTANT text :=
    $t$CHECK (((purpose <> ALL (ARRAY['not_charged'::text, 'creditor_forgave'::text, 'intercompany_not_charged'::text])) OR ((reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'::text) AND ((reversal_reason IS NULL) OR (reversal_reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'::text)) AND (length(regexp_replace(reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$'::text, ''::text, 'g'::text)) >= 10) AND ((reversal_reason IS NULL) OR (length(regexp_replace(reversal_reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$'::text, ''::text, 'g'::text)) >= 10)))))$t$;
  encontro_reason CONSTANT text :=
    $t$CHECK (((purpose <> 'encontro'::text) OR ((reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'::text) AND ((reversal_reason IS NULL) OR (reversal_reason !~ '[\x00-\x1f\x7f-\x9f\x034f\x061c\x115f\x1160\x180e\x200b-\x200f\x2028\x2029\x202a-\x202e\x2060-\x2064\x2066-\x2069\x3164\xfeff\xffa0]'::text)) AND (length(regexp_replace(reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$'::text, ''::text, 'g'::text)) >= 1) AND ((reversal_reason IS NULL) OR (length(regexp_replace(reversal_reason, '^[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+|[\t\n\v\f\r \x85\xa0\x1680\x2000-\x200a\x2028\x2029\x202f\x205f\x3000]+$'::text, ''::text, 'g'::text)) >= 10)))))$t$;
  known_names CONSTANT text[] := ARRAY[
    'offsets_amount_check', 'offsets_purpose_check', 'offsets_purpose_shape',
    'offsets_reversal_shape', 'offsets_intercompany_shape', 'offsets_reason_check',
    'offsets_reversal_reason_check', 'offsets_not_charged_reason_check',
    'offsets_encontro_reason_check'
  ];
  m1_names CONSTANT text[] := ARRAY[
    'offsets_purpose_check', 'offsets_purpose_shape', 'offsets_reversal_shape',
    'offsets_reason_check', 'offsets_reversal_reason_check'
  ];
  item record;
  body text;
  found text[];
  missing text[];
BEGIN
  SELECT array_agg(c.conname::text ORDER BY c.conname) INTO found
  FROM pg_constraint c
  WHERE c.conrelid = 'finance.offsets'::regclass AND c.contype = 'c'
    AND c.conname::text <> ALL (known_names);
  IF found IS NOT NULL THEN
    RAISE EXCEPTION 'finance.offsets: unknown checks: %', found;
  END IF;
  IF EXISTS (SELECT 1 FROM pg_attribute a
              WHERE a.attrelid = 'finance.offsets'::regclass AND a.attname = 'purpose'
                AND NOT a.attisdropped) THEN
    SELECT array_agg(n ORDER BY n) INTO missing
    FROM unnest(m1_names) AS n
    WHERE NOT EXISTS (SELECT 1 FROM pg_constraint c
                       WHERE c.conrelid = 'finance.offsets'::regclass AND c.contype = 'c'
                         AND c.conname = n);
    IF missing IS NOT NULL THEN
      RAISE EXCEPTION 'finance.offsets: purpose exists but these checks are missing: %', missing;
    END IF;
  END IF;
  FOR item IN
    SELECT c.conname::text AS name, pg_get_constraintdef(c.oid) AS def
    FROM pg_constraint c
    WHERE c.conrelid = 'finance.offsets'::regclass
      AND c.contype = 'c'
      AND c.conname IN ('offsets_purpose_check', 'offsets_purpose_shape', 'offsets_reversal_shape',
                        'offsets_intercompany_shape', 'offsets_reason_check',
                        'offsets_reversal_reason_check', 'offsets_not_charged_reason_check',
                        'offsets_encontro_reason_check')
  LOOP
    body := regexp_replace(item.def, ' NOT VALID$', '');
    IF item.name = 'offsets_purpose_check' THEN
      IF body !~ $re$^CHECK \(\(purpose = ANY \(ARRAY\['[a-z_]+'::text(, '[a-z_]+'::text)*\]\)\)\)$$re$ THEN
        RAISE EXCEPTION 'finance.offsets: offsets_purpose_check has an unknown text: %', item.def;
      END IF;
      SELECT array_agg(m[1]) INTO found
      FROM regexp_matches(body, $re$'([a-z_]+)'::text$re$, 'g') AS m;
      IF NOT (found <@ known_purposes) OR NOT (ARRAY['barter', 'encontro'] <@ found) THEN
        RAISE EXCEPTION 'finance.offsets: offsets_purpose_check names an unknown purpose set: %',
          item.def;
      END IF;
    ELSIF item.name = 'offsets_purpose_shape' AND NOT (body = ANY (purpose_shapes))
       OR item.name = 'offsets_reversal_shape' AND body <> reversal_shape
       OR item.name = 'offsets_intercompany_shape' AND body <> intercompany_shape
       OR item.name = 'offsets_reason_check' AND body <> reason_bound
       OR item.name = 'offsets_reversal_reason_check' AND body <> reversal_reason_bound
       OR item.name = 'offsets_not_charged_reason_check' AND body <> not_charged_reason
       OR item.name = 'offsets_encontro_reason_check' AND body <> encontro_reason THEN
      RAISE EXCEPTION 'finance.offsets: % has an unknown text: %', item.name, item.def;
    END IF;
  END LOOP;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.assert_offsets_checks_known() FROM PUBLIC;

SELECT finance.assert_offsets_checks_known();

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

DO $$
DECLARE
  def TEXT;
  live TEXT[];
  known CONSTANT TEXT[] := ARRAY['brokerage', 'employee_payment', 'fixation', 'freight',
    'input_purchase', 'intercompany_payable', 'intercompany_receivable', 'manual',
    'monthly_withholding', 'purchase', 'sale', 'service_statement', 'waiver_shortfall_charge',
    'withdrawal'];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND contype = 'c' AND conname = 'titles_origin_check';
  SELECT array_agg(v[1] ORDER BY n) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
  IF live IS NULL OR NOT live @> known OR NOT live <@ (known || 'sale_allocation'::text) THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
  EXECUTE format('ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
     FROM unnest(live || ARRAY['intercompany_refund_receivable', 'intercompany_refund_payable']) WITH ORDINALITY AS m (v, n)));
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
  body TEXT;
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND contype = 'c' AND conname = 'titles_partner_check';
  SELECT array_agg(DISTINCT v[1] ORDER BY v[1]) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') AS v;
  IF live = ARRAY['intercompany_payable', 'intercompany_receivable', 'manual', 'payable'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR origin IN (''intercompany_receivable'', ''intercompany_payable'',
        ''intercompany_refund_receivable'', ''intercompany_refund_payable'')';
  ELSIF live = ARRAY['intercompany_payable', 'intercompany_receivable', 'manual', 'payable', 'receivable', 'sale'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR (kind = ''receivable'' AND origin = ''sale'')
      OR origin IN (''intercompany_receivable'', ''intercompany_payable'',
        ''intercompany_refund_receivable'', ''intercompany_refund_payable'')';
  ELSE
    RAISE EXCEPTION 'titles_partner_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_partner_check TO titles_partner_check_old;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check CHECK (' || body || ') NOT VALID';
  ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.offsets'::regclass AND contype = 'c' AND conname = 'offsets_purpose_check';
  SELECT array_agg(v[1] ORDER BY n) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
  IF live IS NULL OR NOT live @> ARRAY['barter', 'encontro', 'not_charged', 'creditor_forgave']
     OR 'intercompany_refund' = ANY (live) THEN
    RAISE EXCEPTION 'offsets_purpose_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.offsets RENAME CONSTRAINT offsets_purpose_check TO offsets_purpose_check_old;
  EXECUTE format('ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
     FROM unnest(live || 'intercompany_refund'::text) WITH ORDINALITY AS m (v, n)));
  ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check_old;
END $$;

SELECT finance.assert_offsets_checks_known();
