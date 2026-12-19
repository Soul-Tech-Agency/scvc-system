SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM weighing.scales WHERE kind = 'manual')
     OR EXISTS (SELECT 1 FROM weighing.manual_ticket_counters) THEN
    RAISE EXCEPTION 'manual tickets exist: roll forward';
  END IF;
END $$;

DROP TABLE weighing.manual_tickets;
DROP TABLE weighing.manual_ticket_counters;
DROP INDEX weighing.scales_manual_key;

ALTER TABLE weighing.scales
  DROP CONSTRAINT scales_kind_check,
  DROP COLUMN kind;
