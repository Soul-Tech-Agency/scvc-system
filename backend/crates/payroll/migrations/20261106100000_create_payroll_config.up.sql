SET LOCAL lock_timeout = '5s';

CREATE FUNCTION payroll.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE'
     AND OLD.company_id::text = coalesce(current_setting('payroll.purging_company', true), '') THEN
    RETURN OLD;
  END IF;
  RAISE EXCEPTION 'payroll.%: % of recorded payroll facts is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END $$;

CREATE FUNCTION payroll.forbid_truncate() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'payroll.%: TRUNCATE is not allowed', TG_TABLE_NAME USING ERRCODE = 'restrict_violation';
END $$;

CREATE FUNCTION payroll.allow_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF (to_jsonb(NEW) - TG_ARGV) IS DISTINCT FROM (to_jsonb(OLD) - TG_ARGV) THEN
    RAISE EXCEPTION 'payroll.%: only % may change', TG_TABLE_NAME, TG_ARGV USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END $$;

CREATE TABLE payroll.documents (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  purpose       TEXT NOT NULL CHECK (purpose IN ('accountant_report', 'import_file')),
  storage_key   TEXT NOT NULL CHECK (storage_key = 'payroll/' || company_id::text || '/' || id::text),
  media_type    TEXT NOT NULL CHECK (btrim(media_type) <> ''),
  size_bytes    BIGINT NOT NULL CHECK (size_bytes > 0),
  sha256        TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  document_date DATE,
  uploaded_by   UUID NOT NULL,
  uploaded_at   TIMESTAMPTZ NOT NULL,
  retain_until  DATE GENERATED ALWAYS AS (
                  (coalesce(document_date, (uploaded_at AT TIME ZONE 'America/Sao_Paulo')::date)
                   + interval '5 years')::date
                ) STORED,
  purged_at     TIMESTAMPTZ,
  CONSTRAINT documents_company_id_id_key UNIQUE (company_id, id)
);
CREATE INDEX documents_retention_idx ON payroll.documents (company_id, retain_until) WHERE purged_at IS NULL;

CREATE TABLE payroll.charge_profiles (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  valid_from           DATE NOT NULL CHECK (valid_from = date_trunc('month', valid_from)::date),
  employer_type        TEXT NOT NULL CHECK (employer_type IN ('rural_individual', 'company')),
  tax_regime           TEXT NOT NULL CHECK (tax_regime IN ('rural_individual', 'simples', 'lucro_presumido', 'lucro_real')),
  fpas                 TEXT NOT NULL CHECK (fpas ~ '^[0-9]{3}$'),
  employer_inss_rate   INT  NOT NULL CHECK (employer_inss_rate BETWEEN 0 AND 10000),
  rat_rate             INT  NOT NULL CHECK (rat_rate BETWEEN 0 AND 10000),
  fap_factor           INT  NOT NULL CHECK (fap_factor BETWEEN 5000 AND 20000),
  fgts_rate            INT  NOT NULL CHECK (fgts_rate BETWEEN 0 AND 10000),
  fgts_rounding        TEXT NOT NULL CHECK (fgts_rounding IN ('truncate', 'half_up')),
  inss_substitution    TEXT CHECK (inss_substitution IN ('funrural')),
  pending_confirmation BOOLEAN NOT NULL,
  confirmed_at         TIMESTAMPTZ,
  confirmed_by         UUID,
  notes                TEXT,
  created_by           UUID NOT NULL,
  created_at           TIMESTAMPTZ NOT NULL,
  superseded_at        TIMESTAMPTZ,
  superseded_by        UUID,
  CONSTRAINT charge_profiles_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT charge_profiles_confirm_check CHECK (
    (confirmed_at IS NULL) = (confirmed_by IS NULL)
    AND pending_confirmation = (confirmed_at IS NULL)),
  CONSTRAINT charge_profiles_supersede_check CHECK ((superseded_at IS NULL) = (superseded_by IS NULL)),
  CONSTRAINT charge_profiles_substitution_check CHECK (
    inss_substitution IS NULL OR (employer_inss_rate = 0 AND rat_rate = 0))
);
CREATE UNIQUE INDEX charge_profiles_month_key ON payroll.charge_profiles (company_id, valid_from)
  WHERE superseded_at IS NULL;

CREATE TABLE payroll.charge_profile_third_parties (
  company_id UUID NOT NULL,
  profile_id UUID NOT NULL,
  entity     TEXT NOT NULL CHECK (entity IN ('salario_educacao', 'incra', 'senai', 'sesi', 'senac', 'sesc', 'sebrae',
                                             'senar', 'sest', 'senat', 'dpc', 'fundo_aeroviario', 'other')),
  rate       INT  NOT NULL CHECK (rate BETWEEN 0 AND 10000),
  PRIMARY KEY (company_id, profile_id, entity),
  CONSTRAINT charge_profile_third_parties_profile_fkey FOREIGN KEY (company_id, profile_id)
    REFERENCES payroll.charge_profiles (company_id, id)
);

CREATE TABLE payroll.rubrics (
  id                   UUID PRIMARY KEY,
  company_id           UUID NOT NULL,
  code                 TEXT NOT NULL CHECK (code ~ '^[0-9A-Za-z.-]{1,12}$'),
  description          TEXT NOT NULL CHECK (btrim(description) <> ''),
  nature               TEXT NOT NULL CHECK (nature IN ('earning', 'deduction', 'informative')),
  in_inss_base         BOOLEAN NOT NULL,
  in_fgts_base         BOOLEAN NOT NULL,
  in_irrf_base         BOOLEAN NOT NULL,
  management_category  TEXT NOT NULL CHECK (management_category IN (
                         'salary', 'overtime', 'dsr', 'vacation', 'vacation_third', 'advance', 'bonus',
                         'employee_inss', 'irrf', 'thirteenth', 'termination', 'night_premium',
                         'hazard_premium', 'commission', 'other')),
  in_provision_average BOOLEAN NOT NULL,
  active               BOOLEAN NOT NULL DEFAULT true,
  version              BIGINT NOT NULL CHECK (version > 0),
  created_at           TIMESTAMPTZ NOT NULL,
  deleted_at           TIMESTAMPTZ,
  CONSTRAINT rubrics_company_id_id_key UNIQUE (company_id, id)
);
CREATE UNIQUE INDEX rubrics_code_key ON payroll.rubrics (company_id, code) WHERE deleted_at IS NULL;

CREATE TABLE payroll.cost_centers (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('machine', 'silo', 'field', 'administrative')),
  name       TEXT NOT NULL CHECK (btrim(name) <> ''),
  name_key   TEXT NOT NULL,
  field_id   UUID,
  system_key TEXT CHECK (system_key IN ('administrative')),
  version    BIGINT NOT NULL CHECK (version > 0),
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT cost_centers_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT cost_centers_field_check CHECK ((kind = 'field') = (field_id IS NOT NULL)),
  CONSTRAINT cost_centers_system_check CHECK (system_key IS NULL OR (kind = 'administrative' AND deleted_at IS NULL)),
  CONSTRAINT cost_centers_name_key_check CHECK (name_key <> '' AND name_key = lower(name_key))
);
CREATE UNIQUE INDEX cost_centers_name_key ON payroll.cost_centers (company_id, name_key) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX cost_centers_field_key ON payroll.cost_centers (company_id, field_id)
  WHERE field_id IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX cost_centers_system_key ON payroll.cost_centers (company_id, system_key)
  WHERE system_key IS NOT NULL;

CREATE TABLE payroll.revenue_codes (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  code        TEXT NOT NULL CHECK (code ~ '^[0-9]{4}(-[0-9]{2})?$'),
  description TEXT NOT NULL CHECK (btrim(description) <> ''),
  component   TEXT NOT NULL CHECK (component IN ('employer_inss', 'rat', 'third_parties', 'employee_inss', 'irrf', 'fgts',
                                                 'funrural_production', 'funrural_withheld', 'other_tax')),
  version     BIGINT NOT NULL CHECK (version > 0),
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ,
  CONSTRAINT revenue_codes_company_id_id_key UNIQUE (company_id, id)
);
CREATE UNIQUE INDEX revenue_codes_key ON payroll.revenue_codes (company_id, code) WHERE deleted_at IS NULL;

CREATE TRIGGER documents_update BEFORE UPDATE ON payroll.documents
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('purged_at', 'retain_until');
CREATE TRIGGER charge_profiles_update BEFORE UPDATE ON payroll.charge_profiles
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('pending_confirmation', 'confirmed_at', 'confirmed_by',
                                                  'superseded_at', 'superseded_by');
CREATE TRIGGER charge_profile_third_parties_update BEFORE UPDATE ON payroll.charge_profile_third_parties
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();

CREATE TRIGGER documents_delete BEFORE DELETE ON payroll.documents
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER charge_profiles_delete BEFORE DELETE ON payroll.charge_profiles
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER charge_profile_third_parties_delete BEFORE DELETE ON payroll.charge_profile_third_parties
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER rubrics_delete BEFORE DELETE ON payroll.rubrics
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER cost_centers_delete BEFORE DELETE ON payroll.cost_centers
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER revenue_codes_delete BEFORE DELETE ON payroll.revenue_codes
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();

CREATE TRIGGER documents_truncate BEFORE TRUNCATE ON payroll.documents
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER charge_profiles_truncate BEFORE TRUNCATE ON payroll.charge_profiles
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER charge_profile_third_parties_truncate BEFORE TRUNCATE ON payroll.charge_profile_third_parties
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER rubrics_truncate BEFORE TRUNCATE ON payroll.rubrics
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER cost_centers_truncate BEFORE TRUNCATE ON payroll.cost_centers
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER revenue_codes_truncate BEFORE TRUNCATE ON payroll.revenue_codes
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
