SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.issued_invoices
  ADD COLUMN basis TEXT NOT NULL DEFAULT 'ticket',
  ADD COLUMN part_contract_id UUID;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.issued_invoices
    WHERE basis <> 'ticket' OR part_contract_id IS NOT NULL
  ) THEN
    RAISE EXCEPTION 'issued_invoices: every existing note must read as one note per sale (ticket)';
  END IF;
END $$;

ALTER TABLE fiscal.issued_invoices
  ADD CONSTRAINT issued_invoices_basis_check CHECK (basis IN ('ticket', 'sacas')),
  ADD CONSTRAINT issued_invoices_part_check CHECK (basis = 'sacas' OR part_contract_id IS NULL);
