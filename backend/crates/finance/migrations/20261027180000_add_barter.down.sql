SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.offsets) THEN
    RAISE EXCEPTION 'finance.offsets has offsets: the barter migration cannot be reverted';
  END IF;
  IF EXISTS (SELECT 1 FROM finance.barter_purchases) THEN
    RAISE EXCEPTION 'finance.barter_purchases has rows: the barter migration cannot be reverted';
  END IF;
END $$;

DROP INDEX finance.settlements_offset_idx;

ALTER TABLE finance.settlements
  DROP CONSTRAINT settlements_kind_check,
  ALTER COLUMN account_id SET NOT NULL,
  DROP COLUMN offset_id,
  DROP COLUMN kind;

DROP TABLE finance.offsets;
DROP TABLE finance.barter_purchases;
