SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_scale_changes ADD COLUMN IF NOT EXISTS notified_at TIMESTAMPTZ;
