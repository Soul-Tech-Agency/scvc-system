SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.scales DROP COLUMN open_tickets_reported_at;
