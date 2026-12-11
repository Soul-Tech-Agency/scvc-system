SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM fiscal.issued_invoices WHERE basis <> 'ticket') THEN
    RAISE EXCEPTION 'issued_invoices: notes by sacas exist; their basis would be lost';
  END IF;
END $$;

ALTER TABLE fiscal.issued_invoices
  DROP CONSTRAINT issued_invoices_part_check,
  DROP CONSTRAINT issued_invoices_basis_check,
  DROP COLUMN part_contract_id,
  DROP COLUMN basis;
