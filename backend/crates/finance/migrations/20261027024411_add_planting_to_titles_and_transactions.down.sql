SET LOCAL lock_timeout = '5s';

DROP INDEX finance.transactions_planting_idx;
DROP INDEX finance.titles_planting_idx;

ALTER TABLE finance.transactions DROP COLUMN planting_id;
ALTER TABLE finance.titles DROP COLUMN planting_id;
