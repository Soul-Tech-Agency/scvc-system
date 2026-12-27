SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.offsets IN ACCESS EXCLUSIVE MODE;

SELECT finance.assert_offsets_checks_known();

DO $$
BEGIN
  IF md5(pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure))
     <> 'efdd05b45c893e84d28aeca85b0b1277' THEN
    RAISE EXCEPTION 'finance.assert_offsets_checks_known() is not the version of 20261226100600; % expects it before replacing it',
      '20270108130000_add_offsets_reversal_purpose';
  END IF;
END $$;

ALTER TABLE finance.offsets ADD COLUMN reason_code TEXT;

DO $$
DECLARE
  current_purposes text[];
  widened text[];
  failing bigint;
BEGIN
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO current_purposes
    FROM pg_constraint c,
         regexp_matches(pg_get_constraintdef(c.oid), $re$'([a-z_]+)'::text$re$, 'g')
           WITH ORDINALITY AS m(value, n)
   WHERE c.conrelid = 'finance.offsets'::regclass AND c.conname = 'offsets_purpose_check';
  widened := CASE WHEN 'reversal' = ANY (current_purposes) THEN current_purposes
                  ELSE current_purposes || 'reversal'::text END;
  SELECT count(*) INTO failing FROM finance.offsets
   WHERE (purpose = ANY (widened)) IS NOT TRUE
      OR ((purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL)
           OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL
               AND allocation_id IS NULL AND reason IS NOT NULL AND created_by IS NOT NULL)
           OR (purpose = 'reversal' AND contract_id IS NULL AND reason IS NOT NULL
               AND reason_code IS NOT NULL AND (allocation_id IS NULL OR sale_id IS NOT NULL)
               AND deleted_at IS NULL AND reversed_by IS NULL AND reversal_reason IS NULL)) IS NOT TRUE
      OR (reason_code IS NULL
           OR (purpose = 'reversal'
               AND reason_code IN ('ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed',
                                  'remainder_repriced', 'fixation_released'))) IS NOT TRUE;
  IF failing > 0 THEN
    RAISE EXCEPTION 'finance.offsets: % offsets break the reversal checks', failing;
  END IF;
  EXECUTE format(
    'ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check,
       ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(p.value), ', ' ORDER BY p.n)
       FROM unnest(widened) WITH ORDINALITY AS p(value, n)));
END $$;

ALTER TABLE finance.offsets
  ADD CONSTRAINT offsets_reason_code_check
    CHECK (reason_code IS NULL
           OR (purpose = 'reversal'
               AND reason_code IN ('ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed',
                                  'remainder_repriced', 'fixation_released'))) NOT VALID,
  DROP CONSTRAINT offsets_purpose_shape,
  ADD CONSTRAINT offsets_purpose_shape
    CHECK ((purpose = 'barter' AND contract_id IS NOT NULL AND sale_id IS NOT NULL)
           OR (purpose <> 'barter' AND contract_id IS NULL AND sale_id IS NULL
               AND allocation_id IS NULL AND reason IS NOT NULL AND created_by IS NOT NULL)
           OR (purpose = 'reversal' AND contract_id IS NULL AND reason IS NOT NULL
               AND reason_code IS NOT NULL AND (allocation_id IS NULL OR sale_id IS NOT NULL)
               AND deleted_at IS NULL AND reversed_by IS NULL AND reversal_reason IS NULL))
    NOT VALID;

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
    'offsets_encontro_reason_check', 'offsets_reason_code_check'
  ];
  reason_codes_base CONSTANT text[] := ARRAY[
    'ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed', 'remainder_repriced',
    'fixation_released'
  ];
  reason_codes_known CONSTANT text[] := ARRAY[
    'ticket_reversed', 'allocation_ended', 'sale_canceled', 'buyer_changed', 'remainder_repriced',
    'fixation_released', 'commission_reversed', 'grain_debt_charge_reversed',
    'service_ticket_reverted', 'withholding_left_month', 'contract_changed'
  ];
  m1_names CONSTANT text[] := ARRAY[
    'offsets_purpose_check', 'offsets_purpose_shape', 'offsets_reversal_shape',
    'offsets_reason_check', 'offsets_reversal_reason_check'
  ];
  item record;
  body text;
  found text[];
  missing text[];
  inner_list text;
  element text;
  codes text[];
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
  IF EXISTS (SELECT 1 FROM pg_attribute a
              WHERE a.attrelid = 'finance.offsets'::regclass AND a.attname = 'reason_code'
                AND NOT a.attisdropped)
     AND NOT EXISTS (SELECT 1 FROM pg_constraint c
                      WHERE c.conrelid = 'finance.offsets'::regclass AND c.contype = 'c'
                        AND c.conname = 'offsets_reason_code_check') THEN
    RAISE EXCEPTION 'finance.offsets: reason_code exists but offsets_reason_code_check is missing';
  END IF;
  FOR item IN
    SELECT c.conname::text AS name, pg_get_constraintdef(c.oid) AS def
    FROM pg_constraint c
    WHERE c.conrelid = 'finance.offsets'::regclass
      AND c.contype = 'c'
      AND c.conname IN ('offsets_purpose_check', 'offsets_purpose_shape', 'offsets_reversal_shape',
                        'offsets_intercompany_shape', 'offsets_reason_check',
                        'offsets_reversal_reason_check', 'offsets_not_charged_reason_check',
                        'offsets_encontro_reason_check', 'offsets_reason_code_check')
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
    ELSIF item.name = 'offsets_reason_code_check' THEN
      inner_list := (regexp_match(body, $re$^CHECK \(\(\(reason_code IS NULL\) OR \(\(purpose = 'reversal'::text\) AND \(reason_code = ANY \(ARRAY\[([^]]*)\]\)\)\)\)\)$$re$))[1];
      IF inner_list IS NULL THEN
        RAISE EXCEPTION 'finance.offsets: offsets_reason_code_check has an unknown text: %', item.def;
      END IF;
      codes := ARRAY[]::text[];
      FOREACH element IN ARRAY regexp_split_to_array(inner_list, ', ') LOOP
        IF element !~ $re$^'[a-z_]+'::text$$re$ THEN
          RAISE EXCEPTION 'finance.offsets: offsets_reason_code_check has an unknown element % in: %',
            element, item.def;
        END IF;
        codes := codes || substring(element FROM $re$^'([a-z_]+)'::text$$re$);
      END LOOP;
      IF cardinality(codes) <> (SELECT count(DISTINCT code) FROM unnest(codes) AS code) THEN
        RAISE EXCEPTION 'finance.offsets: offsets_reason_code_check repeats a reason code: %',
          item.def;
      END IF;
      IF NOT (codes <@ reason_codes_known) OR NOT (reason_codes_base <@ codes) THEN
        RAISE EXCEPTION 'finance.offsets: offsets_reason_code_check names an unknown reason code set: %',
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

CREATE FUNCTION finance.guard_reversal()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  offset_purpose text;
  offset_company uuid;
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION 'finance.%: TRUNCATE is not allowed', TG_TABLE_NAME
      USING ERRCODE = 'restrict_violation';
  END IF;
  IF TG_TABLE_NAME = 'settlements' THEN
    SELECT o.purpose, o.company_id INTO offset_purpose, offset_company
      FROM finance.offsets o WHERE o.id = OLD.offset_id;
    IF offset_purpose IS DISTINCT FROM 'reversal' THEN
      IF TG_OP = 'DELETE' THEN
        RETURN OLD;
      END IF;
      RETURN NEW;
    END IF;
  END IF;
  IF TG_OP = 'DELETE'
     AND (TG_TABLE_NAME = 'offsets' OR offset_company = OLD.company_id)
     AND OLD.company_id::text || ':' || txid_current()::text
         = coalesce(current_setting('finance.purging_company', true), '') THEN
    RETURN OLD;
  END IF;
  RAISE EXCEPTION 'finance.%: % of a reversal is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.guard_reversal() FROM PUBLIC;

CREATE TRIGGER offsets_guard_reversal
  BEFORE UPDATE OR DELETE ON finance.offsets
  FOR EACH ROW WHEN (OLD.purpose = 'reversal') EXECUTE FUNCTION finance.guard_reversal();
CREATE TRIGGER offsets_guard_truncate
  BEFORE TRUNCATE ON finance.offsets
  FOR EACH STATEMENT EXECUTE FUNCTION finance.guard_reversal();
CREATE TRIGGER settlements_guard_reversal
  BEFORE UPDATE OR DELETE ON finance.settlements
  FOR EACH ROW WHEN (OLD.offset_id IS NOT NULL) EXECUTE FUNCTION finance.guard_reversal();
CREATE TRIGGER settlements_guard_truncate
  BEFORE TRUNCATE ON finance.settlements
  FOR EACH STATEMENT EXECUTE FUNCTION finance.guard_reversal();

CREATE FUNCTION finance.check_reversal_amount()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
DECLARE
  reversal_id uuid;
  reversal_company uuid;
  expected bigint;
  settled bigint;
BEGIN
  IF TG_TABLE_NAME = 'offsets' THEN
    reversal_id := NEW.id;
  ELSE
    reversal_id := NEW.offset_id;
  END IF;
  SELECT o.amount, o.company_id INTO expected, reversal_company FROM finance.offsets o
   WHERE o.id = reversal_id AND o.purpose = 'reversal';
  IF expected IS NULL THEN
    RETURN NULL;
  END IF;
  IF EXISTS (SELECT 1 FROM finance.settlements s
              WHERE s.offset_id = reversal_id AND s.company_id <> reversal_company) THEN
    RAISE EXCEPTION 'finance.offsets: the reversal % has a settlement of another company', reversal_id
      USING ERRCODE = 'check_violation';
  END IF;
  SELECT coalesce(sum(s.amount), 0) INTO settled FROM finance.settlements s
   WHERE s.offset_id = reversal_id AND s.company_id = reversal_company AND s.deleted_at IS NULL;
  IF settled <> expected THEN
    RAISE EXCEPTION 'finance.offsets: the reversal % settles % instead of %',
      reversal_id, settled, expected
      USING ERRCODE = 'check_violation';
  END IF;
  RETURN NULL;
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.check_reversal_amount() FROM PUBLIC;

CREATE CONSTRAINT TRIGGER settlements_reversal_amount
  AFTER INSERT OR UPDATE OF offset_id, amount, deleted_at ON finance.settlements
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW WHEN (NEW.offset_id IS NOT NULL) EXECUTE FUNCTION finance.check_reversal_amount();

CREATE CONSTRAINT TRIGGER offsets_reversal_amount
  AFTER INSERT ON finance.offsets
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW WHEN (NEW.purpose = 'reversal') EXECUTE FUNCTION finance.check_reversal_amount();

CREATE FUNCTION finance.keep_offset_purpose()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, pg_temp
AS $fn$
BEGIN
  RAISE EXCEPTION 'finance.offsets: the purpose of offset % never changes', OLD.id
    USING ERRCODE = 'restrict_violation';
END
$fn$;

REVOKE EXECUTE ON FUNCTION finance.keep_offset_purpose() FROM PUBLIC;

CREATE TRIGGER offsets_purpose_fixed
  BEFORE UPDATE OF purpose ON finance.offsets
  FOR EACH ROW WHEN (OLD.purpose IS DISTINCT FROM NEW.purpose)
  EXECUTE FUNCTION finance.keep_offset_purpose();
