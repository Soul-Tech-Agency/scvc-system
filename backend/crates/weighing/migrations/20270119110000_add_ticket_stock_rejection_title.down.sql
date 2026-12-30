SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock DROP COLUMN stock_rejection_title_id;
