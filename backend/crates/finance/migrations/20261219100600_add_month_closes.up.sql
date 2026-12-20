SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.month_closes (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  month         DATE NOT NULL CHECK (month = date_trunc('month', month)::date),
  closed_by     UUID NOT NULL,
  closed_at     TIMESTAMPTZ NOT NULL,
  close_cause   TEXT NOT NULL CHECK (close_cause IN ('last_account', 'manual')),
  reopened_by   UUID,
  reopened_at   TIMESTAMPTZ,
  reopen_reason TEXT CHECK (reopen_reason IS NULL OR char_length(reopen_reason) BETWEEN 10 AND 200),
  reopen_cause  TEXT CHECK (reopen_cause IN ('account_reopen', 'month_reopen')),
  CONSTRAINT month_closes_reopen_check CHECK (
    (reopened_by IS NULL) = (reopened_at IS NULL)
    AND (reopened_at IS NULL) = (reopen_reason IS NULL)
    AND (reopen_reason IS NULL) = (reopen_cause IS NULL)
  ),
  CONSTRAINT month_closes_company_id_key UNIQUE (company_id, id)
);

CREATE UNIQUE INDEX month_closes_live_key
  ON finance.month_closes (company_id, month) WHERE reopened_at IS NULL;

CREATE INDEX month_closes_company_month_idx ON finance.month_closes (company_id, month);
