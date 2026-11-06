SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.invoice_files
    WHERE storage_key IS NOT NULL OR content IS NULL OR kind = 'received_xml_superseded'
  ) THEN
    RAISE EXCEPTION 'fiscal.invoice_files has files in the bucket or superseded XMLs: move them back before rolling back';
  END IF;
END $$;

DROP INDEX fiscal.invoice_files_storage_key;

ALTER TABLE fiscal.invoice_files
  DROP CONSTRAINT invoice_files_storage_key_format,
  DROP CONSTRAINT invoice_files_storage_only_received,
  DROP CONSTRAINT invoice_files_at_least_one_place,
  DROP CONSTRAINT invoice_files_original_name_check,
  DROP CONSTRAINT invoice_files_kind_check,
  ADD CONSTRAINT invoice_files_kind_check CHECK (kind IN (
    'signed_xml', 'authorized_xml', 'danfe', 'cancellation_xml',
    'received_xml', 'received_pdf')),
  ALTER COLUMN content SET NOT NULL,
  DROP COLUMN original_name,
  DROP COLUMN storage_key;
