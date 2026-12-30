SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.scales ADD COLUMN open_tickets_reported_at TIMESTAMPTZ;
