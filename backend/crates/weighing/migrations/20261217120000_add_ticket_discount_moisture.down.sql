SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM weighing.ticket_discounts WHERE moisture IS NOT NULL) THEN
    RAISE EXCEPTION 'moisture snapshots are set: roll forward';
  END IF;
END
$$;

ALTER TABLE weighing.ticket_discounts DROP COLUMN moisture;
