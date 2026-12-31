-- Loses when each mark changed: every ticket goes back to reading the mark its code has now.
SET LOCAL lock_timeout = '5s';

DROP TABLE weighing.discount_moisture_changes;
