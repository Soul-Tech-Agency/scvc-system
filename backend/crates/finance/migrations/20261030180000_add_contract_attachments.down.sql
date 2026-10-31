SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.contract_attachments) THEN
    RAISE EXCEPTION 'finance.contract_attachments has rows: the contract attachments migration cannot be reverted';
  END IF;
END $$;

DROP TABLE finance.contract_attachments;
