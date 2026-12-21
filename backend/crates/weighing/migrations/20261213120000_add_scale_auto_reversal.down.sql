SET LOCAL lock_timeout = '5s';

DROP TABLE weighing.scale_auto_reversal_summaries;

ALTER TABLE weighing.scales
  DROP COLUMN auto_cap_notified_at;

ALTER TABLE weighing.ticket_scale_removals
  DROP COLUMN notified_at,
  DROP COLUMN links_checked_at,
  DROP COLUMN links;
