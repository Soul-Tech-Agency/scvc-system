SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.purchases WHERE producer_note = 'note_to_come') THEN
    RAISE EXCEPTION 'a purchase waits for its note: the old check would refuse it';
  END IF;
END $$;

ALTER TABLE finance.purchases
  DROP CONSTRAINT purchases_producer_note_check,
  ADD CONSTRAINT purchases_producer_note_check
    CHECK (producer_note IN ('with_note', 'without_note')) NOT VALID;
