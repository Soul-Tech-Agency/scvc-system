SET LOCAL lock_timeout = '5s';

LOCK TABLE fiscal.invoices IN ACCESS EXCLUSIVE MODE;
LOCK TABLE fiscal.issued_invoices IN SHARE MODE;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.invoices WHERE direction = 'issued' AND environment IS NULL
  ) THEN
    RAISE EXCEPTION 'N2: an issued note has no environment';
  END IF;
  IF EXISTS (
    SELECT 1
    FROM fiscal.invoices i
    LEFT JOIN fiscal.issued_invoices s ON s.invoice_id = i.id
    WHERE i.direction = 'issued' AND i.environment IS DISTINCT FROM s.environment
  ) THEN
    RAISE EXCEPTION 'N2: an issued note''s environment differs from its issue';
  END IF;
  IF EXISTS (
    SELECT 1 FROM fiscal.invoices WHERE direction = 'received' AND environment IS NOT NULL
  ) THEN
    RAISE EXCEPTION 'N2: a received note has an environment';
  END IF;
  IF EXISTS (
    SELECT 1
    FROM fiscal.invoices
    WHERE direction = 'issued'
    GROUP BY company_id, environment, series, number
    HAVING count(*) > 1
  ) THEN
    RAISE EXCEPTION 'N2: two issued notes share the company, environment, series and number';
  END IF;
END
$$;

ALTER TABLE fiscal.invoices
  ADD CONSTRAINT invoices_issued_environment
  CHECK ((direction = 'issued') = (environment IS NOT NULL));

CREATE UNIQUE INDEX invoices_environment_number_key
  ON fiscal.invoices (company_id, environment, series, number) WHERE direction = 'issued';

DROP INDEX fiscal.invoices_number_key;
