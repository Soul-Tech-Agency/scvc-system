SET LOCAL lock_timeout = '5s';
LOCK TABLE finance.contracts, finance.sales IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE def text;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.contracts'::regclass
     AND c.conname = 'contracts_id_company_key' AND c.contype = 'u';
  IF def IS NULL THEN
    IF to_regclass('finance.contracts_id_company_key') IS NOT NULL THEN
      RAISE EXCEPTION 'finance.contracts_id_company_key exists but is not a unique constraint of finance.contracts';
    END IF;
    ALTER TABLE finance.contracts ADD CONSTRAINT contracts_id_company_key UNIQUE (id, company_id);
  ELSIF def <> 'UNIQUE (id, company_id)' THEN
    RAISE EXCEPTION 'finance.contracts_id_company_key exists with another definition: %', def;
  END IF;
END $$;

DO $$
DECLARE def text;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.sales'::regclass
     AND c.conname = 'sales_id_company_key' AND c.contype = 'u';
  IF def IS NULL THEN
    IF to_regclass('finance.sales_id_company_key') IS NOT NULL THEN
      RAISE EXCEPTION 'finance.sales_id_company_key exists but is not a unique constraint of finance.sales';
    END IF;
    ALTER TABLE finance.sales ADD CONSTRAINT sales_id_company_key UNIQUE (id, company_id);
  ELSIF def <> 'UNIQUE (id, company_id)' THEN
    RAISE EXCEPTION 'finance.sales_id_company_key exists with another definition: %', def;
  END IF;
END $$;

DO $$
DECLARE crossed bigint;
BEGIN
  SELECT count(*) INTO crossed FROM finance.sales s
    JOIN finance.contracts c ON c.id = s.contract_id
   WHERE c.company_id <> s.company_id;
  IF crossed > 0 THEN
    RAISE EXCEPTION 'sale_allocations backfill: % sales point to a contract of another company', crossed;
  END IF;
END $$;

CREATE TABLE finance.sale_allocations (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  sale_id         UUID NOT NULL,
  contract_id     UUID NOT NULL,
  quantity        BIGINT NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  position        SMALLINT NOT NULL,
  created_by      UUID,
  ended_at        TIMESTAMPTZ,
  ended_by        UUID,
  end_reason      TEXT,
  correction_note TEXT,
  CONSTRAINT sale_allocations_contract_fkey FOREIGN KEY (contract_id, company_id)
    REFERENCES finance.contracts (id, company_id),
  CONSTRAINT sale_allocations_sale_fkey FOREIGN KEY (sale_id, company_id)
    REFERENCES finance.sales (id, company_id),
  CONSTRAINT sale_allocations_id_sale_key UNIQUE (id, sale_id),
  CONSTRAINT sale_allocations_quantity_check CHECK (quantity > 0),
  CONSTRAINT sale_allocations_position_check CHECK (position > 0),
  CONSTRAINT sale_allocations_end_reason_check CHECK (end_reason IN ('replaced', 'corrected')),
  CONSTRAINT sale_allocations_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
  CONSTRAINT sale_allocations_note_check CHECK (correction_note IS NULL OR end_reason = 'corrected'),
  CONSTRAINT sale_allocations_note_length_check CHECK (char_length(correction_note) <= 500)
);

CREATE UNIQUE INDEX sale_allocations_active_key
  ON finance.sale_allocations (sale_id, contract_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX sale_allocations_position_key
  ON finance.sale_allocations (sale_id, position) WHERE ended_at IS NULL;
CREATE INDEX sale_allocations_contract_idx
  ON finance.sale_allocations (contract_id) WHERE ended_at IS NULL;
CREATE INDEX sale_allocations_company_idx ON finance.sale_allocations (company_id, sale_id);

ALTER TABLE finance.sale_items ADD COLUMN allocation_id UUID,
  ADD CONSTRAINT sale_items_allocation_fkey FOREIGN KEY (allocation_id, sale_id)
    REFERENCES finance.sale_allocations (id, sale_id);
CREATE INDEX sale_items_allocation_idx
  ON finance.sale_items (allocation_id) WHERE allocation_id IS NOT NULL;

ALTER TABLE finance.offsets ADD COLUMN allocation_id UUID,
  ADD CONSTRAINT offsets_allocation_fkey FOREIGN KEY (allocation_id, sale_id)
    REFERENCES finance.sale_allocations (id, sale_id);
CREATE INDEX offsets_allocation_idx
  ON finance.offsets (allocation_id) WHERE allocation_id IS NOT NULL;

INSERT INTO finance.sale_allocations
  (id, company_id, sale_id, contract_id, quantity, position, created_at, created_by)
SELECT gen_random_uuid(), s.company_id, s.id, s.contract_id, s.quantity, 1, s.created_at, NULL
FROM finance.sales s
WHERE s.contract_id IS NOT NULL;

UPDATE finance.sale_items i SET allocation_id = a.id
FROM finance.sale_allocations a
WHERE a.sale_id = i.sale_id;

UPDATE finance.offsets o SET allocation_id = a.id
FROM finance.sale_allocations a
WHERE a.sale_id = o.sale_id AND a.contract_id = o.contract_id AND a.company_id = o.company_id;

DO $$
DECLARE
  sales_with_contract bigint;
  allocation_count bigint;
  mismatched bigint;
BEGIN
  SELECT count(*) INTO sales_with_contract FROM finance.sales WHERE contract_id IS NOT NULL;
  SELECT count(*) INTO allocation_count FROM finance.sale_allocations;
  IF sales_with_contract <> allocation_count THEN
    RAISE EXCEPTION 'sale_allocations backfill: % sales with a contract, % allocations',
      sales_with_contract, allocation_count;
  END IF;

  SELECT count(*) INTO mismatched FROM (
    (SELECT company_id, contract_id, SUM(quantity) AS quantity
       FROM finance.sales WHERE contract_id IS NOT NULL GROUP BY company_id, contract_id
     EXCEPT
     SELECT company_id, contract_id, SUM(quantity)
       FROM finance.sale_allocations GROUP BY company_id, contract_id)
    UNION ALL
    (SELECT company_id, contract_id, SUM(quantity)
       FROM finance.sale_allocations GROUP BY company_id, contract_id
     EXCEPT
     SELECT company_id, contract_id, SUM(quantity)
       FROM finance.sales WHERE contract_id IS NOT NULL GROUP BY company_id, contract_id)
  ) d;
  IF mismatched > 0 THEN
    RAISE EXCEPTION 'sale_allocations backfill: % contracts with a different allocated quantity', mismatched;
  END IF;

  SELECT count(*) INTO mismatched FROM finance.sale_items i
    JOIN finance.sales s ON s.id = i.sale_id
   WHERE (s.contract_id IS NOT NULL) <> (i.allocation_id IS NOT NULL);
  IF mismatched > 0 THEN
    RAISE EXCEPTION 'sale_allocations backfill: % sale items without their allocation', mismatched;
  END IF;

  SELECT count(*) INTO mismatched FROM finance.sale_allocations a
   WHERE a.quantity <> (SELECT COALESCE(SUM(i.quantity), 0) FROM finance.sale_items i
                         WHERE i.allocation_id = a.id);
  IF mismatched > 0 THEN
    RAISE EXCEPTION 'sale_allocations backfill: % allocations whose items do not sum their quantity', mismatched;
  END IF;

  SELECT count(*) INTO mismatched FROM (
    (SELECT s.company_id, s.contract_id,
            SUM(i.quantity) AS delivered,
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0) AS priced,
            COALESCE(SUM(i.quantity::numeric * i.price_per_sack)
              FILTER (WHERE i.price_per_sack IS NOT NULL), 0) AS amount,
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0) AS unpriced
       FROM finance.sales s JOIN finance.sale_items i ON i.sale_id = s.id
      WHERE s.contract_id IS NOT NULL AND s.status <> 'canceled'
      GROUP BY s.company_id, s.contract_id
     EXCEPT
     SELECT a.company_id, a.contract_id,
            SUM(i.quantity),
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0),
            COALESCE(SUM(i.quantity::numeric * i.price_per_sack)
              FILTER (WHERE i.price_per_sack IS NOT NULL), 0),
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)
       FROM finance.sale_allocations a
       JOIN finance.sale_items i ON i.allocation_id = a.id
       JOIN finance.sales s ON s.id = a.sale_id
      WHERE a.ended_at IS NULL AND s.status <> 'canceled'
      GROUP BY a.company_id, a.contract_id)
    UNION ALL
    (SELECT a.company_id, a.contract_id,
            SUM(i.quantity),
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0),
            COALESCE(SUM(i.quantity::numeric * i.price_per_sack)
              FILTER (WHERE i.price_per_sack IS NOT NULL), 0),
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)
       FROM finance.sale_allocations a
       JOIN finance.sale_items i ON i.allocation_id = a.id
       JOIN finance.sales s ON s.id = a.sale_id
      WHERE a.ended_at IS NULL AND s.status <> 'canceled'
      GROUP BY a.company_id, a.contract_id
     EXCEPT
     SELECT s.company_id, s.contract_id,
            SUM(i.quantity),
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0),
            COALESCE(SUM(i.quantity::numeric * i.price_per_sack)
              FILTER (WHERE i.price_per_sack IS NOT NULL), 0),
            COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)
       FROM finance.sales s JOIN finance.sale_items i ON i.sale_id = s.id
      WHERE s.contract_id IS NOT NULL AND s.status <> 'canceled'
      GROUP BY s.company_id, s.contract_id)
  ) d;
  IF mismatched > 0 THEN
    RAISE EXCEPTION 'sale_allocations backfill: % contracts deliver differently through allocations', mismatched;
  END IF;

  SELECT count(*) INTO mismatched FROM finance.offsets o
    JOIN finance.sales s ON s.id = o.sale_id
   WHERE (s.contract_id IS NOT DISTINCT FROM o.contract_id) <> (o.allocation_id IS NOT NULL);
  IF mismatched > 0 THEN
    RAISE EXCEPTION 'sale_allocations backfill: % offsets without the allocation of their contract', mismatched;
  END IF;
END $$;

CREATE OR REPLACE FUNCTION finance.check_allocations_within_source()
RETURNS trigger
LANGUAGE plpgsql
SET search_path = pg_catalog, finance
AS $$
DECLARE
  source_id uuid := (to_jsonb(NEW) ->> TG_ARGV[1])::uuid;
  source_quantity bigint;
  allocated numeric;
BEGIN
  EXECUTE format('SELECT %I FROM %I.%I WHERE id = $1', TG_ARGV[2], TG_TABLE_SCHEMA, TG_ARGV[0])
    INTO source_quantity USING source_id;
  EXECUTE format('SELECT COALESCE(SUM(quantity), 0) FROM %I.%I WHERE %I = $1 AND ended_at IS NULL',
                 TG_TABLE_SCHEMA, TG_TABLE_NAME, TG_ARGV[1])
    INTO allocated USING source_id;
  IF allocated > source_quantity THEN
    RAISE EXCEPTION 'allocations of %.% % exceed its quantity (% > %)',
      TG_TABLE_SCHEMA, TG_ARGV[0], source_id, allocated, source_quantity
      USING ERRCODE = 'check_violation', CONSTRAINT = TG_NAME;
  END IF;
  RETURN NULL;
END;
$$;

CREATE CONSTRAINT TRIGGER sale_allocations_within_sale
  AFTER INSERT OR UPDATE OF quantity, ended_at ON finance.sale_allocations
  DEFERRABLE INITIALLY DEFERRED
  FOR EACH ROW WHEN (NEW.ended_at IS NULL)
  EXECUTE FUNCTION finance.check_allocations_within_source('sales', 'sale_id', 'quantity');
