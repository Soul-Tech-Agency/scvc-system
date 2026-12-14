SET LOCAL lock_timeout = '5s';

DROP TABLE weighing.ticket_scale_removal_events;

DROP TABLE weighing.ticket_scale_removals;

ALTER TABLE weighing.scales
  DROP CONSTRAINT scales_auto_resolve_enabled_by_check,
  DROP COLUMN auto_resolve_since,
  DROP COLUMN auto_resolve_enabled_by_user_id,
  DROP COLUMN presence_first_accepted_at;

ALTER TABLE weighing.tickets
  DROP COLUMN last_presence_observed_at;
