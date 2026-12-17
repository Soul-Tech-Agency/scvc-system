SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_indexes
                  WHERE schemaname = 'finance' AND indexname = 'titles_origin_active_key') THEN
    RAISE EXCEPTION 'finance.titles: titles_origin_active_key is missing; apply add_titles_reversal_pointer first';
  END IF;
END $$;

DROP INDEX finance.titles_origin_key;
