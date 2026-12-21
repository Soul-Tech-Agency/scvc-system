SET LOCAL lock_timeout = '5s';

CREATE FUNCTION finance.check_transaction_period(
  p_company_id uuid, p_account_id uuid, p_occurred_on date
) RETURNS void
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  v_month CONSTANT date := date_trunc('month', p_occurred_on)::date;
BEGIN
  PERFORM pg_advisory_xact_lock_shared(
    hashtextextended(finance.period_key(p_company_id, v_month), 0));
  PERFORM 1 FROM finance.accounts WHERE id = p_account_id AND company_id = p_company_id FOR SHARE;
  IF EXISTS (
    SELECT 1 FROM finance.account_period_closes
    WHERE company_id = p_company_id AND account_id = p_account_id AND month >= v_month
      AND reopened_at IS NULL
  ) THEN
    RAISE EXCEPTION USING
      ERRCODE = 'SC001',
      MESSAGE = 'period_closed',
      DETAIL = 'account:' || p_account_id::text || ':' || to_char(v_month, 'YYYY-MM');
  END IF;
END
$$;

CREATE FUNCTION finance.transactions_period_guard() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'period_guard', DETAIL = TG_TABLE_NAME;
  END IF;
  IF TG_OP = 'DELETE'
     AND current_setting('finance.purging_company', true)
           = OLD.company_id::text || ':' || txid_current()::text THEN
    RETURN OLD;
  END IF;
  IF TG_OP = 'UPDATE'
     AND OLD.account_id IS NOT DISTINCT FROM NEW.account_id
     AND OLD.direction IS NOT DISTINCT FROM NEW.direction
     AND OLD.amount IS NOT DISTINCT FROM NEW.amount
     AND OLD.occurred_on IS NOT DISTINCT FROM NEW.occurred_on
     AND OLD.deleted_at IS NOT DISTINCT FROM NEW.deleted_at
     AND OLD.category_id IS NOT DISTINCT FROM NEW.category_id
     AND OLD.planting_id IS NOT DISTINCT FROM NEW.planting_id
     AND OLD.origin IS NOT DISTINCT FROM NEW.origin
     AND OLD.origin_id IS NOT DISTINCT FROM NEW.origin_id
     AND OLD.company_id IS NOT DISTINCT FROM NEW.company_id THEN
    RETURN NEW;
  END IF;
  IF TG_OP IN ('UPDATE', 'DELETE') THEN
    PERFORM finance.check_transaction_period(OLD.company_id, OLD.account_id, OLD.occurred_on);
  END IF;
  IF TG_OP IN ('INSERT', 'UPDATE') THEN
    PERFORM finance.check_transaction_period(NEW.company_id, NEW.account_id, NEW.occurred_on);
    RETURN NEW;
  END IF;
  RETURN OLD;
END
$$;

CREATE TRIGGER transactions_period_guard
  BEFORE INSERT OR DELETE OR UPDATE OF
    account_id, direction, amount, occurred_on, deleted_at, category_id, planting_id, origin,
    origin_id, company_id
  ON finance.transactions
  FOR EACH ROW EXECUTE FUNCTION finance.transactions_period_guard();

CREATE TRIGGER transactions_period_guard_truncate
  BEFORE TRUNCATE ON finance.transactions
  FOR EACH STATEMENT EXECUTE FUNCTION finance.transactions_period_guard();
