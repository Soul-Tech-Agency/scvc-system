SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_scale_changes
  DROP COLUMN links_checked_at;

ALTER TABLE weighing.ticket_stock
  DROP COLUMN ever_posted;
