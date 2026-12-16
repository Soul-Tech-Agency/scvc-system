SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
DECLARE
  def text;
  kept bigint;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_reason_code_check';
  IF regexp_replace(def, ' NOT VALID$', '')
     <> $t$CHECK (((reason_code IS NULL) OR ((purpose = 'reversal'::text) AND (reason_code = ANY (ARRAY['ticket_reversed'::text, 'allocation_ended'::text, 'sale_canceled'::text, 'buyer_changed'::text, 'remainder_repriced'::text, 'fixation_released'::text])))))$t$ THEN
    RAISE EXCEPTION 'finance.offsets: take back the later reason codes first; offsets_reason_code_check is %',
      def;
  END IF;
  SELECT count(*) INTO kept FROM finance.offsets
   WHERE purpose = 'reversal' OR reason_code IS NOT NULL;
  IF kept > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets are reversals or carry a reason code; the down would lose them',
      kept;
  END IF;
END $$;

DROP TRIGGER offsets_reversal_amount ON finance.offsets;
DROP TRIGGER settlements_reversal_amount ON finance.settlements;
DROP TRIGGER settlements_guard_truncate ON finance.settlements;
DROP TRIGGER settlements_guard_reversal ON finance.settlements;
DROP TRIGGER offsets_guard_truncate ON finance.offsets;
DROP TRIGGER offsets_guard_reversal ON finance.offsets;
DROP FUNCTION finance.check_reversal_amount();
DROP FUNCTION finance.guard_reversal();

-- offsets_purpose_check rebuilt from the catalog without 'reversal', keeping every other purpose.
DO $$
DECLARE
  current_purposes text[];
BEGIN
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO current_purposes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check';
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check,
       ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s))',
    (SELECT string_agg(quote_literal(p.value), ', ' ORDER BY p.n)
       FROM unnest(current_purposes) WITH ORDINALITY AS p(value, n)
      WHERE p.value <> 'reversal'));
END $$;

ALTER TABLE finance.offsets
  DROP CONSTRAINT offsets_purpose_shape,
  ADD CONSTRAINT offsets_purpose_shape
    CHECK ((purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL)
           OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL
               AND allocation_id IS NULL AND reason IS NOT NULL AND created_by IS NOT NULL));

ALTER TABLE finance.offsets DROP CONSTRAINT offsets_reason_code_check;

ALTER TABLE finance.offsets DROP COLUMN reason_code;

-- The expected md5 of pg_get_functiondef was taken on PostgreSQL 16.16, production's major.
DO $$
BEGIN
  IF md5(pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure))
     <> '808f018519c15a8b2936185e919034ba' THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not version 2 (R2 1-0a); % expects it before replacing it',
      '20261216140000_add_offsets_reversal_purpose.down';
  END IF;
END $$;

CREATE OR REPLACE FUNCTION finance.assert_offsets_checks_known()
RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  known_purposes CONSTANT text[] := ARRAY[
    'barter', 'encontro', 'not_charged', 'creditor_forgave', 'intercompany_not_charged',
    'intercompany_offset', 'reversal', 'transaction_link', 'ledger'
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

SELECT finance.assert_offsets_checks_known();
