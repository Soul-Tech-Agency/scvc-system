SET LOCAL lock_timeout = '5s';
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM weighing.ticket_corrections WHERE user_id IS NULL) THEN
    RAISE EXCEPTION 'weighing.ticket_corrections has corrections made by the scale, which have no user';
  END IF;
END
$$;
ALTER TABLE weighing.ticket_corrections ALTER COLUMN user_id SET NOT NULL;
ALTER TABLE weighing.tickets DROP COLUMN last_sent_fingerprint;
