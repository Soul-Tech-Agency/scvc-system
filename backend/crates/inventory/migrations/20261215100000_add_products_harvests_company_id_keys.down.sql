SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.harvests DROP CONSTRAINT IF EXISTS harvests_company_id_id_key;
ALTER TABLE inventory.products DROP CONSTRAINT IF EXISTS products_company_id_id_key;
