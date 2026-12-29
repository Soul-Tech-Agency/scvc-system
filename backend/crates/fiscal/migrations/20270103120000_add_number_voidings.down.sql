SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM fiscal.number_voidings)
        OR EXISTS (SELECT 1 FROM fiscal.issued_invoices WHERE status = 'voided') THEN
        RAISE EXCEPTION 'fiscal.number_voidings has requests sent to SEFAZ; keep the table';
    END IF;
END $$;

DROP TABLE fiscal.number_voidings;

ALTER TABLE fiscal.issued_invoices DROP CONSTRAINT issued_invoices_status_check;
ALTER TABLE fiscal.issued_invoices ADD CONSTRAINT issued_invoices_status_check
    CHECK (status IN ('processing', 'authorized', 'rejected', 'denied', 'canceled'));
