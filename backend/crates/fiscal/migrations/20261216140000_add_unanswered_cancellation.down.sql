SET LOCAL lock_timeout = '5s';

DROP INDEX IF EXISTS fiscal.issued_invoices_unanswered_cancel_idx;

ALTER TABLE fiscal.issued_invoices
  DROP COLUMN IF EXISTS unanswered_cancel_sent_at,
  DROP COLUMN IF EXISTS unanswered_cancel_reason;
