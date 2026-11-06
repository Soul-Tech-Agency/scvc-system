SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.invoice_files
    WHERE kind NOT IN ('signed_xml', 'authorized_xml', 'danfe', 'cancellation_xml',
                       'received_xml', 'received_pdf', 'received_xml_superseded')
       OR content IS NULL
  ) THEN
    RAISE EXCEPTION 'fiscal.invoice_files has rows the expand constraints would refuse';
  END IF;
END $$;

ALTER TABLE fiscal.invoice_files
  ADD COLUMN storage_key TEXT NULL,
  ADD COLUMN original_name TEXT NULL,
  ALTER COLUMN content DROP NOT NULL,
  DROP CONSTRAINT invoice_files_kind_check,
  ADD CONSTRAINT invoice_files_kind_check CHECK (kind IN (
    'signed_xml', 'authorized_xml', 'danfe', 'cancellation_xml',
    'received_xml', 'received_pdf', 'received_xml_superseded')),
  ADD CONSTRAINT invoice_files_original_name_check
    CHECK (original_name IS NULL OR char_length(original_name) BETWEEN 1 AND 255),
  ADD CONSTRAINT invoice_files_at_least_one_place
    CHECK (content IS NOT NULL OR storage_key IS NOT NULL),
  ADD CONSTRAINT invoice_files_storage_only_received
    CHECK (storage_key IS NULL
           OR kind IN ('received_xml', 'received_pdf', 'received_xml_superseded')),
  ADD CONSTRAINT invoice_files_storage_key_format
    CHECK (storage_key IS NULL
           OR storage_key ~ '^fiscal/[0-9a-f-]{36}/[0-9a-f-]{36}$');

CREATE UNIQUE INDEX invoice_files_storage_key
  ON fiscal.invoice_files (storage_key) WHERE storage_key IS NOT NULL;
