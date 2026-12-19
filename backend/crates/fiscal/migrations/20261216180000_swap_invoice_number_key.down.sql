SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1
    FROM fiscal.invoices
    WHERE direction = 'issued'
    GROUP BY company_id, series, number
    HAVING count(*) > 1
  ) THEN
    RAISE EXCEPTION 'N2: the same series and number exist in both environments; N2 cannot be reverted';
  END IF;
END
$$;

CREATE UNIQUE INDEX invoices_number_key
  ON fiscal.invoices (company_id, series, number) WHERE direction = 'issued';

DROP INDEX fiscal.invoices_environment_number_key;

ALTER TABLE fiscal.invoices DROP CONSTRAINT invoices_issued_environment;
