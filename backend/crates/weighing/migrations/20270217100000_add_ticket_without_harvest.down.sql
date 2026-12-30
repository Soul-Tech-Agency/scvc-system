SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock DROP COLUMN without_harvest;
