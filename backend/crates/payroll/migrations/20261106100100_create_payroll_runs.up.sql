SET LOCAL lock_timeout = '5s';

CREATE TABLE payroll.import_mappings (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL CHECK (btrim(name) <> ''),
  columns    JSONB NOT NULL CHECK (jsonb_typeof(columns) = 'object'),
  version    BIGINT NOT NULL CHECK (version > 0),
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT import_mappings_company_id_id_key UNIQUE (company_id, id)
);

CREATE TABLE payroll.imports (
  id               UUID PRIMARY KEY,
  company_id       UUID NOT NULL,
  format           TEXT NOT NULL CHECK (format IN ('csv', 'xlsx', 'accountant_layout', 'pdf')),
  file_id          UUID NOT NULL,
  mapping_id       UUID,
  mapping_snapshot JSONB NOT NULL CHECK (jsonb_typeof(mapping_snapshot) = 'object'),
  run_type         TEXT NOT NULL CHECK (run_type IN ('monthly', 'vacation', 'thirteenth_first', 'thirteenth_second',
                                                     'termination', 'advance')),
  competence       DATE NOT NULL CHECK (competence = date_trunc('month', competence)::date),
  status           TEXT NOT NULL CHECK (status IN ('validated', 'failed')),
  problems         JSONB CONSTRAINT imports_problems_shape_check CHECK (problems IS NULL OR jsonb_typeof(problems) = 'array'),
  validated_at     TIMESTAMPTZ NOT NULL,
  created_by       UUID NOT NULL,
  created_at       TIMESTAMPTZ NOT NULL,
  CONSTRAINT imports_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT imports_problems_check CHECK (status <> 'failed' OR problems IS NOT NULL),
  CONSTRAINT imports_file_fkey FOREIGN KEY (company_id, file_id) REFERENCES payroll.documents (company_id, id),
  CONSTRAINT imports_mapping_fkey FOREIGN KEY (company_id, mapping_id)
    REFERENCES payroll.import_mappings (company_id, id)
);
CREATE INDEX imports_file_idx ON payroll.imports (company_id, file_id);
CREATE INDEX imports_mapping_idx ON payroll.imports (company_id, mapping_id) WHERE mapping_id IS NOT NULL;

CREATE TABLE payroll.runs (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  competence DATE NOT NULL CHECK (competence = date_trunc('month', competence)::date),
  run_type   TEXT NOT NULL CHECK (run_type IN ('monthly', 'vacation', 'thirteenth_first', 'thirteenth_second',
                                               'termination', 'advance')),
  label      TEXT CHECK (label IS NULL OR btrim(label) <> ''),
  created_by UUID NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  CONSTRAINT runs_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT runs_key UNIQUE NULLS NOT DISTINCT (company_id, competence, run_type, label),
  CONSTRAINT runs_label_unique_types_check CHECK (run_type IN ('vacation', 'termination') OR label IS NULL),
  CONSTRAINT runs_label_required_check CHECK (run_type NOT IN ('vacation', 'termination') OR label IS NOT NULL)
);
CREATE INDEX runs_company_idx ON payroll.runs (company_id, competence DESC);

CREATE TABLE payroll.run_versions (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  run_id              UUID NOT NULL,
  number              INT  NOT NULL CHECK (number > 0),
  kind                TEXT NOT NULL CHECK (kind IN ('recorded', 'reversal')),
  source              TEXT NOT NULL CHECK (source IN ('manual', 'file_import', 'accountant_layout', 'pdf_extraction')),
  import_id           UUID,
  reported_earnings   BIGINT CHECK (reported_earnings BETWEEN 0 AND 10000000000000),
  reported_deductions BIGINT CHECK (reported_deductions BETWEEN 0 AND 10000000000000),
  reported_net        BIGINT CHECK (reported_net BETWEEN -10000000000000 AND 10000000000000),
  reason              TEXT CONSTRAINT run_versions_reason_text_check CHECK (reason IS NULL OR btrim(reason) <> ''),
  created_by          UUID NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  CONSTRAINT run_versions_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT run_versions_number_key UNIQUE (company_id, run_id, number),
  CONSTRAINT run_versions_reported_check CHECK (
    (kind = 'reversal') = (reported_earnings IS NULL)
    AND (reported_earnings IS NULL) = (reported_deductions IS NULL)
    AND (reported_earnings IS NULL) = (reported_net IS NULL)),
  CONSTRAINT run_versions_reason_check CHECK (number = 1 OR reason IS NOT NULL),
  CONSTRAINT run_versions_import_check CHECK ((source = 'manual') = (import_id IS NULL)),
  CONSTRAINT run_versions_reversal_source_check CHECK (kind = 'recorded' OR source = 'manual'),
  CONSTRAINT run_versions_run_fkey FOREIGN KEY (company_id, run_id) REFERENCES payroll.runs (company_id, id),
  CONSTRAINT run_versions_import_fkey FOREIGN KEY (company_id, import_id) REFERENCES payroll.imports (company_id, id)
);
CREATE UNIQUE INDEX run_versions_import_key ON payroll.run_versions (company_id, import_id) WHERE import_id IS NOT NULL;

CREATE TABLE payroll.run_documents (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  run_id      UUID NOT NULL,
  document_id UUID NOT NULL,
  attached_by UUID NOT NULL,
  attached_at TIMESTAMPTZ NOT NULL,
  detached_at TIMESTAMPTZ,
  detached_by UUID,
  CONSTRAINT run_documents_run_fkey FOREIGN KEY (company_id, run_id) REFERENCES payroll.runs (company_id, id),
  CONSTRAINT run_documents_document_fkey FOREIGN KEY (company_id, document_id)
    REFERENCES payroll.documents (company_id, id),
  CONSTRAINT run_documents_detach_check CHECK ((detached_at IS NULL) = (detached_by IS NULL))
);
CREATE UNIQUE INDEX run_documents_document_key ON payroll.run_documents (company_id, document_id);
CREATE INDEX run_documents_run_idx ON payroll.run_documents (company_id, run_id) WHERE detached_at IS NULL;

CREATE TABLE payroll.run_employees (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  run_version_id UUID NOT NULL,
  employee_id    UUID NOT NULL,
  partner_id     UUID NOT NULL,
  job_title      TEXT NOT NULL CHECK (btrim(job_title) <> ''),
  base_salary    BIGINT NOT NULL CHECK (base_salary BETWEEN 0 AND 10000000000000),
  monthly_hours  INT    NOT NULL CHECK (monthly_hours BETWEEN 1 AND 100000),
  inss_base      BIGINT NOT NULL CHECK (inss_base BETWEEN 0 AND 10000000000000),
  fgts_base      BIGINT NOT NULL CHECK (fgts_base BETWEEN 0 AND 10000000000000),
  fgts_amount    BIGINT NOT NULL CHECK (fgts_amount BETWEEN 0 AND 10000000000000),
  irrf_base      BIGINT NOT NULL CHECK (irrf_base BETWEEN 0 AND 10000000000000),
  CONSTRAINT run_employees_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT run_employees_employee_key UNIQUE (company_id, run_version_id, employee_id),
  CONSTRAINT run_employees_version_fkey FOREIGN KEY (company_id, run_version_id)
    REFERENCES payroll.run_versions (company_id, id)
);
CREATE INDEX run_employees_employee_idx ON payroll.run_employees (company_id, employee_id);
CREATE INDEX run_employees_partner_idx ON payroll.run_employees (company_id, partner_id);

CREATE TABLE payroll.run_rubric_lines (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  run_employee_id UUID NOT NULL,
  rubric_id       UUID NOT NULL,
  nature          TEXT NOT NULL CHECK (nature IN ('earning', 'deduction', 'informative')),
  reference       BIGINT CHECK (reference BETWEEN -10000000000000 AND 10000000000000),
  amount          BIGINT NOT NULL CHECK (amount BETWEEN 0 AND 10000000000000),
  position        SMALLINT NOT NULL CHECK (position >= 0),
  CONSTRAINT run_rubric_lines_position_key UNIQUE (company_id, run_employee_id, position),
  CONSTRAINT run_rubric_lines_employee_fkey FOREIGN KEY (company_id, run_employee_id)
    REFERENCES payroll.run_employees (company_id, id),
  CONSTRAINT run_rubric_lines_rubric_fkey FOREIGN KEY (company_id, rubric_id)
    REFERENCES payroll.rubrics (company_id, id)
);
CREATE INDEX run_rubric_lines_rubric_idx ON payroll.run_rubric_lines (company_id, rubric_id);

CREATE TRIGGER imports_update BEFORE UPDATE ON payroll.imports
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER runs_update BEFORE UPDATE ON payroll.runs
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_versions_update BEFORE UPDATE ON payroll.run_versions
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_documents_update BEFORE UPDATE ON payroll.run_documents
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('detached_at', 'detached_by');
CREATE TRIGGER run_employees_update BEFORE UPDATE ON payroll.run_employees
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_rubric_lines_update BEFORE UPDATE ON payroll.run_rubric_lines
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();

CREATE TRIGGER import_mappings_delete BEFORE DELETE ON payroll.import_mappings
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER imports_delete BEFORE DELETE ON payroll.imports
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER runs_delete BEFORE DELETE ON payroll.runs
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_versions_delete BEFORE DELETE ON payroll.run_versions
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_documents_delete BEFORE DELETE ON payroll.run_documents
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_employees_delete BEFORE DELETE ON payroll.run_employees
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER run_rubric_lines_delete BEFORE DELETE ON payroll.run_rubric_lines
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();

CREATE TRIGGER import_mappings_truncate BEFORE TRUNCATE ON payroll.import_mappings
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER imports_truncate BEFORE TRUNCATE ON payroll.imports
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER runs_truncate BEFORE TRUNCATE ON payroll.runs
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER run_versions_truncate BEFORE TRUNCATE ON payroll.run_versions
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER run_documents_truncate BEFORE TRUNCATE ON payroll.run_documents
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER run_employees_truncate BEFORE TRUNCATE ON payroll.run_employees
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER run_rubric_lines_truncate BEFORE TRUNCATE ON payroll.run_rubric_lines
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();

CREATE VIEW payroll.current_run_versions AS
SELECT DISTINCT ON (company_id, run_id) *
FROM payroll.run_versions
ORDER BY company_id, run_id, number DESC;

CREATE VIEW payroll.run_employee_totals AS
SELECT e.company_id,
       e.run_version_id,
       e.id AS run_employee_id,
       e.employee_id,
       e.partner_id,
       coalesce(sum(l.amount) FILTER (WHERE l.nature = 'earning'), 0)::bigint AS earnings,
       coalesce(sum(l.amount) FILTER (WHERE l.nature = 'deduction'), 0)::bigint AS deductions,
       (coalesce(sum(l.amount) FILTER (WHERE l.nature = 'earning'), 0)
        - coalesce(sum(l.amount) FILTER (WHERE l.nature = 'deduction'), 0))::bigint AS net
FROM payroll.run_employees e
LEFT JOIN payroll.run_rubric_lines l ON l.company_id = e.company_id AND l.run_employee_id = e.id
GROUP BY e.company_id, e.run_version_id, e.id, e.employee_id, e.partner_id;

CREATE VIEW payroll.run_version_totals AS
SELECT v.company_id,
       v.run_id,
       v.id AS run_version_id,
       v.number,
       v.kind,
       coalesce(sum(t.earnings), 0)::bigint AS earnings,
       coalesce(sum(t.deductions), 0)::bigint AS deductions,
       coalesce(sum(t.net), 0)::bigint AS net,
       v.reported_earnings,
       v.reported_deductions,
       v.reported_net,
       v.kind = 'recorded'
         AND coalesce(sum(t.earnings), 0) = v.reported_earnings
         AND coalesce(sum(t.deductions), 0) = v.reported_deductions
         AND coalesce(sum(t.net), 0) = v.reported_net AS totals_match
FROM payroll.run_versions v
LEFT JOIN payroll.run_employee_totals t ON t.company_id = v.company_id AND t.run_version_id = v.id
GROUP BY v.company_id, v.run_id, v.id, v.number, v.kind, v.reported_earnings, v.reported_deductions, v.reported_net;

CREATE VIEW payroll.run_totals AS
SELECT r.company_id,
       r.id AS run_id,
       r.competence,
       r.run_type,
       r.label,
       t.run_version_id,
       t.number,
       t.kind = 'reversal' AS void,
       t.earnings,
       t.deductions,
       t.net,
       t.reported_earnings,
       t.reported_deductions,
       t.reported_net,
       t.totals_match
FROM payroll.runs r
JOIN payroll.current_run_versions c ON c.company_id = r.company_id AND c.run_id = r.id
JOIN payroll.run_version_totals t ON t.company_id = c.company_id AND t.run_version_id = c.id;

CREATE VIEW payroll.provision_bases AS
WITH monthly AS (
  SELECT e.company_id,
         e.employee_id,
         r.competence,
         max(e.base_salary) AS base_salary,
         coalesce(sum(l.amount) FILTER (WHERE l.nature = 'earning' AND rb.in_provision_average), 0) AS variable
  FROM payroll.runs r
  JOIN payroll.current_run_versions v ON v.company_id = r.company_id AND v.run_id = r.id AND v.kind = 'recorded'
  JOIN payroll.run_employees e ON e.company_id = v.company_id AND e.run_version_id = v.id
  LEFT JOIN payroll.run_rubric_lines l ON l.company_id = e.company_id AND l.run_employee_id = e.id
  LEFT JOIN payroll.rubrics rb ON rb.company_id = l.company_id AND rb.id = l.rubric_id
  WHERE r.run_type = 'monthly'
  GROUP BY e.company_id, e.employee_id, r.competence
)
SELECT company_id,
       employee_id,
       competence,
       base_salary,
       div(2 * sum(variable) OVER w + count(*) OVER w, 2 * count(*) OVER w)::bigint AS variable_average,
       (count(*) OVER w)::int AS months_counted
FROM monthly
WINDOW w AS (PARTITION BY company_id, employee_id ORDER BY competence
             RANGE BETWEEN INTERVAL '11 months' PRECEDING AND CURRENT ROW);
