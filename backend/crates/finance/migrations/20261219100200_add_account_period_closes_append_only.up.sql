SET LOCAL lock_timeout = '5s';

CREATE FUNCTION finance.close_append_only() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
DECLARE
  reopen_fields CONSTANT text[] := ARRAY['reopened_by', 'reopened_at', 'reopen_reason', 'reopen_cause'];
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
  END IF;
  IF TG_OP = 'DELETE' THEN
    IF current_setting('finance.purging_company', true)
         = OLD.company_id::text || ':' || txid_current()::text THEN
      RETURN OLD;
    END IF;
    RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
  END IF;
  IF OLD.reopened_at IS NULL
     AND NEW.reopened_at IS NOT NULL
     AND (to_jsonb(NEW) - reopen_fields) = (to_jsonb(OLD) - reopen_fields) THEN
    RETURN NEW;
  END IF;
  RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
END
$$;

CREATE TRIGGER account_period_closes_append_only
  BEFORE UPDATE OR DELETE ON finance.account_period_closes
  FOR EACH ROW EXECUTE FUNCTION finance.close_append_only();

CREATE TRIGGER account_period_closes_append_only_truncate
  BEFORE TRUNCATE ON finance.account_period_closes
  FOR EACH STATEMENT EXECUTE FUNCTION finance.close_append_only();
