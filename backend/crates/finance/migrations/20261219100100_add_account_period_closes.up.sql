SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.account_period_closes (
  id               UUID PRIMARY KEY,
  company_id       UUID NOT NULL,
  account_id       UUID NOT NULL,
  month            DATE NOT NULL CHECK (month = date_trunc('month', month)::date),
  closed_by        UUID NOT NULL,
  closed_at        TIMESTAMPTZ NOT NULL,
  system_balance   BIGINT NOT NULL,
  compared_balance BIGINT NOT NULL,
  compared_source  TEXT NOT NULL CHECK (compared_source IN ('ledger', 'typed', 'counted')),
  statement_id     UUID,
  statement_sha256 BYTEA CHECK (statement_sha256 IS NULL OR octet_length(statement_sha256) = 32),
  matched_lines    INTEGER NOT NULL CHECK (matched_lines >= 0),
  reopened_by      UUID,
  reopened_at      TIMESTAMPTZ,
  reopen_reason    TEXT CHECK (reopen_reason IS NULL OR char_length(reopen_reason) BETWEEN 10 AND 200),
  reopen_cause     TEXT CHECK (reopen_cause IN ('account', 'earlier_account')),
  CONSTRAINT account_period_closes_reopen_check CHECK (
    (reopened_by IS NULL) = (reopened_at IS NULL)
    AND (reopened_at IS NULL) = (reopen_reason IS NULL)
    AND (reopen_reason IS NULL) = (reopen_cause IS NULL)
  ),
  CONSTRAINT account_period_closes_company_id_key UNIQUE (company_id, id),
  CONSTRAINT account_period_closes_account_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id)
);

CREATE UNIQUE INDEX account_period_closes_live_key
  ON finance.account_period_closes (account_id, month) WHERE reopened_at IS NULL;
