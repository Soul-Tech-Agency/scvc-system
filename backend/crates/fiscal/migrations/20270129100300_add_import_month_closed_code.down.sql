SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM fiscal.invoice_import_files WHERE result_code = 'month_closed') THEN
    RAISE EXCEPTION 'fiscal.invoice_import_files has month_closed rows; reverting would refuse them';
  END IF;
END $$;

ALTER TABLE fiscal.invoice_import_files
  DROP CONSTRAINT invoice_import_files_result_code_check,
  ADD CONSTRAINT invoice_import_files_result_code_check CHECK (result_code IN (
    'invalid_file', 'homologation', 'not_model_55', 'not_this_company', 'conflicting_content',
    'unsupported_media', 'zip_too_many_entries', 'zip_too_large', 'zip_encrypted', 'zip_method',
    'zip_nested', 'zip_entry_too_large', 'zip_timeout', 'zip_invalid',
    'duplicate_in_batch', 'already_imported',
    'removed', 'upgrade_available', 'pdf_pending', 'signature_not_verified',
    'new', 'pdf_ready', 'pdf_with_xml',
    'pdf_not_attached', 'pdf_fields_missing', 'removed_note_needs_member', 'key_revoked'));
