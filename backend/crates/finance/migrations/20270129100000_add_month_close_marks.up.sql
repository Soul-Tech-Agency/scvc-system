SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.month_close_marks (
  id UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  month_close_id UUID NOT NULL REFERENCES finance.month_closes (id),
  month DATE NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('sefaz_cancellation')),
  invoice_id UUID NOT NULL,
  invoice_number BIGINT NULL,
  occurred_at TIMESTAMPTZ NOT NULL,
  UNIQUE (month_close_id, invoice_id)
);

CREATE INDEX month_close_marks_company_month_idx ON finance.month_close_marks (company_id, month);
