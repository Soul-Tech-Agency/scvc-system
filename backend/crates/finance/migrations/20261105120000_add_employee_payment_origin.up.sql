SET LOCAL lock_timeout = '5s';

-- ADR 0015 (scheduled salary): which payments the system launched. Every existing row is
-- 'manual' with a NULL origin_id; the CHECKs constrain only the columns added here.
ALTER TABLE finance.employee_payments
  ADD COLUMN origin TEXT NOT NULL DEFAULT 'manual',
  ADD COLUMN origin_id UUID,
  ADD CONSTRAINT employee_payments_origin_kind_check CHECK (origin IN ('manual', 'scheduled_salary')),
  ADD CONSTRAINT employee_payments_origin_check CHECK ((origin = 'manual') = (origin_id IS NULL));

CREATE UNIQUE INDEX employee_payments_origin_key
  ON finance.employee_payments (company_id, origin_id) WHERE origin_id IS NOT NULL;
