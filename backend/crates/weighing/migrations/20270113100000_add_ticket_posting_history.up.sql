-- Whether the ticket was ever in the stock (a change made at the scale to one
-- that was always waits for a person), and when the links of a change were last
-- read. NULL: not recorded or not read. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  ADD COLUMN ever_posted BOOLEAN;

ALTER TABLE weighing.ticket_scale_changes
  ADD COLUMN links_checked_at TIMESTAMPTZ;
