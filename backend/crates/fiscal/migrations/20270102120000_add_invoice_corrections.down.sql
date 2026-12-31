SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM fiscal.invoice_corrections) THEN
        RAISE EXCEPTION 'fiscal.invoice_corrections has letters sent to SEFAZ; keep the table';
    END IF;
END $$;

DROP TABLE fiscal.invoice_corrections;
