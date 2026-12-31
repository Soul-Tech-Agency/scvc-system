SET LOCAL lock_timeout = '5s';

CREATE TABLE staff.time_clock_invitations (
  employee_id UUID PRIMARY KEY REFERENCES staff.employees (id),
  company_id  UUID NOT NULL,
  phone       TEXT NOT NULL,
  invited_by  UUID NOT NULL,
  invited_at  TIMESTAMPTZ NOT NULL
);
CREATE INDEX time_clock_invitations_company_idx ON staff.time_clock_invitations (company_id);
