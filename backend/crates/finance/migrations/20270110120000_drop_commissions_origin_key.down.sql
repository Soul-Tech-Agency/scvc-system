SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.commissions IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  shared bigint;
BEGIN
  SELECT count(*) INTO shared FROM (
    SELECT 1 FROM finance.commissions
     WHERE status <> 'canceled' AND origin_id IS NOT NULL
     GROUP BY origin, origin_id HAVING count(*) > 1) AS repeated;
  IF shared > 0 THEN
    RAISE EXCEPTION 'finance.commissions: % deliveries have more than one commission not canceled; the down would refuse them', shared;
  END IF;
END $$;

CREATE UNIQUE INDEX commissions_origin_key ON finance.commissions (origin, origin_id)
  WHERE status <> 'canceled' AND origin_id IS NOT NULL;
