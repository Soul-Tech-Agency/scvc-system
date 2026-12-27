-- ADR 0042 D9 S-P with amendment #140 A6, slice N2: the pair of a "Não cobrar" between two companies,
-- and the offsets column that points to it. offsets_purpose_check is widened by content and
-- offsets_intercompany_shape (approved as Q-A, 2026-12-11) added NOT VALID; 20270104120100 validates.
SET LOCAL lock_timeout = '5s';

SELECT finance.assert_offsets_checks_known();

CREATE TABLE finance.intercompany_settlements (
  id                       UUID PRIMARY KEY,
  kind                     TEXT NOT NULL,
  link_id                  UUID,
  initiator_company_id     UUID,
  initiator_record_id      UUID,
  counterpart_company_id   UUID,
  counterpart_record_id    UUID,
  amount                   BIGINT NOT NULL,
  settled_on               DATE NOT NULL,
  reason                   TEXT NOT NULL,
  initiator_company_name   TEXT NOT NULL,
  counterpart_company_name TEXT NOT NULL,
  created_by               UUID NOT NULL,
  created_at               TIMESTAMPTZ NOT NULL,
  deleted_at               TIMESTAMPTZ,
  deleted_by               UUID,
  reversal_reason          TEXT,
  CONSTRAINT intercompany_settlements_kind_check CHECK (kind IN ('offset', 'not_charged')),
  CONSTRAINT intercompany_settlements_amount_check CHECK (amount > 0),
  CONSTRAINT intercompany_settlements_initiator_side
    CHECK ((initiator_company_id IS NULL) = (initiator_record_id IS NULL)),
  CONSTRAINT intercompany_settlements_counterpart_side
    CHECK ((counterpart_company_id IS NULL) = (counterpart_record_id IS NULL)),
  CONSTRAINT intercompany_settlements_one_side
    CHECK (initiator_company_id IS NOT NULL OR counterpart_company_id IS NOT NULL),
  CONSTRAINT intercompany_settlements_link
    CHECK (link_id IS NULL OR (initiator_company_id IS NOT NULL AND counterpart_company_id IS NOT NULL)),
  CONSTRAINT intercompany_settlements_other
    CHECK (initiator_company_id IS DISTINCT FROM counterpart_company_id),
  CONSTRAINT intercompany_settlements_deleted
    CHECK ((deleted_at IS NULL) = (deleted_by IS NULL)
           AND (deleted_at IS NULL) = (reversal_reason IS NULL))
);
CREATE INDEX intercompany_settlements_initiator_idx
  ON finance.intercompany_settlements (initiator_company_id) WHERE initiator_company_id IS NOT NULL;
CREATE INDEX intercompany_settlements_counterpart_idx
  ON finance.intercompany_settlements (counterpart_company_id) WHERE counterpart_company_id IS NOT NULL;

ALTER TABLE finance.offsets ADD COLUMN intercompany_settlement_id UUID;
ALTER TABLE finance.offsets
  ADD CONSTRAINT offsets_intercompany_settlement_fkey FOREIGN KEY (intercompany_settlement_id)
  REFERENCES finance.intercompany_settlements (id) NOT VALID;
CREATE INDEX offsets_intercompany_settlement_idx
  ON finance.offsets (intercompany_settlement_id) WHERE intercompany_settlement_id IS NOT NULL;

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
     OR 'intercompany_not_charged' = ANY (live) THEN
    RAISE EXCEPTION 'offsets_purpose_check is not in a known shape (values %): %', live, def;
  END IF;
  ALTER TABLE finance.offsets RENAME CONSTRAINT offsets_purpose_check TO offsets_purpose_check_old;
  EXECUTE format('ALTER TABLE finance.offsets ADD CONSTRAINT offsets_purpose_check CHECK (purpose IN (%s)) NOT VALID',
    (SELECT string_agg(quote_literal(v), ', ' ORDER BY n)
     FROM unnest(live || 'intercompany_not_charged'::text) WITH ORDINALITY AS m (v, n)));
  ALTER TABLE finance.offsets DROP CONSTRAINT offsets_purpose_check_old;
END $$;

ALTER TABLE finance.offsets ADD CONSTRAINT offsets_intercompany_shape
  CHECK ((intercompany_settlement_id IS NOT NULL)
         = (purpose IN ('intercompany_offset', 'intercompany_not_charged'))) NOT VALID;

SELECT finance.assert_offsets_checks_known();
