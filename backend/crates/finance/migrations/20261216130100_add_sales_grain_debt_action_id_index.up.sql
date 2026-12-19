-- no-transaction
CREATE INDEX CONCURRENTLY IF NOT EXISTS sales_grain_debt_action_id_idx
  ON finance.sales (company_id, grain_debt_action_id) WHERE grain_debt_action_id IS NOT NULL;
