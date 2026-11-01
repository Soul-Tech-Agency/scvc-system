SET LOCAL lock_timeout = '5s';

CREATE TABLE finance.contract_attachments (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  contract_id  UUID NOT NULL REFERENCES finance.contracts (id),
  kind         TEXT NOT NULL,
  content_type TEXT NOT NULL,
  size_bytes   BIGINT NOT NULL CHECK (size_bytes > 0),
  sha256       TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  uploaded_by  UUID NOT NULL,
  uploaded_at  TIMESTAMPTZ NOT NULL,
  removed_by   UUID,
  removed_at   TIMESTAMPTZ,
  CONSTRAINT contract_attachments_type_check CHECK (
    (kind = 'photo' AND content_type IN ('image/jpeg', 'image/png', 'image/webp'))
    OR (kind = 'document' AND content_type = 'application/pdf')
  ),
  CONSTRAINT contract_attachments_removal_check CHECK (
    (removed_by IS NULL) = (removed_at IS NULL)
  )
);

CREATE INDEX contract_attachments_contract_idx ON finance.contract_attachments (contract_id);

CREATE UNIQUE INDEX contract_attachments_sha256_idx
  ON finance.contract_attachments (contract_id, sha256)
  WHERE removed_at IS NULL;
