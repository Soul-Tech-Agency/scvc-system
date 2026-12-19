SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM fiscal.issued_invoices WHERE environment = 'production')
     OR EXISTS (SELECT 1 FROM fiscal.profiles WHERE next_production_number IS NOT NULL) THEN
    RAISE EXCEPTION 'production numbering is in use; N1 cannot be reverted';
  END IF;
END
$$;

ALTER TABLE fiscal.invoices DROP COLUMN IF EXISTS environment;

ALTER TABLE fiscal.profiles DROP COLUMN IF EXISTS next_production_number;
