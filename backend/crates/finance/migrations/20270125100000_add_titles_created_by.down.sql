SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE created_by_kind IS NOT NULL) THEN
    RAISE EXCEPTION 'finance.titles: authors are recorded and would be lost';
  END IF;
END $$;

DROP TRIGGER titles_author_guard ON finance.titles;
DROP FUNCTION finance.guard_title_author();
ALTER TABLE finance.titles
    DROP CONSTRAINT titles_created_by_shape,
    DROP CONSTRAINT titles_created_by_kind_check,
    DROP COLUMN created_by,
    DROP COLUMN created_by_kind;
