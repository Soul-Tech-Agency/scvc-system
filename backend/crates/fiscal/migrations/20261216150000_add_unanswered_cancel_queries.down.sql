SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.issued_invoices
  DROP COLUMN IF EXISTS unanswered_cancel_queried_at,
  DROP COLUMN IF EXISTS unanswered_cancel_failed_queries;
