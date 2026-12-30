SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock ADD COLUMN stock_rejection_title_id UUID;
