SET LOCAL lock_timeout = '5s';

CREATE FUNCTION finance.period_key(company_id uuid, month date) RETURNS text
LANGUAGE sql STABLE SECURITY INVOKER
SET search_path = pg_catalog, finance
AS $$
  SELECT 'period:' || company_id::text || ':' || to_char(month, 'YYYY-MM')
$$;
