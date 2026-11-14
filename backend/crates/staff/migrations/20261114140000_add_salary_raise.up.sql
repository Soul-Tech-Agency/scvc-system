SET LOCAL lock_timeout = '5s';

-- A raise that applies from a reference month: a launch whose amount change finance has
-- not answered yet keeps the new amount here (#74 S3, ADR 0015 Change 1).
ALTER TABLE staff.salary_launches
  ADD COLUMN pending_amount   BIGINT NULL,
  ADD COLUMN amount_change_id UUID   NULL,
  ADD CONSTRAINT salary_launches_pending_pair_check
    CHECK ((pending_amount IS NULL) = (amount_change_id IS NULL)),
  ADD CONSTRAINT salary_launches_pending_amount_check
    CHECK (pending_amount IS NULL OR (pending_amount > 0 AND pending_amount <= 10000000000000));

-- The history is keyed with the company so that a row can never name an employee of
-- another company (Database Architect, D1).
ALTER TABLE staff.employee_salaries
  ADD CONSTRAINT employee_salaries_employee_company_key UNIQUE (employee_id, company_id);

-- The amount that applied before a raise, for the reference months before its start.
CREATE TABLE staff.employee_salary_history (
  employee_id           UUID        NOT NULL,
  company_id            UUID        NOT NULL,
  until_reference_month DATE        NOT NULL,
  amount                BIGINT      NOT NULL,
  created_at            TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (employee_id, until_reference_month),
  CONSTRAINT employee_salary_history_salary_fkey
    FOREIGN KEY (employee_id, company_id)
    REFERENCES staff.employee_salaries (employee_id, company_id),
  CONSTRAINT employee_salary_history_month_check
    CHECK (until_reference_month = date_trunc('month', until_reference_month)::date),
  CONSTRAINT employee_salary_history_amount_check
    CHECK (amount > 0 AND amount <= 10000000000000)
);
CREATE INDEX employee_salary_history_company_idx ON staff.employee_salary_history (company_id);
