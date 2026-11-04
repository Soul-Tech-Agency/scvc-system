SET LOCAL lock_timeout = '5s';

DROP INDEX weighing.ticket_stock_repost_due_idx;

ALTER TABLE weighing.ticket_stock
  DROP COLUMN repost_due,
  DROP COLUMN negative_balance_harvest_id,
  DROP COLUMN negative_balance_grams;
