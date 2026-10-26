SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.employee_payments (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  employee_id     UUID NOT NULL,
  kind            TEXT NOT NULL CHECK (kind IN ('salary', 'daily_wage', 'advance', 'overtime', 'vacation',
                                                'thirteenth_salary', 'termination', 'bonus', 'other')),
  reference_month DATE NOT NULL CHECK (reference_month = date_trunc('month', reference_month)::date),
  amount          BIGINT NOT NULL CHECK (amount > 0),
  half_days       SMALLINT CHECK (half_days BETWEEN 1 AND 62),
  due_on          DATE NOT NULL,
  category_id     UUID NOT NULL REFERENCES finance.categories (id),
  notes           TEXT,
  status          TEXT NOT NULL CHECK (status IN ('registered', 'canceled')),
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT employee_payments_half_days_kind_check CHECK ((kind = 'daily_wage') = (half_days IS NOT NULL))
);

CREATE INDEX employee_payments_employee_month_idx
  ON finance.employee_payments (company_id, employee_id, reference_month);

ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
             'brokerage', 'monthly_withholding', 'employee_payment')
);
