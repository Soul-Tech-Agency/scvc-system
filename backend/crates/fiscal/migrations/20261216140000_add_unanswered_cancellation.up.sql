SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.issued_invoices
  ADD COLUMN IF NOT EXISTS unanswered_cancel_reason TEXT,
  ADD COLUMN IF NOT EXISTS unanswered_cancel_sent_at TIMESTAMPTZ;

CREATE INDEX IF NOT EXISTS issued_invoices_unanswered_cancel_idx
  ON fiscal.issued_invoices (unanswered_cancel_sent_at)
  WHERE unanswered_cancel_sent_at IS NOT NULL;
