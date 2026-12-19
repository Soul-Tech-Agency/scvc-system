SET LOCAL lock_timeout = '5s';

LOCK TABLE fiscal.tax_rules, fiscal.invoices, fiscal.issued_invoices IN ACCESS EXCLUSIVE MODE;

CREATE TABLE fiscal.tax_rule_versions (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  rule_id         UUID NOT NULL REFERENCES fiscal.tax_rules (id),
  valid_from      DATE,
  nature          TEXT NOT NULL,
  cfop            TEXT NOT NULL CONSTRAINT tax_rule_versions_cfop_check CHECK (cfop ~ '^[0-9]{4}$'),
  taxes           JSONB NOT NULL CONSTRAINT tax_rule_versions_taxes_check CHECK (jsonb_typeof(taxes) = 'object'),
  additional_info TEXT,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT tax_rule_versions_id_rule_key UNIQUE (id, rule_id)
);

CREATE UNIQUE INDEX tax_rule_versions_date_key
  ON fiscal.tax_rule_versions (rule_id, valid_from) NULLS NOT DISTINCT WHERE deleted_at IS NULL;

CREATE INDEX tax_rule_versions_company_rule_idx
  ON fiscal.tax_rule_versions (company_id, rule_id);

ALTER TABLE fiscal.tax_rules ADD COLUMN revision BIGINT NOT NULL DEFAULT 0;

INSERT INTO fiscal.tax_rule_versions
  (id, company_id, rule_id, valid_from, nature, cfop, taxes, additional_info, created_at,
   deleted_at)
SELECT id, company_id, id, NULL, nature, cfop, taxes, additional_info, created_at, NULL
FROM fiscal.tax_rules;

ALTER TABLE fiscal.issued_invoices ADD COLUMN tax_rule_version_id UUID;

UPDATE fiscal.issued_invoices SET tax_rule_version_id = tax_rule_id;

ALTER TABLE fiscal.issued_invoices ALTER COLUMN tax_rule_version_id SET NOT NULL;

ALTER TABLE fiscal.issued_invoices
  ADD CONSTRAINT issued_invoices_tax_rule_version_fkey
  FOREIGN KEY (tax_rule_version_id, tax_rule_id)
  REFERENCES fiscal.tax_rule_versions (id, rule_id);

CREATE INDEX issued_invoices_tax_rule_version_idx
  ON fiscal.issued_invoices (tax_rule_version_id);

DO $$
DECLARE
  rules BIGINT;
  versions BIGINT;
BEGIN
  SELECT count(*) INTO rules FROM fiscal.tax_rules;
  SELECT count(*) INTO versions FROM fiscal.tax_rule_versions;
  IF rules <> versions THEN
    RAISE EXCEPTION 'T1: % rules but % versions', rules, versions;
  END IF;
  IF EXISTS (
    SELECT 1
    FROM fiscal.tax_rules r
    LEFT JOIN fiscal.tax_rule_versions v ON v.id = r.id AND v.rule_id = r.id
    WHERE v.id IS NULL
       OR v.company_id IS DISTINCT FROM r.company_id
       OR v.nature IS DISTINCT FROM r.nature
       OR v.cfop IS DISTINCT FROM r.cfop
       OR v.taxes IS DISTINCT FROM r.taxes
       OR v.additional_info IS DISTINCT FROM r.additional_info
  ) THEN
    RAISE EXCEPTION 'T1: a rule''s first version differs from the rule';
  END IF;
  IF EXISTS (
    SELECT 1 FROM fiscal.issued_invoices
    WHERE tax_rule_version_id IS NULL OR tax_rule_version_id <> tax_rule_id
  ) THEN
    RAISE EXCEPTION 'T1: a note''s version is not its rule''s first version';
  END IF;
  IF EXISTS (
    SELECT 1
    FROM fiscal.issued_invoices s
    JOIN fiscal.invoices i ON i.id = s.invoice_id
    JOIN fiscal.tax_rule_versions v ON v.id = s.tax_rule_version_id
    WHERE v.company_id <> i.company_id
  ) THEN
    RAISE EXCEPTION 'T1: a note''s version belongs to another company';
  END IF;
END
$$;

ALTER TABLE fiscal.tax_rules
  ALTER COLUMN nature DROP NOT NULL,
  ALTER COLUMN cfop DROP NOT NULL,
  ALTER COLUMN taxes DROP NOT NULL;
