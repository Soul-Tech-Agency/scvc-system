-- One-way once a ticket is marked: this drops the marks for good, and a marked
-- ticket could then go to the stock and take the grain out twice. Roll forward.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  DROP COLUMN covered_by_id,
  DROP COLUMN covered_by,
  DROP COLUMN not_posted_reason,
  DROP COLUMN not_posted_by_user_id,
  DROP COLUMN not_posted_at;
