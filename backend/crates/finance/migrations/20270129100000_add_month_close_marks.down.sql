SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.month_close_marks) THEN
    RAISE EXCEPTION 'finance.month_close_marks has rows; reverting would lose them';
  END IF;
END $$;

DROP TABLE finance.month_close_marks;
