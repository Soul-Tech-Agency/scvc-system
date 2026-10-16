SET LOCAL lock_timeout = '5s';

CREATE TABLE data_export.company_exports (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  purge_request_id    UUID NOT NULL,
  company_name        TEXT NOT NULL,
  requested_by        UUID NOT NULL,
  owner_ids           UUID[] NOT NULL,
  status              TEXT NOT NULL CHECK (status IN ('building', 'ready', 'expired')),
  attempts            INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
  last_error          TEXT,
  next_attempt_at     TIMESTAMPTZ,
  ready_at            TIMESTAMPTZ,
  expires_at          TIMESTAMPTZ,
  requester_purged_at TIMESTAMPTZ,
  created_at          TIMESTAMPTZ NOT NULL,
  CHECK ((status = 'building') = (ready_at IS NULL)),
  CHECK ((ready_at IS NULL) = (expires_at IS NULL)),
  CHECK ((last_error IS NULL) = (next_attempt_at IS NULL)),
  CHECK (status = 'building' OR next_attempt_at IS NULL)
);

CREATE UNIQUE INDEX company_exports_purge_request_id_key ON data_export.company_exports (purge_request_id);
CREATE INDEX company_exports_requested_by_idx ON data_export.company_exports (requested_by, created_at DESC, id DESC);
CREATE INDEX company_exports_building_idx ON data_export.company_exports (created_at, id) WHERE status = 'building';

CREATE TABLE data_export.export_files (
  export_id  UUID PRIMARY KEY REFERENCES data_export.company_exports (id),
  key        TEXT NOT NULL,
  name       TEXT NOT NULL,
  size_bytes BIGINT NOT NULL CHECK (size_bytes >= 0),
  sha256     TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$')
);

CREATE TABLE data_export.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
