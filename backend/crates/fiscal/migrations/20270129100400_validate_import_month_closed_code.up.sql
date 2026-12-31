SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.invoice_import_files VALIDATE CONSTRAINT invoice_import_files_result_code_check;
