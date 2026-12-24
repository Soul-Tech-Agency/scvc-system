SET LOCAL lock_timeout = '5s';

ALTER TABLE printable_forms.logos
  ADD COLUMN name TEXT NULL
    CONSTRAINT logos_name_check CHECK (name IS NULL OR btrim(name) <> ''),
  ADD COLUMN purpose TEXT NULL
    CONSTRAINT logos_purpose_check CHECK (purpose IN ('logo', 'image'));

ALTER TABLE printable_forms.template_versions
  ADD COLUMN edited_by_assistant BOOLEAN NOT NULL DEFAULT false;

CREATE FUNCTION printable_forms.image_in_use(the_company_id UUID, the_image_id UUID)
RETURNS BOOLEAN LANGUAGE sql STABLE AS $$
  SELECT EXISTS (
    SELECT 1 FROM printable_forms.template_versions v
    WHERE v.company_id = the_company_id
      AND strpos(v.definition::text, the_image_id::text) > 0
  )
$$;

CREATE OR REPLACE FUNCTION printable_forms.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'TRUNCATE' THEN
    RAISE EXCEPTION 'printable_forms.%: TRUNCATE is not allowed', TG_TABLE_NAME
      USING ERRCODE = 'restrict_violation';
  END IF;

  IF TG_OP = 'DELETE' THEN
    IF coalesce(current_setting('printable_forms.purging_company', true), '')
       = OLD.company_id::text || ':' || txid_current()::text THEN
      RETURN OLD;
    END IF;
    IF TG_TABLE_NAME = 'templates' THEN
      RETURN OLD;
    END IF;
    IF TG_TABLE_NAME = 'template_versions' THEN
      IF OLD.status = 'draft' THEN
        RETURN OLD;
      END IF;
    END IF;
    IF TG_TABLE_NAME = 'logos' THEN
      IF current_setting('transaction_isolation') = 'read committed'
         AND coalesce(current_setting('printable_forms.deleting_logo', true), '')
             = OLD.company_id::text || ':' || OLD.id::text || ':' || txid_current()::text
         AND NOT printable_forms.image_in_use(OLD.company_id, OLD.id) THEN
        RETURN OLD;
      END IF;
    END IF;
    RAISE EXCEPTION 'printable_forms.%: DELETE is not allowed', TG_TABLE_NAME
      USING ERRCODE = 'restrict_violation';
  END IF;

  IF TG_TABLE_NAME = 'templates' THEN
    IF NEW.id IS DISTINCT FROM OLD.id
       OR NEW.company_id IS DISTINCT FROM OLD.company_id
       OR NEW.kind IS DISTINCT FROM OLD.kind
       OR (NEW.copied_from_id IS DISTINCT FROM OLD.copied_from_id AND NEW.copied_from_id IS NOT NULL) THEN
      RAISE EXCEPTION 'printable_forms.templates: id, company_id, kind and copied_from_id never change'
        USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
  END IF;

  IF TG_TABLE_NAME = 'template_versions' THEN
    IF OLD.status = 'published'
       OR NEW.company_id IS DISTINCT FROM OLD.company_id
       OR NEW.template_id IS DISTINCT FROM OLD.template_id
       OR NEW.number IS DISTINCT FROM OLD.number THEN
      RAISE EXCEPTION 'printable_forms.template_versions: a published version and the key never change'
        USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
  END IF;

  IF TG_TABLE_NAME = 'form_counters' THEN
    IF NEW.company_id IS DISTINCT FROM OLD.company_id
       OR NEW.template_id IS DISTINCT FROM OLD.template_id
       OR NEW.last_number IS DISTINCT FROM OLD.last_number + 1 THEN
      RAISE EXCEPTION 'printable_forms.form_counters: a counter only moves to the next number'
        USING ERRCODE = 'restrict_violation';
    END IF;
    RETURN NEW;
  END IF;

  RAISE EXCEPTION 'printable_forms.%: UPDATE is not allowed', TG_TABLE_NAME
    USING ERRCODE = 'restrict_violation';
END $$;
