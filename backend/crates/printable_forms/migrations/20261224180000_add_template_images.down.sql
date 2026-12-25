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

DROP FUNCTION printable_forms.image_in_use(UUID, UUID);
ALTER TABLE printable_forms.template_versions DROP COLUMN edited_by_assistant;
ALTER TABLE printable_forms.logos DROP COLUMN purpose, DROP COLUMN name;
