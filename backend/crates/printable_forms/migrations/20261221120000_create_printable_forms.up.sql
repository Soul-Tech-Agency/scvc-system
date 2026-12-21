SET LOCAL lock_timeout = '5s';

CREATE TABLE printable_forms.templates (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  kind            TEXT NOT NULL
                  CONSTRAINT templates_kind_check CHECK (kind IN ('document', 'form')),
  name            TEXT NOT NULL
                  CONSTRAINT templates_name_check CHECK (btrim(name) <> ''),
  name_key        TEXT NOT NULL,
  archived_at     TIMESTAMPTZ NULL,
  copied_from_id  UUID NULL,
  created_by      UUID NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT templates_company_key UNIQUE (company_id, id),
  CONSTRAINT templates_kind_key UNIQUE (company_id, id, kind),
  CONSTRAINT templates_copied_from_fkey FOREIGN KEY (company_id, copied_from_id)
    REFERENCES printable_forms.templates (company_id, id) ON DELETE SET NULL (copied_from_id)
);

CREATE UNIQUE INDEX templates_name_key
  ON printable_forms.templates (company_id, name_key) WHERE archived_at IS NULL;
CREATE INDEX templates_copied_from_idx
  ON printable_forms.templates (company_id, copied_from_id) WHERE copied_from_id IS NOT NULL;
CREATE INDEX templates_list_idx
  ON printable_forms.templates (company_id, name_key, id);

CREATE TABLE printable_forms.template_versions (
  company_id       UUID NOT NULL,
  template_id      UUID NOT NULL,
  number           INT NOT NULL
                   CONSTRAINT template_versions_number_check CHECK (number >= 1),
  kind             TEXT NOT NULL
                   CONSTRAINT template_versions_kind_check CHECK (kind IN ('document', 'form')),
  status           TEXT NOT NULL
                   CONSTRAINT template_versions_status_check CHECK (status IN ('draft', 'published')),
  definition       JSONB NOT NULL,
  data_source      TEXT GENERATED ALWAYS AS (definition ->> 'data_source') STORED,
  layout_revision  INT NULL,
  published_at     TIMESTAMPTZ NULL,
  published_by     UUID NULL,
  row_version      BIGINT NOT NULL,
  updated_at       TIMESTAMPTZ NOT NULL,
  updated_by       UUID NOT NULL,
  PRIMARY KEY (company_id, template_id, number),
  CONSTRAINT template_versions_definition_check CHECK (
    jsonb_typeof(definition) = 'object'
    AND definition ? 'format'
    AND definition ? 'kind'
    AND definition ->> 'kind' = kind
  ),
  CONSTRAINT template_versions_published_check CHECK (
    (status = 'published') = (layout_revision IS NOT NULL)
    AND (status = 'published') = (published_at IS NOT NULL)
    AND (status = 'published') = (published_by IS NOT NULL)
  ),
  CONSTRAINT template_versions_status_key UNIQUE (company_id, template_id, number, status),
  CONSTRAINT template_versions_template_fkey FOREIGN KEY (company_id, template_id)
    REFERENCES printable_forms.templates (company_id, id),
  CONSTRAINT template_versions_kind_fkey FOREIGN KEY (company_id, template_id, kind)
    REFERENCES printable_forms.templates (company_id, id, kind)
);

CREATE UNIQUE INDEX template_versions_draft_key
  ON printable_forms.template_versions (company_id, template_id) WHERE status = 'draft';

CREATE TABLE printable_forms.logos (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  file_id      UUID NOT NULL,
  media_type   TEXT NOT NULL
               CONSTRAINT logos_media_type_check CHECK (media_type IN ('image/png', 'image/jpeg')),
  width_px     INT NOT NULL,
  height_px    INT NOT NULL,
  size_bytes   INT NOT NULL
               CONSTRAINT logos_size_bytes_check CHECK (size_bytes > 0),
  sha256       BYTEA NOT NULL
               CONSTRAINT logos_sha256_check CHECK (octet_length(sha256) = 32),
  uploaded_by  UUID NOT NULL,
  uploaded_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT logos_company_key UNIQUE (company_id, id)
);

CREATE INDEX logos_list_idx
  ON printable_forms.logos (company_id, uploaded_at DESC, id DESC);

CREATE TABLE printable_forms.form_counters (
  company_id   UUID NOT NULL,
  template_id  UUID NOT NULL,
  last_number  BIGINT NOT NULL
               CONSTRAINT form_counters_last_number_check CHECK (last_number >= 1),
  PRIMARY KEY (company_id, template_id),
  CONSTRAINT form_counters_template_fkey FOREIGN KEY (company_id, template_id)
    REFERENCES printable_forms.templates (company_id, id)
);

CREATE TABLE printable_forms.issued_forms (
  id                       UUID PRIMARY KEY,
  company_id               UUID NOT NULL,
  template_id              UUID NOT NULL,
  template_version         INT NOT NULL,
  template_version_status  TEXT NOT NULL DEFAULT 'published'
                           CONSTRAINT issued_forms_template_version_status_check
                           CHECK (template_version_status = 'published'),
  kind                     TEXT NOT NULL
                           CONSTRAINT issued_forms_kind_check CHECK (kind IN ('document', 'form')),
  data_source              TEXT NULL
                           CONSTRAINT issued_forms_data_source_check CHECK (
                             data_source IN ('none', 'partner', 'purchase_contract', 'sale_contract', 'purchase')
                           ),
  record_id                UUID NULL,
  number                   BIGINT NOT NULL
                           CONSTRAINT issued_forms_number_check CHECK (number >= 1),
  template_name            TEXT NOT NULL
                           CONSTRAINT issued_forms_template_name_check CHECK (btrim(template_name) <> ''),
  field_values             JSONB NOT NULL
                           CONSTRAINT issued_forms_field_values_check CHECK (jsonb_typeof(field_values) = 'object'),
  search_text              TEXT NOT NULL,
  file_id                  UUID NOT NULL,
  file_sha256              BYTEA NOT NULL
                           CONSTRAINT issued_forms_file_sha256_check CHECK (octet_length(file_sha256) = 32),
  file_size                INT NOT NULL
                           CONSTRAINT issued_forms_file_size_check CHECK (file_size > 0),
  page_count               SMALLINT NOT NULL
                           CONSTRAINT issued_forms_page_count_check CHECK (page_count >= 1),
  logo_sha256              BYTEA NULL
                           CONSTRAINT issued_forms_logo_sha256_check CHECK (octet_length(logo_sha256) = 32),
  request_id               UUID NOT NULL,
  duplicated_from_id       UUID NULL,
  issued_by                UUID NOT NULL,
  issued_at                TIMESTAMPTZ NOT NULL,
  CONSTRAINT issued_forms_company_key UNIQUE (company_id, id),
  CONSTRAINT issued_forms_number_key UNIQUE (company_id, template_id, number),
  CONSTRAINT issued_forms_request_key UNIQUE (company_id, request_id),
  CONSTRAINT issued_forms_data_source_kind_check CHECK ((kind = 'document') = (data_source IS NOT NULL)),
  CONSTRAINT issued_forms_record_check CHECK (
    (record_id IS NOT NULL) = (data_source IS NOT NULL AND data_source <> 'none')
  ),
  CONSTRAINT issued_forms_template_fkey FOREIGN KEY (company_id, template_id)
    REFERENCES printable_forms.templates (company_id, id),
  CONSTRAINT issued_forms_version_fkey
    FOREIGN KEY (company_id, template_id, template_version, template_version_status)
    REFERENCES printable_forms.template_versions (company_id, template_id, number, status),
  CONSTRAINT issued_forms_kind_fkey FOREIGN KEY (company_id, template_id, kind)
    REFERENCES printable_forms.templates (company_id, id, kind),
  CONSTRAINT issued_forms_duplicated_from_fkey FOREIGN KEY (company_id, duplicated_from_id)
    REFERENCES printable_forms.issued_forms (company_id, id)
);

CREATE INDEX issued_forms_list_idx
  ON printable_forms.issued_forms (company_id, issued_at DESC, id DESC);
CREATE INDEX issued_forms_template_list_idx
  ON printable_forms.issued_forms (company_id, template_id, issued_at DESC, id DESC);
CREATE INDEX issued_forms_number_idx
  ON printable_forms.issued_forms (company_id, number);
CREATE INDEX issued_forms_duplicated_from_idx
  ON printable_forms.issued_forms (company_id, duplicated_from_id) WHERE duplicated_from_id IS NOT NULL;

CREATE TABLE printable_forms.inbox (
  event_id      UUID NOT NULL,
  subscriber    TEXT NOT NULL,
  processed_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);

CREATE FUNCTION printable_forms.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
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

CREATE TRIGGER templates_guard BEFORE UPDATE OR DELETE ON printable_forms.templates
  FOR EACH ROW EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER template_versions_guard BEFORE UPDATE OR DELETE ON printable_forms.template_versions
  FOR EACH ROW EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER logos_guard BEFORE UPDATE OR DELETE ON printable_forms.logos
  FOR EACH ROW EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER form_counters_guard BEFORE UPDATE OR DELETE ON printable_forms.form_counters
  FOR EACH ROW EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER issued_forms_guard BEFORE UPDATE OR DELETE ON printable_forms.issued_forms
  FOR EACH ROW EXECUTE FUNCTION printable_forms.forbid_change();

CREATE TRIGGER templates_truncate BEFORE TRUNCATE ON printable_forms.templates
  FOR EACH STATEMENT EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER template_versions_truncate BEFORE TRUNCATE ON printable_forms.template_versions
  FOR EACH STATEMENT EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER logos_truncate BEFORE TRUNCATE ON printable_forms.logos
  FOR EACH STATEMENT EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER form_counters_truncate BEFORE TRUNCATE ON printable_forms.form_counters
  FOR EACH STATEMENT EXECUTE FUNCTION printable_forms.forbid_change();
CREATE TRIGGER issued_forms_truncate BEFORE TRUNCATE ON printable_forms.issued_forms
  FOR EACH STATEMENT EXECUTE FUNCTION printable_forms.forbid_change();
