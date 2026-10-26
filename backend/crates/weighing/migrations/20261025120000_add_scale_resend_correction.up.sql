SET LOCAL lock_timeout = '5s';
ALTER TABLE weighing.tickets ADD COLUMN last_sent_fingerprint TEXT;
ALTER TABLE weighing.ticket_corrections ALTER COLUMN user_id DROP NOT NULL;
