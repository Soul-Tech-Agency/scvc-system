SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles
    DROP CONSTRAINT titles_created_by_kind_check,
    DROP CONSTRAINT titles_created_by_shape;

ALTER TABLE finance.titles
    ADD CONSTRAINT titles_created_by_kind_check
        CHECK (created_by_kind IS NULL OR created_by_kind IN ('user', 'assistant', 'system', 'integration')) NOT VALID,
    ADD CONSTRAINT titles_created_by_shape
        CHECK ((created_by_kind IS NULL AND created_by IS NULL)
            OR (created_by_kind IN ('user', 'assistant') AND created_by IS NOT NULL)
            OR (created_by_kind IN ('system', 'integration') AND created_by IS NULL)) NOT VALID;
