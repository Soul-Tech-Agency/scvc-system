SET LOCAL lock_timeout = '5s';

CREATE OR REPLACE FUNCTION finance.accounts_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_from date;
  v_to date;
  v_month date;
  v_closed date;
BEGIN
  IF TG_OP = 'UPDATE'
     AND OLD.opening_balance IS NOT DISTINCT FROM NEW.opening_balance
     AND OLD.opening_on IS NOT DISTINCT FROM NEW.opening_on THEN
    RETURN NEW;
  END IF;
  v_from := date_trunc('month', NEW.opening_on)::date;
  IF TG_OP = 'UPDATE' THEN
    v_from := least(v_from, date_trunc('month', OLD.opening_on)::date);
  END IF;
  v_to := greatest(v_from, date_trunc('month', (now() AT TIME ZONE 'America/Sao_Paulo'))::date);
  v_month := v_from;
  WHILE v_month <= v_to LOOP
    PERFORM pg_advisory_xact_lock_shared(
      hashtextextended(finance.period_key(NEW.company_id, v_month), 0));
    v_month := (v_month + interval '1 month')::date;
  END LOOP;
  IF TG_OP = 'UPDATE' THEN
    SELECT max(month) INTO v_closed
    FROM finance.account_period_closes
    WHERE company_id = OLD.company_id AND account_id = OLD.id AND reopened_at IS NULL;
    IF v_closed IS NOT NULL THEN
      RAISE EXCEPTION USING
        ERRCODE = 'SC001',
        MESSAGE = 'period_closed',
        DETAIL = 'account:' || OLD.id::text || ':' || to_char(v_closed, 'YYYY-MM');
    END IF;
  END IF;
  SELECT max(month) INTO v_closed
  FROM finance.month_closes
  WHERE company_id = NEW.company_id AND month >= v_from AND reopened_at IS NULL;
  IF v_closed IS NOT NULL THEN
    RAISE EXCEPTION USING
      ERRCODE = 'SC001',
      MESSAGE = 'period_closed',
      DETAIL = 'month:' || to_char(v_closed, 'YYYY-MM');
  END IF;
  RETURN NEW;
END
$$;

DROP TRIGGER IF EXISTS accounts_period_guard ON finance.accounts;

CREATE TRIGGER accounts_period_guard
  BEFORE INSERT OR UPDATE OF opening_balance, opening_on ON finance.accounts
  FOR EACH ROW EXECUTE FUNCTION finance.accounts_period_guard();
