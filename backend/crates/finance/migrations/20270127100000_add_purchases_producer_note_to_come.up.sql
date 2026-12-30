SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.purchases
  DROP CONSTRAINT purchases_producer_note_check,
  ADD CONSTRAINT purchases_producer_note_check
    CHECK (producer_note IN ('with_note', 'note_to_come', 'without_note')) NOT VALID;
