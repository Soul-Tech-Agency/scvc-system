SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases
  ADD COLUMN producer_note TEXT,
  ADD CONSTRAINT purchases_producer_note_check
    CHECK (producer_note IN ('with_note', 'without_note')) NOT VALID;
