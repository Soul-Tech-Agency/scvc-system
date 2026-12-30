SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM finance.titles WHERE created_by_kind = 'assistant') THEN
    RAISE EXCEPTION 'finance.titles: titles by the assistant are recorded and would be lost';
  END IF;
END $$;

ALTER TABLE finance.titles
    DROP CONSTRAINT titles_created_by_kind_check,
    DROP CONSTRAINT titles_created_by_shape;

ALTER TABLE finance.titles
    ADD CONSTRAINT titles_created_by_kind_check
        CHECK (created_by_kind IS NULL OR created_by_kind IN ('user', 'system', 'integration')) NOT VALID,
    ADD CONSTRAINT titles_created_by_shape
        CHECK ((created_by_kind IS NULL AND created_by IS NULL)
            OR (created_by_kind IN ('user') AND created_by IS NOT NULL)
            OR (created_by_kind IN ('system', 'integration') AND created_by IS NULL)) NOT VALID;
