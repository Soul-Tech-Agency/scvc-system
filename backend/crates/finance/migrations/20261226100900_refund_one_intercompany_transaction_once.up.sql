SET LOCAL lock_timeout = '5s';

CREATE UNIQUE INDEX intercompany_refunds_transaction_live_key
  ON finance.intercompany_refunds (account_transaction_id)
  WHERE reversed_at IS NULL;
