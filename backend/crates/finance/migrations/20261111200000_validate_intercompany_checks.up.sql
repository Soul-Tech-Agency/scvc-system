-- ADR 0025 S1-B, Delta 4 D4.4: the settlements partial index first, then VALIDATE of every CHECK
-- widened by 20261111190000 (SHARE UPDATE EXCLUSIVE: writes go on), then the settlements FK.
-- Run outside busy hours (DBA 5).
SET LOCAL lock_timeout = '5s';

CREATE INDEX settlements_intercompany_payment_idx ON finance.settlements (intercompany_payment_id)
  WHERE intercompany_payment_id IS NOT NULL;

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_partner_check;
ALTER TABLE finance.transactions VALIDATE CONSTRAINT transactions_origin_check;
ALTER TABLE finance.settlements VALIDATE CONSTRAINT settlements_kind_check;
ALTER TABLE finance.categories VALIDATE CONSTRAINT categories_system_key_check;
ALTER TABLE finance.settlements VALIDATE CONSTRAINT settlements_intercompany_payment_fkey;
