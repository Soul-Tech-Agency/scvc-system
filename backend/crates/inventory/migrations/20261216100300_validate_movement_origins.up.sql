-- ADR 0046 R2.9 (#127), slice G1: validates the CHECKs widened NOT VALID by 20261216100100, in
-- their own migration, and checks that the grain_debt key built by 20261216100200 is valid.
SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_index x
    JOIN pg_class i ON i.oid = x.indexrelid
    JOIN pg_namespace n ON n.oid = i.relnamespace
    WHERE n.nspname = 'inventory' AND i.relname = 'movements_grain_debt_key'
      AND x.indrelid = 'inventory.movements'::regclass
      AND x.indisunique AND x.indisvalid
  ) THEN
    RAISE EXCEPTION 'inventory.movements_grain_debt_key is missing or invalid: run DROP INDEX CONCURRENTLY IF EXISTS inventory.movements_grain_debt_key, delete migration 20261216100200 from inventory._sqlx_migrations and restart';
  END IF;
END $$;

ALTER TABLE inventory.movements VALIDATE CONSTRAINT movements_origin_check;
ALTER TABLE inventory.movements VALIDATE CONSTRAINT movements_origin_kind_check;
ALTER TABLE inventory.movements VALIDATE CONSTRAINT movements_transfer_purpose_check;
