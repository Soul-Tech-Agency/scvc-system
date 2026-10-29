SET LOCAL lock_timeout = '5s';

DROP TABLE weighing.ticket_scale_removals;

ALTER TABLE weighing.tickets
  DROP COLUMN last_presence_observed_at,
  DROP COLUMN scale_removal_notified_at;
