SET LOCAL lock_timeout = '5s';

CREATE TRIGGER month_closes_append_only
  BEFORE UPDATE OR DELETE ON finance.month_closes
  FOR EACH ROW EXECUTE FUNCTION finance.close_append_only();

CREATE TRIGGER month_closes_append_only_truncate
  BEFORE TRUNCATE ON finance.month_closes
  FOR EACH STATEMENT EXECUTE FUNCTION finance.close_append_only();
