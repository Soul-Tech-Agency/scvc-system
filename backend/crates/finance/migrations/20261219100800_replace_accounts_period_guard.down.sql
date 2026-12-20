SET LOCAL lock_timeout = '5s';

DROP TRIGGER IF EXISTS accounts_period_guard ON finance.accounts;

CREATE OR REPLACE FUNCTION finance.accounts_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_closed date;
BEGIN
  IF OLD.opening_balance IS NOT DISTINCT FROM NEW.opening_balance
     AND OLD.opening_on IS NOT DISTINCT FROM NEW.opening_on THEN
    RETURN NEW;
  END IF;
  PERFORM pg_advisory_xact_lock_shared(hashtextextended(finance.period_key(
    OLD.company_id, date_trunc('month', OLD.opening_on)::date), 0));
  PERFORM pg_advisory_xact_lock_shared(hashtextextended(finance.period_key(
    NEW.company_id, date_trunc('month', NEW.opening_on)::date), 0));
  SELECT max(month) INTO v_closed
  FROM finance.account_period_closes
  WHERE company_id = OLD.company_id AND account_id = OLD.id AND reopened_at IS NULL;
  IF v_closed IS NOT NULL THEN
    RAISE EXCEPTION USING
      ERRCODE = 'SC001',
      MESSAGE = 'period_closed',
      DETAIL = 'account:' || OLD.id::text || ':' || to_char(v_closed, 'YYYY-MM');
  END IF;
  RETURN NEW;
END
$$;

CREATE TRIGGER accounts_period_guard
  BEFORE UPDATE OF opening_balance, opening_on ON finance.accounts
  FOR EACH ROW EXECUTE FUNCTION finance.accounts_period_guard();

DROP FUNCTION IF EXISTS finance.period_company_key(uuid);
