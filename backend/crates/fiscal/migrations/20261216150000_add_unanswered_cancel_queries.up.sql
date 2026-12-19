SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.issued_invoices
  ADD COLUMN IF NOT EXISTS unanswered_cancel_failed_queries INTEGER NOT NULL DEFAULT 0,
  ADD COLUMN IF NOT EXISTS unanswered_cancel_queried_at TIMESTAMPTZ;
