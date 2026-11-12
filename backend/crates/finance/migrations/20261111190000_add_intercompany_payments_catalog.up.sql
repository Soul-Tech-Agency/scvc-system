-- ADR 0025 S1-B (Delta 3b, Delta 4): the payment that writes in two companies. Catalog only: the
-- new table, the settlements column with its FK NOT VALID, and each widened CHECK renamed, added
-- NOT VALID and the old one dropped. Nothing scans a table here; 20261111200000 validates.
-- settlements_kind_check: the payment/offset/intercompany text of the DBA's 2.2 (the credit
-- branch of ADR 0024 is not in this base; whichever merges second adds the other's kind).
SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  name TEXT;
  rel TEXT;
BEGIN
  FOR rel, name IN VALUES
    ('finance.settlements', 'settlements_kind_check'),
    ('finance.transactions', 'transactions_origin_check'),
    ('finance.titles', 'titles_origin_check'),
    ('finance.titles', 'titles_partner_check'),
    ('finance.categories', 'categories_system_key_check')
  LOOP
    IF NOT EXISTS (
      SELECT 1 FROM pg_constraint
      WHERE conrelid = rel::regclass AND conname = name AND contype = 'c'
    ) THEN
      RAISE EXCEPTION '% is missing on % or not a CHECK', name, rel;
    END IF;
  END LOOP;
END $$;

CREATE TABLE finance.intercompany_payments (
  id                   UUID PRIMARY KEY,
  link_id              UUID,
  expense_company_id   UUID,
  settlement_id        UUID,
  payable_title_id     UUID,
  account_company_id   UUID,
  account_id           UUID,
  transaction_id       UUID,
  receivable_title_id  UUID,
  expense_company_name TEXT NOT NULL,
  account_company_name TEXT NOT NULL,
  account_name         TEXT NOT NULL,
  description          TEXT NOT NULL,
  net_amount           BIGINT NOT NULL CHECK (net_amount > 0),
  settled_on           DATE NOT NULL,
  created_by           UUID NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL,
  deleted_at           TIMESTAMPTZ,
  deleted_by           UUID,
  CONSTRAINT intercompany_payments_expense_side CHECK (
    (expense_company_id IS NULL) = (settlement_id IS NULL)
    AND (expense_company_id IS NULL) = (payable_title_id IS NULL)),
  CONSTRAINT intercompany_payments_account_side CHECK (
    (account_company_id IS NULL) = (account_id IS NULL)
    AND (account_company_id IS NULL) = (transaction_id IS NULL)
    AND (account_company_id IS NULL) = (receivable_title_id IS NULL)),
  CONSTRAINT intercompany_payments_one_side CHECK (expense_company_id IS NOT NULL OR account_company_id IS NOT NULL),
  CONSTRAINT intercompany_payments_link CHECK (link_id IS NULL OR (expense_company_id IS NOT NULL AND account_company_id IS NOT NULL)),
  CONSTRAINT intercompany_payments_other CHECK (expense_company_id IS DISTINCT FROM account_company_id),
  CONSTRAINT intercompany_payments_deleted CHECK ((deleted_at IS NULL) = (deleted_by IS NULL))
);
CREATE UNIQUE INDEX intercompany_payments_settlement_uq  ON finance.intercompany_payments (settlement_id)       WHERE settlement_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_transaction_uq ON finance.intercompany_payments (transaction_id)      WHERE transaction_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_payable_uq     ON finance.intercompany_payments (payable_title_id)    WHERE payable_title_id IS NOT NULL;
CREATE UNIQUE INDEX intercompany_payments_receivable_uq  ON finance.intercompany_payments (receivable_title_id) WHERE receivable_title_id IS NOT NULL;
CREATE INDEX intercompany_payments_expense_list ON finance.intercompany_payments (expense_company_id, settled_on DESC, id) WHERE expense_company_id IS NOT NULL;
CREATE INDEX intercompany_payments_account_list ON finance.intercompany_payments (account_company_id, settled_on DESC, id) WHERE account_company_id IS NOT NULL;

ALTER TABLE finance.settlements ADD COLUMN intercompany_payment_id UUID;
ALTER TABLE finance.settlements
  ADD CONSTRAINT settlements_intercompany_payment_fkey FOREIGN KEY (intercompany_payment_id)
  REFERENCES finance.intercompany_payments (id) NOT VALID;

ALTER TABLE finance.settlements RENAME CONSTRAINT settlements_kind_check TO settlements_kind_check_old;
ALTER TABLE finance.settlements ADD CONSTRAINT settlements_kind_check CHECK (
  (kind = 'payment' AND account_id IS NOT NULL AND offset_id IS NULL AND intercompany_payment_id IS NULL)
  OR (kind = 'offset' AND account_id IS NULL AND offset_id IS NOT NULL AND intercompany_payment_id IS NULL
      AND interest = 0 AND discount = 0)
  OR (kind = 'intercompany' AND account_id IS NULL AND offset_id IS NULL AND intercompany_payment_id IS NOT NULL)
) NOT VALID;
ALTER TABLE finance.settlements DROP CONSTRAINT settlements_kind_check_old;

ALTER TABLE finance.transactions RENAME CONSTRAINT transactions_origin_check TO transactions_origin_check_old;
ALTER TABLE finance.transactions ADD CONSTRAINT transactions_origin_check CHECK (
  origin IN ('manual', 'settlement', 'transfer', 'intercompany')
) NOT VALID;
ALTER TABLE finance.transactions DROP CONSTRAINT transactions_origin_check_old;

ALTER TABLE finance.titles RENAME CONSTRAINT titles_origin_check TO titles_origin_check_old;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
             'brokerage', 'monthly_withholding', 'employee_payment',
             'intercompany_receivable', 'intercompany_payable')
) NOT VALID;
ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check_old;

ALTER TABLE finance.titles RENAME CONSTRAINT titles_partner_check TO titles_partner_check_old;
ALTER TABLE finance.titles ADD CONSTRAINT titles_partner_check CHECK (
  partner_id IS NOT NULL
  OR (kind = 'payable' AND origin = 'manual')
  OR origin IN ('intercompany_receivable', 'intercompany_payable')
) NOT VALID;
ALTER TABLE finance.titles DROP CONSTRAINT titles_partner_check_old;

ALTER TABLE finance.categories RENAME CONSTRAINT categories_system_key_check TO categories_system_key_check_old;
ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (
  system_key IN ('grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee',
                 'broker_commission', 'withheld_tax',
                 'intercompany_receivable', 'intercompany_payable')
) NOT VALID;
ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check_old;
