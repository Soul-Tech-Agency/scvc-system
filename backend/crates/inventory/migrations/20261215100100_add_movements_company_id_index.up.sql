-- no-transaction
CREATE UNIQUE INDEX CONCURRENTLY IF NOT EXISTS movements_company_id_id_key
  ON inventory.movements (company_id, id);
