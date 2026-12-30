SET LOCAL lock_timeout = '5s';

CREATE FUNCTION finance.month_mark_append_only() RETURNS trigger
LANGUAGE plpgsql VOLATILE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
BEGIN
  IF TG_OP = 'DELETE' AND current_setting('finance.purging_company', true)
       = OLD.company_id::text || ':' || txid_current()::text THEN
    RETURN OLD;
  END IF;
  RAISE EXCEPTION USING ERRCODE = 'SC002', MESSAGE = 'append_only', DETAIL = TG_TABLE_NAME;
END $$;

CREATE TRIGGER month_close_marks_append_only
  BEFORE UPDATE OR DELETE ON finance.month_close_marks
  FOR EACH ROW EXECUTE FUNCTION finance.month_mark_append_only();

CREATE TRIGGER month_close_marks_append_only_truncate
  BEFORE TRUNCATE ON finance.month_close_marks
  FOR EACH STATEMENT EXECUTE FUNCTION finance.month_mark_append_only();
