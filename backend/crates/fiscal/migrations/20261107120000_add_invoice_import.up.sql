SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM fiscal.invoice_files
    WHERE storage_key IS NOT NULL
      AND storage_key !~ '^fiscal/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
  ) THEN
    RAISE EXCEPTION 'fiscal.invoice_files has a storage_key the strict format would refuse';
  END IF;
END $$;

ALTER TABLE fiscal.invoice_files
  DROP CONSTRAINT invoice_files_storage_key_format,
  ADD CONSTRAINT invoice_files_storage_key_format CHECK (
    storage_key IS NULL
    OR storage_key ~ '^fiscal/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$');

ALTER TABLE fiscal.invoices
  DROP CONSTRAINT invoices_access_key_check,
  ADD CONSTRAINT invoices_access_key_check
    CHECK (access_key ~ '^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$'),
  ADD CONSTRAINT invoices_id_company_key UNIQUE (id, company_id);

CREATE INDEX invoices_removed_received_idx
  ON fiscal.invoices (issued_on, id) WHERE direction = 'received' AND deleted_at IS NOT NULL;

ALTER TABLE fiscal.invoice_operations
  DROP CONSTRAINT invoice_operations_operation_check,
  ADD CONSTRAINT invoice_operations_operation_check
    CHECK (operation IN ('sale', 'purchase', 'freight', 'input_purchase', 'title'));

CREATE TABLE fiscal.invoice_imports (
  id                      UUID PRIMARY KEY,
  company_id              UUID NOT NULL,
  created_by_kind         TEXT NOT NULL CHECK (created_by_kind IN ('user', 'integration')),
  created_by              UUID NOT NULL,
  assistant_connection_id UUID NULL,
  status                  TEXT NOT NULL
    CHECK (status IN ('open', 'confirming', 'confirmed', 'expired', 'discarded')),
  created_at              TIMESTAMPTZ NOT NULL,
  expires_at              TIMESTAMPTZ NOT NULL,
  confirm_started_at      TIMESTAMPTZ NULL,
  confirmed_at            TIMESTAMPTZ NULL,
  confirmed_by_kind       TEXT NULL CHECK (confirmed_by_kind IN ('user', 'integration')),
  confirmed_by            UUID NULL,
  discarded_at            TIMESTAMPTZ NULL,
  CONSTRAINT invoice_imports_id_company_key UNIQUE (id, company_id),
  CONSTRAINT invoice_imports_expiry CHECK (expires_at > created_at),
  CONSTRAINT invoice_imports_confirmed CHECK ((status = 'confirmed') = (confirmed_at IS NOT NULL)),
  CONSTRAINT invoice_imports_confirmed_by CHECK ((confirmed_at IS NULL) = (confirmed_by IS NULL)),
  CONSTRAINT invoice_imports_confirmed_by_kind
    CHECK ((confirmed_by IS NULL) = (confirmed_by_kind IS NULL)),
  CONSTRAINT invoice_imports_assistant_user
    CHECK (assistant_connection_id IS NULL OR created_by_kind = 'user'),
  CONSTRAINT invoice_imports_discarded CHECK ((status = 'discarded') = (discarded_at IS NOT NULL)),
  CONSTRAINT invoice_imports_confirm_started
    CHECK (status NOT IN ('confirming', 'confirmed') OR confirm_started_at IS NOT NULL)
);

CREATE INDEX invoice_imports_owner_idx
  ON fiscal.invoice_imports (company_id, created_by_kind, created_by, status);
CREATE UNIQUE INDEX invoice_imports_one_open_per_key
  ON fiscal.invoice_imports (company_id, created_by)
  WHERE created_by_kind = 'integration' AND status = 'open';
CREATE INDEX invoice_imports_open_idx ON fiscal.invoice_imports (expires_at) WHERE status = 'open';
CREATE INDEX invoice_imports_expired_idx ON fiscal.invoice_imports (expires_at) WHERE status = 'expired';
CREATE INDEX invoice_imports_confirmed_idx ON fiscal.invoice_imports (confirmed_at) WHERE status = 'confirmed';
CREATE INDEX invoice_imports_discarded_idx ON fiscal.invoice_imports (discarded_at) WHERE status = 'discarded';
CREATE INDEX invoice_imports_confirming_idx
  ON fiscal.invoice_imports (confirm_started_at) WHERE status = 'confirming';

CREATE TABLE fiscal.invoice_import_files (
  id                UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  import_id         UUID NOT NULL,
  parent_file_id    UUID NULL,
  media             TEXT NOT NULL CHECK (media IN ('xml', 'pdf', 'zip', 'other')),
  size_bytes        BIGINT NULL CHECK (size_bytes > 0),
  sha256            TEXT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  original_name     TEXT NULL CHECK (char_length(original_name) BETWEEN 1 AND 255),
  status            TEXT NOT NULL CHECK (status IN (
    'expanding', 'expanded', 'analysed', 'refused', 'discarded',
    'imported', 'restored', 'upgraded', 'already_imported', 'skipped')),
  result_code       TEXT NULL CHECK (result_code IN (
    'invalid_file', 'homologation', 'not_model_55', 'not_this_company', 'conflicting_content',
    'unsupported_media', 'zip_too_many_entries', 'zip_too_large', 'zip_encrypted', 'zip_method',
    'zip_nested', 'zip_entry_too_large', 'zip_timeout', 'zip_invalid',
    'duplicate_in_batch', 'already_imported',
    'removed', 'upgrade_available', 'pdf_pending', 'signature_not_verified',
    'new', 'pdf_ready', 'pdf_with_xml',
    'pdf_not_attached', 'pdf_fields_missing', 'removed_note_needs_member', 'key_revoked')),
  access_key        TEXT NULL CHECK (access_key ~ '^[0-9]{6}[0-9A-Z]{12}[0-9]{26}$'),
  analysis          JSONB NULL CHECK (jsonb_typeof(analysis) = 'object'),
  decision          JSONB NULL CHECK (jsonb_typeof(decision) = 'object'),
  duplicate_of      UUID NULL,
  paired_with       UUID NULL,
  invoice_id        UUID NULL,
  object_deleted_at TIMESTAMPTZ NULL,
  expand_attempts   SMALLINT NOT NULL DEFAULT 0 CHECK (expand_attempts BETWEEN 0 AND 100),
  created_at        TIMESTAMPTZ NOT NULL,
  CONSTRAINT invoice_import_files_id_import_key UNIQUE (id, import_id),
  CONSTRAINT invoice_import_files_import_fk FOREIGN KEY (import_id, company_id)
    REFERENCES fiscal.invoice_imports (id, company_id) ON DELETE CASCADE,
  CONSTRAINT invoice_import_files_parent_fk FOREIGN KEY (parent_file_id, import_id)
    REFERENCES fiscal.invoice_import_files (id, import_id) ON DELETE CASCADE,
  CONSTRAINT invoice_import_files_duplicate_fk FOREIGN KEY (duplicate_of, import_id)
    REFERENCES fiscal.invoice_import_files (id, import_id) ON DELETE CASCADE,
  CONSTRAINT invoice_import_files_paired_fk FOREIGN KEY (paired_with, import_id)
    REFERENCES fiscal.invoice_import_files (id, import_id) ON DELETE CASCADE,
  CONSTRAINT invoice_import_files_object CHECK ((sha256 IS NULL) = (size_bytes IS NULL)),
  CONSTRAINT invoice_import_files_no_object
    CHECK (sha256 IS NOT NULL OR (parent_file_id IS NOT NULL AND media = 'other'
                                  AND object_deleted_at IS NOT NULL)),
  CONSTRAINT invoice_import_files_other_media CHECK (media <> 'other' OR sha256 IS NULL),
  CONSTRAINT invoice_import_files_coded
    CHECK (result_code IS NOT NULL OR status IN ('expanding', 'expanded', 'discarded')),
  CONSTRAINT invoice_import_files_zip_entry CHECK (parent_file_id IS NULL OR media <> 'zip')
);

CREATE TABLE fiscal.invoice_import_idempotency (
  company_id   UUID NOT NULL,
  import_id    UUID NOT NULL,
  caller_kind  TEXT NOT NULL CHECK (caller_kind IN ('user', 'integration')),
  caller_id    UUID NOT NULL,
  key          UUID NOT NULL,
  request_hash TEXT NOT NULL CHECK (request_hash ~ '^[0-9a-f]{64}$'),
  file_id      UUID NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (company_id, import_id, caller_kind, caller_id, key),
  CONSTRAINT invoice_import_idempotency_import_fk FOREIGN KEY (import_id, company_id)
    REFERENCES fiscal.invoice_imports (id, company_id) ON DELETE CASCADE
);
CREATE INDEX invoice_import_idempotency_caller_idx
  ON fiscal.invoice_import_idempotency (company_id, caller_kind, caller_id, key);

CREATE UNIQUE INDEX invoice_import_files_same_bytes_key
  ON fiscal.invoice_import_files (import_id, sha256) WHERE status <> 'discarded';
CREATE INDEX invoice_import_files_key_idx ON fiscal.invoice_import_files (import_id, access_key);
CREATE INDEX invoice_import_files_parent_idx
  ON fiscal.invoice_import_files (parent_file_id) WHERE parent_file_id IS NOT NULL;
CREATE INDEX invoice_import_files_expanding_idx
  ON fiscal.invoice_import_files (expand_attempts, created_at, id) WHERE status = 'expanding';

CREATE TABLE fiscal.received_invoice_details (
  invoice_id        UUID PRIMARY KEY,
  company_id        UUID NOT NULL,
  company_role      TEXT NOT NULL CHECK (company_role IN ('recipient', 'issuer')),
  source            TEXT NOT NULL CHECK (source IN ('xml', 'pdf_typed')),
  signature         TEXT NOT NULL CHECK (signature IN (
    'valid', 'valid_legacy_chain', 'valid_unchained', 'invalid', 'absent')),
  signature_problem TEXT NULL CHECK (signature_problem IN (
    'malformed', 'unsupported_algorithm', 'reference_mismatch', 'digest_mismatch',
    'bad_signature', 'signer_not_issuer', 'certificate_not_valid_at_issue', 'untrusted_chain')),
  signature_kept_by UUID NULL,
  signature_kept_at TIMESTAMPTZ NULL,
  protocol_status   SMALLINT NULL CHECK (protocol_status BETWEEN 100 AND 999),
  protocol_number   TEXT NULL CHECK (char_length(protocol_number) BETWEEN 1 AND 20),
  import_id         UUID NULL,
  duplicatas        TEXT NOT NULL CHECK (duplicatas IN ('none', 'read', 'unreadable')),
  signed_digest     TEXT NULL CHECK (char_length(signed_digest) BETWEEN 1 AND 128),
  CONSTRAINT received_invoice_details_invoice_fk FOREIGN KEY (invoice_id, company_id)
    REFERENCES fiscal.invoices (id, company_id) ON DELETE CASCADE,
  CONSTRAINT received_invoice_details_kept CHECK (
    source = 'pdf_typed' OR signature IN ('valid', 'valid_legacy_chain')
    OR (signature_kept_by IS NOT NULL AND signature_kept_at IS NOT NULL)),
  CONSTRAINT received_invoice_details_kept_pair
    CHECK ((signature_kept_by IS NULL) = (signature_kept_at IS NULL)),
  CONSTRAINT received_invoice_details_problem
    CHECK ((signature = 'invalid') = (signature_problem IS NOT NULL)),
  CONSTRAINT received_invoice_details_typed
    CHECK (source <> 'pdf_typed' OR (signature = 'absent' AND duplicatas = 'none'
                                     AND signed_digest IS NULL AND protocol_status IS NULL)),
  CONSTRAINT received_invoice_details_protocol
    CHECK (protocol_number IS NULL OR protocol_status IS NOT NULL)
);

CREATE TABLE fiscal.invoice_duplicatas (
  invoice_id UUID NOT NULL,
  position   SMALLINT NOT NULL CHECK (position BETWEEN 1 AND 120),
  company_id UUID NOT NULL,
  number     TEXT NULL CHECK (char_length(number) BETWEEN 1 AND 60),
  due_on     DATE NOT NULL,
  amount     BIGINT NOT NULL CHECK (amount > 0),
  PRIMARY KEY (invoice_id, position),
  CONSTRAINT invoice_duplicatas_invoice_fk FOREIGN KEY (invoice_id, company_id)
    REFERENCES fiscal.invoices (id, company_id) ON DELETE CASCADE
);

CREATE TABLE fiscal.pending_object_deletions (
  storage_key TEXT PRIMARY KEY CHECK (storage_key ~ '^fiscal/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'),
  company_id  UUID NOT NULL,
  reason      TEXT NOT NULL CHECK (reason IN ('retention', 'owner_purge', 'replace', 'batch_expiry')),
  import_id   UUID NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  CONSTRAINT pending_object_deletions_company_folder
    CHECK (storage_key LIKE 'fiscal/' || company_id || '/%')
);

CREATE INDEX pending_object_deletions_created_idx ON fiscal.pending_object_deletions (created_at);
CREATE INDEX pending_object_deletions_import_idx
  ON fiscal.pending_object_deletions (import_id) WHERE import_id IS NOT NULL;
