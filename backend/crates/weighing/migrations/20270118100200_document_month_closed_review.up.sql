SET LOCAL lock_timeout = '5s';
COMMENT ON COLUMN weighing.ticket_scale_removals.reasons IS
  'Why the episode is in review; month_closed: the ticket''s month is closed in the financeiro';
COMMENT ON COLUMN weighing.ticket_scale_changes.reasons IS
  'Why the change is in review; month_closed: the ticket''s month is closed in the financeiro';
