SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.brokerages IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.brokerages WHERE leftover IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.brokerages: what was decided about a broker who left is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.brokerages DROP COLUMN leftover;
