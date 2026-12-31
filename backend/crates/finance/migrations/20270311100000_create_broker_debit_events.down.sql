SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.commission_reversals, finance.broker_debit_events IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.broker_debit_events)
     OR EXISTS (SELECT 1 FROM finance.commission_reversals WHERE had_payment IS NOT NULL) THEN
    RAISE EXCEPTION 'finance: what became of the brokers'' debits, or which reversed commissions had a payment, is recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.commission_reversals DROP COLUMN had_payment;
DROP TABLE finance.broker_debit_events;
