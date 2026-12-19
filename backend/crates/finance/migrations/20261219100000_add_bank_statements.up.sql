SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.account_close_settings (
  account_id        UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  statement_mode    TEXT NOT NULL CHECK (statement_mode IN ('with_statement', 'without_statement')),
  first_close_month DATE CHECK (first_close_month = date_trunc('month', first_close_month)::date),
  version           BIGINT NOT NULL DEFAULT 0,
  updated_by        UUID NOT NULL,
  updated_at        TIMESTAMPTZ NOT NULL,
  CONSTRAINT account_close_settings_account_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id) ON DELETE CASCADE
);

CREATE TABLE finance.bank_statement_files (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  content    BYTEA NOT NULL,
  sha256     BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
  size_bytes INTEGER NOT NULL CHECK (size_bytes BETWEEN 1 AND 2097152),
  CONSTRAINT bank_statement_files_size_check CHECK (octet_length(content) = size_bytes),
  CONSTRAINT bank_statement_files_company_id_key UNIQUE (company_id, id)
) WITH (autovacuum_vacuum_scale_factor = 0.05);

CREATE TABLE finance.bank_statements (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  account_id        UUID NOT NULL,
  month             DATE NOT NULL CHECK (month = date_trunc('month', month)::date),
  format            TEXT NOT NULL CHECK (format IN ('ofx')),
  file_id           UUID NOT NULL,
  period_start      DATE NOT NULL,
  period_end        DATE NOT NULL,
  ledger_balance    BIGINT,
  ledger_balance_on DATE,
  typed_balance     BIGINT,
  typed_by          UUID,
  typed_at          TIMESTAMPTZ,
  line_count_file   INTEGER NOT NULL CHECK (line_count_file >= 0),
  uploaded_by       UUID NOT NULL,
  uploaded_at       TIMESTAMPTZ NOT NULL,
  retain_until      DATE NOT NULL,
  version           BIGINT NOT NULL DEFAULT 0,
  CONSTRAINT bank_statements_period_check CHECK (period_start <= period_end),
  CONSTRAINT bank_statements_ledger_check
    CHECK ((ledger_balance IS NULL) = (ledger_balance_on IS NULL)),
  CONSTRAINT bank_statements_typed_check
    CHECK ((typed_balance IS NULL) = (typed_by IS NULL) AND (typed_by IS NULL) = (typed_at IS NULL)),
  CONSTRAINT bank_statements_account_month_key UNIQUE (account_id, month),
  CONSTRAINT bank_statements_file_id_key UNIQUE (file_id),
  CONSTRAINT bank_statements_company_id_key UNIQUE (company_id, id),
  CONSTRAINT bank_statements_file_fkey FOREIGN KEY (company_id, file_id)
    REFERENCES finance.bank_statement_files (company_id, id),
  CONSTRAINT bank_statements_account_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id)
);

CREATE INDEX bank_statements_retain_until_idx ON finance.bank_statements (retain_until);

CREATE TABLE finance.bank_statement_lines (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  statement_id UUID NOT NULL,
  position     INTEGER NOT NULL CHECK (position >= 0),
  posted_on    DATE NOT NULL,
  amount       BIGINT NOT NULL CHECK (amount <> 0),
  fitid        TEXT NOT NULL CHECK (char_length(fitid) BETWEEN 1 AND 255),
  memo         TEXT NOT NULL CHECK (char_length(memo) <= 255),
  CONSTRAINT bank_statement_lines_company_id_key UNIQUE (company_id, id),
  CONSTRAINT bank_statement_lines_statement_fkey FOREIGN KEY (company_id, statement_id)
    REFERENCES finance.bank_statements (company_id, id) ON DELETE CASCADE
) WITH (autovacuum_vacuum_scale_factor = 0.05);

CREATE INDEX bank_statement_lines_statement_amount_idx
  ON finance.bank_statement_lines (statement_id, amount);

CREATE TABLE finance.statement_matches (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  statement_id UUID NOT NULL,
  account_id   UUID NOT NULL,
  month        DATE NOT NULL CHECK (month = date_trunc('month', month)::date),
  created_by   UUID NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT statement_matches_company_id_key UNIQUE (company_id, id),
  CONSTRAINT statement_matches_statement_fkey FOREIGN KEY (company_id, statement_id)
    REFERENCES finance.bank_statements (company_id, id) ON DELETE CASCADE,
  CONSTRAINT statement_matches_account_fkey FOREIGN KEY (account_id, company_id)
    REFERENCES finance.accounts (id, company_id)
);

CREATE INDEX statement_matches_statement_idx ON finance.statement_matches (statement_id);
CREATE INDEX statement_matches_account_idx ON finance.statement_matches (account_id);

CREATE TABLE finance.statement_match_lines (
  match_id   UUID NOT NULL,
  line_id    UUID NOT NULL,
  company_id UUID NOT NULL,
  PRIMARY KEY (match_id, line_id),
  CONSTRAINT statement_match_lines_line_key UNIQUE (line_id),
  CONSTRAINT statement_match_lines_match_fkey FOREIGN KEY (company_id, match_id)
    REFERENCES finance.statement_matches (company_id, id) ON DELETE CASCADE,
  CONSTRAINT statement_match_lines_line_fkey FOREIGN KEY (company_id, line_id)
    REFERENCES finance.bank_statement_lines (company_id, id) ON DELETE CASCADE
);

CREATE TABLE finance.statement_match_transactions (
  match_id       UUID NOT NULL,
  transaction_id UUID NOT NULL,
  company_id     UUID NOT NULL,
  PRIMARY KEY (match_id, transaction_id),
  CONSTRAINT statement_match_transactions_transaction_key UNIQUE (transaction_id),
  CONSTRAINT statement_match_transactions_match_fkey FOREIGN KEY (company_id, match_id)
    REFERENCES finance.statement_matches (company_id, id) ON DELETE CASCADE
);

CREATE TABLE finance.statement_auto_exclusions (
  statement_id   UUID NOT NULL,
  line_id        UUID NOT NULL,
  transaction_id UUID NOT NULL,
  company_id     UUID NOT NULL,
  created_by     UUID NOT NULL,
  created_at     TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (line_id, transaction_id),
  CONSTRAINT statement_auto_exclusions_statement_fkey FOREIGN KEY (company_id, statement_id)
    REFERENCES finance.bank_statements (company_id, id) ON DELETE CASCADE,
  CONSTRAINT statement_auto_exclusions_line_fkey FOREIGN KEY (company_id, line_id)
    REFERENCES finance.bank_statement_lines (company_id, id) ON DELETE CASCADE
);

CREATE INDEX statement_auto_exclusions_statement_idx
  ON finance.statement_auto_exclusions (statement_id);
CREATE INDEX statement_auto_exclusions_transaction_idx
  ON finance.statement_auto_exclusions (transaction_id);
