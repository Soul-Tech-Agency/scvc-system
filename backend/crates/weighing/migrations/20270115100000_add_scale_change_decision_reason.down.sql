SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_scale_changes
  DROP COLUMN decision_reason;
