SET LOCAL lock_timeout = '5s';

CREATE TABLE payroll.guides (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  competence DATE NOT NULL CHECK (competence = date_trunc('month', competence)::date),
  guide_kind TEXT NOT NULL CHECK (guide_kind IN ('fgts_digital', 'dctfweb_darf', 'darf_irrf', 'other')),
  version    BIGINT NOT NULL CHECK (version > 0),
  created_by UUID NOT NULL,
  created_at TIMESTAMPTZ NOT NULL,
  removed_at TIMESTAMPTZ,
  removed_by UUID,
  CONSTRAINT guides_company_id_id_key UNIQUE (company_id, id),
  CONSTRAINT guides_removed_check CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);
CREATE INDEX guides_competence_idx ON payroll.guides (company_id, competence) WHERE removed_at IS NULL;

CREATE TABLE payroll.guide_titles (
  company_id  UUID NOT NULL,
  guide_id    UUID NOT NULL,
  title_id    UUID NOT NULL,
  role        TEXT NOT NULL CHECK (role IN ('personnel', 'funrural_production', 'funrural_withheld', 'other_tax')),
  linked_by   UUID NOT NULL,
  linked_at   TIMESTAMPTZ NOT NULL,
  unlinked_at TIMESTAMPTZ,
  unlinked_by UUID,
  PRIMARY KEY (company_id, guide_id, title_id, linked_at),
  CONSTRAINT guide_titles_guide_fkey FOREIGN KEY (company_id, guide_id) REFERENCES payroll.guides (company_id, id),
  CONSTRAINT guide_titles_unlink_check CHECK ((unlinked_at IS NULL) = (unlinked_by IS NULL))
);
CREATE UNIQUE INDEX guide_titles_title_key ON payroll.guide_titles (company_id, title_id) WHERE unlinked_at IS NULL;

CREATE TABLE payroll.guide_lines (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  guide_id        UUID NOT NULL,
  revenue_code_id UUID NOT NULL,
  amount          BIGINT NOT NULL CHECK (amount BETWEEN 1 AND 10000000000000),
  created_by      UUID NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  superseded_at   TIMESTAMPTZ,
  CONSTRAINT guide_lines_guide_fkey FOREIGN KEY (company_id, guide_id) REFERENCES payroll.guides (company_id, id),
  CONSTRAINT guide_lines_revenue_code_fkey FOREIGN KEY (company_id, revenue_code_id)
    REFERENCES payroll.revenue_codes (company_id, id)
);
CREATE INDEX guide_lines_guide_idx ON payroll.guide_lines (company_id, guide_id) WHERE superseded_at IS NULL;
CREATE INDEX guide_lines_revenue_code_idx ON payroll.guide_lines (company_id, revenue_code_id);
CREATE UNIQUE INDEX guide_lines_code_key ON payroll.guide_lines (company_id, guide_id, revenue_code_id)
  WHERE superseded_at IS NULL;

CREATE TABLE payroll.allocations (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  employee_id   UUID NOT NULL,
  scope         TEXT NOT NULL CHECK (scope IN ('default', 'month')),
  valid_from    DATE NOT NULL CHECK (valid_from = date_trunc('month', valid_from)::date),
  origin        TEXT NOT NULL CHECK (origin IN ('user', 'employee_field', 'fallback', 'work_log', 'machine_hours')),
  created_by    UUID NOT NULL,
  created_at    TIMESTAMPTZ NOT NULL,
  superseded_at TIMESTAMPTZ,
  CONSTRAINT allocations_company_id_id_key UNIQUE (company_id, id)
);
CREATE UNIQUE INDEX allocations_key ON payroll.allocations (company_id, employee_id, scope, valid_from)
  WHERE superseded_at IS NULL;

CREATE TABLE payroll.allocation_shares (
  company_id     UUID NOT NULL,
  allocation_id  UUID NOT NULL,
  cost_center_id UUID NOT NULL,
  share          INT  NOT NULL CHECK (share BETWEEN 1 AND 10000),
  PRIMARY KEY (company_id, allocation_id, cost_center_id),
  CONSTRAINT allocation_shares_allocation_fkey FOREIGN KEY (company_id, allocation_id)
    REFERENCES payroll.allocations (company_id, id),
  CONSTRAINT allocation_shares_cost_center_fkey FOREIGN KEY (company_id, cost_center_id)
    REFERENCES payroll.cost_centers (company_id, id)
);
CREATE INDEX allocation_shares_cost_center_idx ON payroll.allocation_shares (company_id, cost_center_id);

CREATE FUNCTION payroll.check_allocation_total(allocation UUID) RETURNS void LANGUAGE plpgsql AS $$
DECLARE total BIGINT;
BEGIN
  IF NOT EXISTS (SELECT 1 FROM payroll.allocations WHERE id = allocation) THEN RETURN; END IF;
  SELECT coalesce(sum(share), 0) INTO total FROM payroll.allocation_shares WHERE allocation_id = allocation;
  IF total <> 10000 THEN
    RAISE EXCEPTION 'payroll.allocations: shares of % sum to %, not 10000', allocation, total
      USING ERRCODE = 'check_violation', CONSTRAINT = 'allocation_shares_total';
  END IF;
END $$;

CREATE FUNCTION payroll.allocations_total() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM payroll.check_allocation_total(NEW.id); RETURN NULL; END $$;

CREATE FUNCTION payroll.allocation_shares_total() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM payroll.check_allocation_total(NEW.allocation_id); RETURN NULL; END $$;

CREATE CONSTRAINT TRIGGER allocations_total AFTER INSERT ON payroll.allocations
  DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION payroll.allocations_total();
CREATE CONSTRAINT TRIGGER allocation_shares_total AFTER INSERT ON payroll.allocation_shares
  DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION payroll.allocation_shares_total();

CREATE TABLE payroll.provision_openings (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  employee_id   UUID NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('vacation_due', 'vacation_proportional', 'thirteenth_proportional')),
  as_of         DATE NOT NULL CHECK (as_of = date_trunc('month', as_of)::date),
  amount        BIGINT NOT NULL CHECK (amount BETWEEN 0 AND 10000000000000),
  document_id   UUID,
  created_by    UUID NOT NULL,
  created_at    TIMESTAMPTZ NOT NULL,
  superseded_at TIMESTAMPTZ,
  CONSTRAINT provision_openings_document_fkey FOREIGN KEY (company_id, document_id)
    REFERENCES payroll.documents (company_id, id)
);
CREATE UNIQUE INDEX provision_openings_key ON payroll.provision_openings (company_id, employee_id, kind)
  WHERE superseded_at IS NULL;
CREATE INDEX provision_openings_document_idx ON payroll.provision_openings (company_id, document_id)
  WHERE document_id IS NOT NULL;

CREATE TRIGGER guides_update BEFORE UPDATE ON payroll.guides
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('removed_at', 'removed_by', 'version');
CREATE TRIGGER guide_titles_update BEFORE UPDATE ON payroll.guide_titles
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('unlinked_at', 'unlinked_by');
CREATE TRIGGER guide_lines_update BEFORE UPDATE ON payroll.guide_lines
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('superseded_at');
CREATE TRIGGER allocations_update BEFORE UPDATE ON payroll.allocations
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('superseded_at');
CREATE TRIGGER allocation_shares_update BEFORE UPDATE ON payroll.allocation_shares
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER provision_openings_update BEFORE UPDATE ON payroll.provision_openings
  FOR EACH ROW EXECUTE FUNCTION payroll.allow_only('superseded_at');

CREATE TRIGGER guides_delete BEFORE DELETE ON payroll.guides
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER guide_titles_delete BEFORE DELETE ON payroll.guide_titles
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER guide_lines_delete BEFORE DELETE ON payroll.guide_lines
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER allocations_delete BEFORE DELETE ON payroll.allocations
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER allocation_shares_delete BEFORE DELETE ON payroll.allocation_shares
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();
CREATE TRIGGER provision_openings_delete BEFORE DELETE ON payroll.provision_openings
  FOR EACH ROW EXECUTE FUNCTION payroll.forbid_change();

CREATE TRIGGER guides_truncate BEFORE TRUNCATE ON payroll.guides
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER guide_titles_truncate BEFORE TRUNCATE ON payroll.guide_titles
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER guide_lines_truncate BEFORE TRUNCATE ON payroll.guide_lines
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER allocations_truncate BEFORE TRUNCATE ON payroll.allocations
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER allocation_shares_truncate BEFORE TRUNCATE ON payroll.allocation_shares
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
CREATE TRIGGER provision_openings_truncate BEFORE TRUNCATE ON payroll.provision_openings
  FOR EACH STATEMENT EXECUTE FUNCTION payroll.forbid_truncate();
