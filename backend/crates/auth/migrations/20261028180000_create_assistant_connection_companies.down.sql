SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
       SELECT 1 FROM auth.assistant_connection_companies
       GROUP BY connection_id HAVING count(*) > 1)
     OR EXISTS (
       SELECT 1 FROM auth.assistant_connections WHERE company_id IS NULL OR scope IS NULL)
     OR EXISTS (
       SELECT 1 FROM auth.assistant_codes WHERE company_id IS NULL OR scope IS NULL)
  THEN
    RAISE EXCEPTION 'assistant connections with several companies or without a mirrored company exist: the down migration would lose consented companies';
  END IF;
END $$;

DROP TABLE auth.assistant_code_companies;
DROP TABLE auth.assistant_connection_companies;
DROP INDEX auth.assistant_connections_replace_idx;
ALTER TABLE auth.assistant_connections DROP COLUMN ever_multi_company;
ALTER TABLE auth.assistant_connections DROP COLUMN redirect_uri;
ALTER TABLE auth.assistant_connections DROP COLUMN revoked_reason;
