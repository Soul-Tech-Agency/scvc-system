-- ADR 0048 D4.1 (#126), slice E1: who created each title. No backfill: the titles that exist
-- stay NULL, read as "Autor desconhecido" (user, 2026-12-11).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles
    ADD COLUMN created_by_kind text,
    ADD COLUMN created_by uuid;

ALTER TABLE finance.titles
    ADD CONSTRAINT titles_created_by_kind_check
        CHECK (created_by_kind IS NULL OR created_by_kind IN ('user', 'system', 'integration')) NOT VALID,
    ADD CONSTRAINT titles_created_by_shape
        CHECK ((created_by_kind IS NULL AND created_by IS NULL)
            OR (created_by_kind = 'user' AND created_by IS NOT NULL)
            OR (created_by_kind IN ('system', 'integration') AND created_by IS NULL)) NOT VALID;

CREATE FUNCTION finance.guard_title_author() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.created_by_kind IS DISTINCT FROM OLD.created_by_kind
     OR NEW.created_by IS DISTINCT FROM OLD.created_by
     OR NEW.created_at IS DISTINCT FROM OLD.created_at THEN
    RAISE EXCEPTION 'finance.titles: who created a title, and when, never changes'
      USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END $$;

CREATE TRIGGER titles_author_guard
  BEFORE UPDATE OF created_by_kind, created_by, created_at ON finance.titles
  FOR EACH ROW EXECUTE FUNCTION finance.guard_title_author();
