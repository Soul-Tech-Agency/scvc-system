SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.cards) THEN
    RAISE EXCEPTION 'finance.cards holds rows: roll forward';
  END IF;
END $$;
DROP TABLE finance.transaction_cards;
DROP FUNCTION finance.transaction_cards_check();
DROP TABLE finance.cards;
