SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.shareholder_farms) THEN
    RAISE EXCEPTION 'a farm has its sócio chosen: undoing would lose it';
  END IF;
END $$;

DROP TABLE finance.shareholder_farms;
