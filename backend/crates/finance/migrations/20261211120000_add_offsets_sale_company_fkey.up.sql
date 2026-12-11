SET LOCAL lock_timeout = '5s';

DO $$
DECLARE crossed bigint;
BEGIN
  SELECT count(*) INTO crossed FROM finance.offsets o
    JOIN finance.sales s ON s.id = o.sale_id
   WHERE o.sale_id IS NOT NULL AND s.company_id <> o.company_id;
  IF crossed > 0 THEN
    RAISE EXCEPTION 'offsets: % offsets point to a sale of another company (empresa divergente)', crossed;
  END IF;
END $$;

DO $$
DECLARE def text;
BEGIN
  SELECT pg_get_constraintdef(c.oid) INTO def FROM pg_constraint c
   WHERE c.conrelid = 'finance.offsets'::regclass
     AND c.conname = 'offsets_sale_company_fkey' AND c.contype = 'f';
  IF def IS NULL THEN
    ALTER TABLE finance.offsets ADD CONSTRAINT offsets_sale_company_fkey
      FOREIGN KEY (sale_id, company_id) REFERENCES finance.sales (id, company_id) NOT VALID;
  ELSIF def NOT LIKE 'FOREIGN KEY (sale_id, company_id) REFERENCES %sales(id, company_id)%' THEN
    RAISE EXCEPTION 'finance.offsets_sale_company_fkey exists with another definition: %', def;
  END IF;
END $$;

ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_sale_company_fkey;
