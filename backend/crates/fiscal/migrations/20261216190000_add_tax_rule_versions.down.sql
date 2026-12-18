SET LOCAL lock_timeout = '5s';

LOCK TABLE fiscal.tax_rules, fiscal.tax_rule_versions, fiscal.issued_invoices IN ACCESS EXCLUSIVE MODE;

DO $$
DECLARE
  rules BIGINT;
  versions BIGINT;
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.tax_rules WHERE nature IS NULL OR cfop IS NULL OR taxes IS NULL
  ) THEN
    RAISE EXCEPTION 'tax rules registered after T1 have no legacy content; T1 cannot be reverted';
  END IF;
  SELECT count(*) INTO rules FROM fiscal.tax_rules;
  SELECT count(*) INTO versions FROM fiscal.tax_rule_versions;
  IF rules <> versions THEN
    RAISE EXCEPTION 'T1 down: % rules but % versions; versions would be lost; T1 cannot be reverted', rules, versions;
  END IF;
  IF EXISTS (
    SELECT 1 FROM fiscal.tax_rule_versions
    WHERE id <> rule_id OR deleted_at IS NOT NULL OR valid_from IS NOT NULL
  ) THEN
    RAISE EXCEPTION 'T1 down: a version is not a rule''s first copy; T1 cannot be reverted';
  END IF;
  IF EXISTS (
    SELECT 1
    FROM fiscal.tax_rules r
    LEFT JOIN fiscal.tax_rule_versions v ON v.id = r.id AND v.rule_id = r.id
    WHERE v.id IS NULL
       OR v.nature IS DISTINCT FROM r.nature
       OR v.cfop IS DISTINCT FROM r.cfop
       OR v.taxes IS DISTINCT FROM r.taxes
       OR v.additional_info IS DISTINCT FROM r.additional_info
  ) THEN
    RAISE EXCEPTION 'T1 down: a rule''s first version differs from the rule; T1 cannot be reverted';
  END IF;
END
$$;

DROP INDEX fiscal.issued_invoices_tax_rule_version_idx;

ALTER TABLE fiscal.issued_invoices DROP CONSTRAINT issued_invoices_tax_rule_version_fkey;

ALTER TABLE fiscal.issued_invoices DROP COLUMN tax_rule_version_id;

DROP TABLE fiscal.tax_rule_versions;

ALTER TABLE fiscal.tax_rules DROP COLUMN revision;

ALTER TABLE fiscal.tax_rules
  ALTER COLUMN nature SET NOT NULL,
  ALTER COLUMN cfop SET NOT NULL,
  ALTER COLUMN taxes SET NOT NULL;
