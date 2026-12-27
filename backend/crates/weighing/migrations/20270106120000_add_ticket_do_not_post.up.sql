-- Backlog #150: a scale ticket whose load was already typed by hand is marked
-- "Não lançar" against the exit that took the grain out: a manual movement of
-- inventory or a manual ticket. A marked ticket stays 'skipped', so no version
-- can send it to the stock. No row is marked here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  ADD COLUMN not_posted_at TIMESTAMPTZ,
  ADD COLUMN not_posted_by_user_id UUID,
  ADD COLUMN not_posted_reason TEXT,
  ADD COLUMN covered_by TEXT,
  ADD COLUMN covered_by_id UUID,
  ADD CONSTRAINT ticket_stock_covered_by_check
    CHECK (covered_by IN ('movement', 'manual_ticket')),
  ADD CONSTRAINT ticket_stock_covered_by_itself_check
    CHECK (covered_by_id <> ticket_id),
  ADD CONSTRAINT ticket_stock_not_posted_reason_check
    CHECK (char_length(not_posted_reason) BETWEEN 3 AND 500),
  ADD CONSTRAINT ticket_stock_not_posted_check CHECK (
    num_nonnulls(not_posted_at, not_posted_by_user_id, not_posted_reason,
                 covered_by, covered_by_id) IN (0, 5)),
  ADD CONSTRAINT ticket_stock_not_posted_status_check
    CHECK (not_posted_at IS NULL OR stock_status = 'skipped');
