SET LOCAL lock_timeout = '5s';

CREATE TABLE staff.employees (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  partner_id    UUID NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('registered', 'day_laborer')),
  user_id       UUID,
  job_title     TEXT NOT NULL,
  admitted_on   DATE NOT NULL,
  terminated_on DATE,
  notes         TEXT,
  version       BIGINT NOT NULL CHECK (version > 0),
  created_at    TIMESTAMPTZ NOT NULL,
  deleted_at    TIMESTAMPTZ,
  CONSTRAINT employees_terminated_on_check CHECK (terminated_on IS NULL OR terminated_on >= admitted_on)
);

CREATE UNIQUE INDEX employees_partner_key ON staff.employees (company_id, partner_id)
  WHERE deleted_at IS NULL AND terminated_on IS NULL;
CREATE UNIQUE INDEX employees_user_key ON staff.employees (company_id, user_id)
  WHERE deleted_at IS NULL AND terminated_on IS NULL AND user_id IS NOT NULL;
CREATE INDEX employees_company_idx ON staff.employees (company_id, admitted_on DESC, id DESC)
  WHERE deleted_at IS NULL;
CREATE INDEX employees_partner_idx ON staff.employees (company_id, partner_id);
CREATE INDEX employees_user_idx ON staff.employees (company_id, user_id)
  WHERE user_id IS NOT NULL AND deleted_at IS NULL;

CREATE TABLE staff.time_punches (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  employee_id UUID NOT NULL REFERENCES staff.employees (id),
  punched_at  TIMESTAMPTZ NOT NULL,
  origin      TEXT NOT NULL CHECK (origin IN ('employee', 'manager')),
  disregarded BOOLEAN NOT NULL DEFAULT false,
  version     BIGINT NOT NULL CHECK (version > 0),
  created_at  TIMESTAMPTZ NOT NULL
);

CREATE INDEX time_punches_employee_idx ON staff.time_punches (company_id, employee_id, punched_at);
CREATE INDEX time_punches_company_idx ON staff.time_punches (company_id, punched_at, id);

CREATE TABLE staff.time_punch_adjustments (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  punch_id    UUID NOT NULL REFERENCES staff.time_punches (id) ON DELETE CASCADE,
  kind        TEXT NOT NULL CHECK (kind IN ('add', 'change', 'disregard')),
  before      TIMESTAMPTZ,
  after       TIMESTAMPTZ,
  reason      TEXT NOT NULL,
  adjusted_by UUID NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT time_punch_adjustments_times_check CHECK (
    (kind = 'add' AND before IS NULL AND after IS NOT NULL)
    OR (kind = 'change' AND before IS NOT NULL AND after IS NOT NULL)
    OR (kind = 'disregard' AND before IS NULL AND after IS NULL)
  )
);

CREATE INDEX time_punch_adjustments_punch_idx ON staff.time_punch_adjustments (punch_id);
CREATE INDEX time_punch_adjustments_company_idx ON staff.time_punch_adjustments (company_id);

CREATE TABLE staff.time_sheet_closings (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  employee_id   UUID NOT NULL REFERENCES staff.employees (id),
  month         DATE NOT NULL CHECK (EXTRACT(DAY FROM month) = 1),
  signed_on     DATE NOT NULL,
  closed_by     UUID NOT NULL,
  created_at    TIMESTAMPTZ NOT NULL,
  reopened_at   TIMESTAMPTZ,
  reopened_by   UUID,
  reopen_reason TEXT,
  CONSTRAINT time_sheet_closings_reopen_check CHECK (
    (reopened_at IS NULL) = (reopened_by IS NULL)
    AND (reopened_at IS NULL) = (reopen_reason IS NULL)
  )
);

CREATE UNIQUE INDEX time_sheet_closings_month_key ON staff.time_sheet_closings (employee_id, month)
  WHERE reopened_at IS NULL;
CREATE INDEX time_sheet_closings_company_idx ON staff.time_sheet_closings (company_id, employee_id, month);

CREATE TABLE staff.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
