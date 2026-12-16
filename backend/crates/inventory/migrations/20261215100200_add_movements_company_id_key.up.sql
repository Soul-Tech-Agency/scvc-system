SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF NOT EXISTS (
    SELECT 1 FROM pg_index x
    JOIN pg_class i ON i.oid = x.indexrelid
    JOIN pg_namespace n ON n.oid = i.relnamespace
    WHERE n.nspname = 'inventory' AND i.relname = 'movements_company_id_id_key'
      AND x.indrelid = 'inventory.movements'::regclass
      AND x.indisunique AND x.indisvalid
  ) THEN
    RAISE EXCEPTION 'inventory.movements_company_id_id_key is missing or invalid: run DROP INDEX CONCURRENTLY IF EXISTS inventory.movements_company_id_id_key, delete migration 20261215100100 from inventory._sqlx_migrations and restart';
  END IF;
END $$;

ALTER TABLE inventory.movements
  ADD CONSTRAINT movements_company_id_id_key UNIQUE USING INDEX movements_company_id_id_key;
