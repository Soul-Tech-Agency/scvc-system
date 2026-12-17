SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.titles IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  shared bigint;
BEGIN
  SELECT count(*) INTO shared FROM (
    SELECT 1 FROM finance.titles
     WHERE origin_id IS NOT NULL AND deleted_at IS NULL
     GROUP BY origin, origin_id HAVING count(*) > 1) AS repeated;
  IF shared > 0 THEN
    RAISE EXCEPTION 'finance.titles: % origins have more than one live title; the down would refuse them', shared;
  END IF;
END $$;

CREATE UNIQUE INDEX titles_origin_key ON finance.titles (origin, origin_id)
  WHERE origin_id IS NOT NULL AND deleted_at IS NULL;
