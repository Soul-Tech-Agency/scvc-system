SET LOCAL lock_timeout = '5s';

ALTER TABLE staff.employees DROP CONSTRAINT employees_kind_check;
ALTER TABLE staff.employees ADD CONSTRAINT employees_kind_check
  CHECK (kind IN ('registered', 'day_laborer', 'contractor'));

CREATE TABLE staff.employee_salaries (
  employee_id  UUID PRIMARY KEY REFERENCES staff.employees (id),
  company_id   UUID NOT NULL,
  amount       BIGINT NOT NULL,
  due_rule     TEXT NOT NULL,
  pay_day      SMALLINT,
  category_id  UUID NOT NULL,
  starts_month DATE NOT NULL,
  updated_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT employee_salaries_amount_check CHECK (amount > 0 AND amount <= 10000000000000),
  CONSTRAINT employee_salaries_due_rule_check CHECK (due_rule IN ('fifth_business_day', 'fixed_day')),
  CONSTRAINT employee_salaries_pay_day_range_check CHECK (pay_day BETWEEN 1 AND 28),
  CONSTRAINT employee_salaries_pay_day_check CHECK ((due_rule = 'fixed_day') = (pay_day IS NOT NULL)),
  CONSTRAINT employee_salaries_starts_month_check CHECK (starts_month = date_trunc('month', starts_month)::date)
);
CREATE INDEX employee_salaries_company_idx ON staff.employee_salaries (company_id);

CREATE TABLE staff.salary_launches (
  id                      UUID PRIMARY KEY,
  company_id              UUID NOT NULL,
  employee_id             UUID NOT NULL REFERENCES staff.employees (id),
  due_month               DATE NOT NULL,
  reference_month         DATE NOT NULL,
  amount                  BIGINT NOT NULL,
  due_on                  DATE NOT NULL,
  category_id             UUID NOT NULL,
  status                  TEXT NOT NULL,
  rejection_code          TEXT,
  employee_payment_id     UUID,
  title_id                UUID,
  attempts                INT NOT NULL DEFAULT 1,
  last_requested_at       TIMESTAMPTZ NOT NULL,
  withdrawal_requested_at TIMESTAMPTZ,
  version                 BIGINT NOT NULL,
  created_at              TIMESTAMPTZ NOT NULL,
  CONSTRAINT salary_launches_due_month_check CHECK (due_month = date_trunc('month', due_on)::date),
  CONSTRAINT salary_launches_reference_month_check CHECK (reference_month = date_trunc('month', reference_month)::date),
  CONSTRAINT salary_launches_amount_check CHECK (amount > 0),
  CONSTRAINT salary_launches_status_check CHECK (status IN ('requested', 'launched', 'rejected', 'withdrawing', 'withdrawn', 'kept')),
  CONSTRAINT salary_launches_version_check CHECK (version > 0),
  CONSTRAINT salary_launches_rejection_check CHECK (status <> 'rejected' OR rejection_code IS NOT NULL),
  CONSTRAINT salary_launches_payment_check CHECK (status NOT IN ('launched', 'withdrawing', 'kept') OR employee_payment_id IS NOT NULL),
  CONSTRAINT salary_launches_title_check CHECK ((employee_payment_id IS NULL) = (title_id IS NULL))
);
CREATE UNIQUE INDEX salary_launches_month_key
  ON staff.salary_launches (company_id, employee_id, due_month) WHERE status <> 'withdrawn';
CREATE INDEX salary_launches_retry_idx
  ON staff.salary_launches (company_id, status) WHERE status IN ('requested', 'rejected');
CREATE INDEX salary_launches_employee_idx
  ON staff.salary_launches (company_id, employee_id, due_month DESC);
