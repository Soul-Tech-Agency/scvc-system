SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_index i
                  WHERE i.indexrelid = to_regclass('finance.titles_origin_live_key')
                    AND i.indisunique AND i.indisvalid) THEN
    RAISE EXCEPTION 'finance.titles: titles_origin_live_key is missing; apply add_titles_origin_live_key first';
  END IF;
END $$;

DROP INDEX finance.titles_origin_active_key;
