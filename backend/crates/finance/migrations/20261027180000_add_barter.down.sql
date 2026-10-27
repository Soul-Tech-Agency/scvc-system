SET LOCAL lock_timeout = '5s';

DELETE FROM finance.settlements WHERE kind = 'offset';

DROP INDEX finance.settlements_offset_idx;

ALTER TABLE finance.settlements
  DROP CONSTRAINT settlements_kind_check,
  ALTER COLUMN account_id SET NOT NULL,
  DROP COLUMN offset_id,
  DROP COLUMN kind;

DROP TABLE finance.offsets;
DROP TABLE finance.barter_purchases;
