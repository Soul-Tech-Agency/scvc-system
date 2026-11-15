SET LOCAL lock_timeout = '5s';

ALTER TABLE payroll.guides
  ADD COLUMN period TEXT NOT NULL DEFAULT 'monthly'
    CONSTRAINT guides_period_value_check CHECK (period IN ('monthly', 'thirteenth')),
  ADD CONSTRAINT guides_period_check CHECK (
    period = 'monthly'
    OR (guide_kind IN ('dctfweb_darf', 'darf_irrf') AND EXTRACT(MONTH FROM competence) = 12));

DROP INDEX payroll.guides_competence_idx;
CREATE INDEX guides_competence_idx ON payroll.guides (company_id, competence, period) WHERE removed_at IS NULL;
