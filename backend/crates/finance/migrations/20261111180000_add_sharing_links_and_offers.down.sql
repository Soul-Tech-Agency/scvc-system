SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.sharing_links, finance.account_offers IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.sharing_links) OR EXISTS (SELECT 1 FROM finance.account_offers) THEN
    RAISE EXCEPTION 'sharing links or account offers exist: finance (ADR 0025 S1-A) cannot be reverted';
  END IF;
END $$;

DROP TABLE finance.account_offers;
DROP TABLE finance.sharing_links;
ALTER TABLE finance.accounts DROP CONSTRAINT accounts_id_company_key;
