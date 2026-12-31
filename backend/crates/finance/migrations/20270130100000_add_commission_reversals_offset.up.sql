SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.commission_reversals IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  known CONSTANT text[] := ARRAY['ticket_reversed', 'allocation_ended', 'sale_canceled',
                                 'buyer_changed', 'refund', 'buyer_credit'];
  def text;
  codes text[];
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.commission_reversals'::regclass AND c.contype = 'c'
     AND c.conname = 'commission_reversals_reason_check';
  SELECT array_agg(m.value[1] ORDER BY m.n) INTO codes
    FROM regexp_matches(def, $re$'([a-z_]+)'$re$, 'g') WITH ORDINALITY AS m(value, n);
  IF codes IS NULL OR NOT codes @> known THEN
    RAISE EXCEPTION 'commission_reversals_reason_check is not in a known shape (values %): %',
      codes, def;
  END IF;
  IF NOT 'not_charged' = ANY (codes) THEN
    codes := codes || 'not_charged'::text;
  END IF;
  EXECUTE format(
    'ALTER TABLE finance.commission_reversals DROP CONSTRAINT commission_reversals_reason_check,
       ADD CONSTRAINT commission_reversals_reason_check
         CHECK (reason_code IN (%s) AND length(reason) BETWEEN 1 AND 200) NOT VALID',
    (SELECT string_agg(quote_literal(c.value), ', ' ORDER BY c.n)
       FROM unnest(codes) WITH ORDINALITY AS c(value, n)));
END $$;

ALTER TABLE finance.commission_reversals ADD COLUMN offset_id UUID;

ALTER TABLE finance.commission_reversals
  ADD CONSTRAINT commission_reversals_offset_check
    CHECK ((reason_code = 'not_charged') = (offset_id IS NOT NULL)) NOT VALID,
  ADD CONSTRAINT commission_reversals_offset_fkey
    FOREIGN KEY (offset_id, company_id) REFERENCES finance.offsets (id, company_id)
    DEFERRABLE INITIALLY DEFERRED NOT VALID;

CREATE INDEX commission_reversals_offset_idx
  ON finance.commission_reversals (offset_id, company_id) WHERE offset_id IS NOT NULL;
