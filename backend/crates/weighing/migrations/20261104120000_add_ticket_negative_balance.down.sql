-- One-way once tickets hold the data: this drops for good the negative
-- balance each posted ticket kept (ADR 0013, D5) and the repost_due flags
-- of the tickets the rollout has not reposted yet (D6); running the up file
-- again flags only the tickets still refused at that moment. Roll forward.
SET LOCAL lock_timeout = '5s';

DROP INDEX weighing.ticket_stock_repost_due_idx;

ALTER TABLE weighing.ticket_stock
  DROP COLUMN repost_due,
  DROP COLUMN negative_balance_harvest_id,
  DROP COLUMN negative_balance_grams;
