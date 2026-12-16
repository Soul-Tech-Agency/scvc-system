SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements DROP CONSTRAINT IF EXISTS movements_company_id_id_key;
