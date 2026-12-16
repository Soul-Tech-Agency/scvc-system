SET LOCAL lock_timeout = '5s';

LOCK TABLE fiscal.profiles, fiscal.invoices, fiscal.issued_invoices IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM fiscal.issued_invoices WHERE environment = 'production') THEN
    RAISE EXCEPTION 'AC-22: production notes exist; the release stops and the Maestro asks the user';
  END IF;
END
$$;

ALTER TABLE fiscal.profiles
  ADD COLUMN next_production_number BIGINT NOT NULL DEFAULT 1
    CONSTRAINT profiles_next_production_number_check
    CHECK (next_production_number BETWEEN 1 AND 999999999);

ALTER TABLE fiscal.invoices
  ADD COLUMN environment TEXT
    CONSTRAINT invoices_environment_check
    CHECK (environment IN ('homologation', 'production'));

UPDATE fiscal.invoices i
SET environment = s.environment
FROM fiscal.issued_invoices s
WHERE s.invoice_id = i.id;

DO $$
DECLARE
  issued BIGINT;
  with_environment BIGINT;
BEGIN
  SELECT count(*) INTO issued FROM fiscal.invoices WHERE direction = 'issued';
  SELECT count(*) INTO with_environment
  FROM fiscal.invoices i
  JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
  WHERE i.direction = 'issued' AND i.environment = s.environment;
  IF issued <> with_environment THEN
    RAISE EXCEPTION 'N1: % issued notes but % carry their environment', issued, with_environment;
  END IF;
  IF EXISTS (
    SELECT 1 FROM fiscal.invoices WHERE direction <> 'issued' AND environment IS NOT NULL
  ) THEN
    RAISE EXCEPTION 'N1: a note that was not issued carries an environment';
  END IF;
END
$$;
