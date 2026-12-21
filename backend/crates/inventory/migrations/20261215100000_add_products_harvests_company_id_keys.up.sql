SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM inventory.products GROUP BY company_id, id HAVING count(*) > 1
  ) OR EXISTS (
    SELECT 1 FROM inventory.harvests GROUP BY company_id, id HAVING count(*) > 1
  ) THEN
    RAISE EXCEPTION 'inventory: a (company_id, id) pair repeats; the unique keys were not added';
  END IF;
END $$;

ALTER TABLE inventory.products
  ADD CONSTRAINT products_company_id_id_key UNIQUE (company_id, id);
ALTER TABLE inventory.harvests
  ADD CONSTRAINT harvests_company_id_id_key UNIQUE (company_id, id);
