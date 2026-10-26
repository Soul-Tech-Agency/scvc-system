SET LOCAL lock_timeout = '5s';

CREATE TABLE tasks.attachments (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  observation_id  UUID NOT NULL REFERENCES tasks.observations (id),
  kind            TEXT NOT NULL CHECK (kind IN ('photo', 'video')),
  content_type    TEXT NOT NULL CHECK (content_type IN ('image/jpeg', 'image/png', 'image/webp', 'video/mp4', 'video/quicktime', 'video/webm')),
  size_bytes      BIGINT NOT NULL CHECK (size_bytes > 0),
  sha256          TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  uploaded_by     UUID NOT NULL,
  uploaded_at     TIMESTAMPTZ NOT NULL,
  removed_by      UUID,
  removed_at      TIMESTAMPTZ,
  CONSTRAINT attachments_removal_check CHECK ((removed_by IS NULL) = (removed_at IS NULL)),
  CONSTRAINT attachments_kind_content_type_check CHECK ((kind = 'photo') = (content_type LIKE 'image/%'))
);

CREATE INDEX attachments_observation_id_idx ON tasks.attachments (observation_id);
CREATE INDEX attachments_company_id_idx ON tasks.attachments (company_id);
