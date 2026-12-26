SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles, finance.offsets, finance.intercompany_payments,
  finance.intercompany_refunds IN SHARE ROW EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.intercompany_refunds)
     OR EXISTS (SELECT 1 FROM finance.offsets WHERE purpose = 'intercompany_refund')
     OR EXISTS (SELECT 1 FROM finance.titles
                WHERE origin IN ('intercompany_refund_receivable', 'intercompany_refund_payable')) THEN
    RAISE EXCEPTION 'finance has refunds between companies: this migration does not go back';
  END IF;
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
  IF live IS NULL OR NOT 'intercompany_refund' = ANY (live) THEN
    RAISE EXCEPTION 'offsets_purpose_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.offsets RENAME CONSTRAINT offsets_purpose_check TO offsets_purpose_check_old;
  EXECUTE format('ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s))',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
     FROM unnest(array_remove(live, 'intercompany_refund')) WITH ORDINALITY AS m (v, n)));
  ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check_old;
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
  IF live = ARRAY['intercompany_payable', 'intercompany_receivable', 'intercompany_refund_payable', 'intercompany_refund_receivable', 'manual', 'payable'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR origin IN (''intercompany_receivable'', ''intercompany_payable'')';
  ELSIF live = ARRAY['intercompany_payable', 'intercompany_receivable', 'intercompany_refund_payable', 'intercompany_refund_receivable', 'manual', 'payable', 'receivable', 'sale'] THEN
    body := 'partner_id IS NOT NULL
      OR (kind = ''payable'' AND origin = ''manual'')
      OR (kind = ''receivable'' AND origin = ''sale'')
      OR origin IN (''intercompany_receivable'', ''intercompany_payable'')';
  ELSE
    RAISE EXCEPTION 'titles_partner_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_partner_check TO titles_partner_check_old;
  EXECUTE 'ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check CHECK (' || body || ')';
  ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check_old;
END $$;

DO $$
DECLARE
  def TEXT;
  live TEXT[];
BEGIN
  SELECT pg_get_constraintdef(oid) INTO def FROM pg_constraint
  WHERE conrelid = 'finance.titles'::regclass AND contype = 'c' AND conname = 'titles_origin_check';
  SELECT array_agg(v[1] ORDER BY n) INTO live
  FROM regexp_matches(def, '''([a-z_]+)''', 'g') WITH ORDINALITY AS m (v, n);
  IF live IS NULL OR NOT live @> ARRAY['intercompany_refund_receivable', 'intercompany_refund_payable'] THEN
    RAISE EXCEPTION 'titles_origin_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
  EXECUTE format('ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (origin IN (%s))',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
     FROM unnest(array_remove(array_remove(live, 'intercompany_refund_receivable'),
       'intercompany_refund_payable')) WITH ORDINALITY AS m (v, n)));
  ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;
END $$;

DROP TABLE finance.intercompany_refunds;
DROP FUNCTION finance.intercompany_refunds_guard();
ALTER TABLE finance.intercompany_payments DROP COLUMN payroll;

CREATE OR REPLACE FUNCTION finance.assert_offsets_checks_known()
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  known_purposes CONSTANT text[] := ARRAY[
    'barter', 'encontro', 'not_charged', 'creditor_forgave', 'intercompany_not_charged',
    'intercompany_offset', 'reversal', 'transaction_link', 'ledger', 'paid_by_other'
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
