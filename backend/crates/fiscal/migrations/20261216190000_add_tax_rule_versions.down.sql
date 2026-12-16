SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.tax_rules WHERE nature IS NULL OR cfop IS NULL OR taxes IS NULL
  ) THEN
    RAISE EXCEPTION 'tax rules registered after T1 have no legacy content; T1 cannot be reverted';
  END IF;
END
$$;

ALTER TABLE fiscal.issued_invoices DROP CONSTRAINT issued_invoices_tax_rule_version_fkey;

ALTER TABLE fiscal.issued_invoices DROP COLUMN tax_rule_version_id;

DROP TABLE fiscal.tax_rule_versions;

ALTER TABLE fiscal.tax_rules DROP COLUMN revision;

ALTER TABLE fiscal.tax_rules
  ALTER COLUMN nature SET NOT NULL,
  ALTER COLUMN cfop SET NOT NULL,
  ALTER COLUMN taxes SET NOT NULL;
