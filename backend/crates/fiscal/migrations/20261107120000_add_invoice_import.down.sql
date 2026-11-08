SET LOCAL lock_timeout = '5s';

LOCK TABLE fiscal.invoices, fiscal.invoice_operations IN SHARE ROW EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM fiscal.invoice_operations WHERE operation = 'title')
     OR EXISTS (SELECT 1 FROM fiscal.invoices WHERE access_key !~ '^[0-9]{44}$')
     OR EXISTS (SELECT 1 FROM fiscal.received_invoice_details)
     OR EXISTS (SELECT 1 FROM fiscal.invoice_duplicatas)
     OR EXISTS (SELECT 1 FROM fiscal.pending_object_deletions)
     OR EXISTS (SELECT 1 FROM fiscal.invoice_imports)
  THEN
    RAISE EXCEPTION 'fiscal holds import data, a title link or an alphanumeric key; the down migration would lose it';
  END IF;
END $$;

DROP TABLE fiscal.pending_object_deletions;
DROP TABLE fiscal.invoice_duplicatas;
DROP TABLE fiscal.received_invoice_details;
DROP TABLE fiscal.invoice_import_idempotency;
DROP TABLE fiscal.invoice_import_files;
DROP TABLE fiscal.invoice_imports;

ALTER TABLE fiscal.invoice_operations
  DROP CONSTRAINT invoice_operations_operation_check,
  ADD CONSTRAINT invoice_operations_operation_check
    CHECK (operation IN ('sale', 'purchase', 'freight', 'input_purchase'));

DROP INDEX fiscal.invoices_removed_received_idx;

ALTER TABLE fiscal.invoices
  DROP CONSTRAINT invoices_id_company_key,
  DROP CONSTRAINT invoices_access_key_check,
  ADD CONSTRAINT invoices_access_key_check CHECK (access_key ~ '^[0-9]{44}$');

ALTER TABLE fiscal.invoice_files
  DROP CONSTRAINT invoice_files_storage_key_format,
  ADD CONSTRAINT invoice_files_storage_key_format
    CHECK (storage_key IS NULL OR storage_key ~ '^fiscal/[0-9a-f-]{36}/[0-9a-f-]{36}$');
