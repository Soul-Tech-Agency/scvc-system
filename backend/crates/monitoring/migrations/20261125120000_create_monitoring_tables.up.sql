SET LOCAL lock_timeout = '5s';

CREATE TABLE monitoring.cameras (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  name                TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
  location            TEXT CHECK (char_length(location) BETWEEN 1 AND 100),
  retention_days      SMALLINT NOT NULL DEFAULT 7 CHECK (retention_days BETWEEN 1 AND 30),
  publish_secret_hash TEXT NOT NULL CHECK (publish_secret_hash ~ '^[0-9a-f]{64}$'),
  secret_rotated_at   TIMESTAMPTZ NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  deleted_at          TIMESTAMPTZ,
  UNIQUE (id, company_id)
);

CREATE UNIQUE INDEX cameras_company_name_key ON monitoring.cameras (company_id, name)
  WHERE deleted_at IS NULL;
CREATE INDEX cameras_company_list_idx ON monitoring.cameras (company_id, created_at DESC, id DESC)
  WHERE deleted_at IS NULL;

CREATE TABLE monitoring.camera_stream_events (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  camera_id   UUID NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('publish_started', 'publish_stopped', 'publish_rejected')),
  reason      TEXT CHECK (reason IN ('invalid_credential', 'camera_removed', 'codec_not_supported', 'media_server_unreachable')),
  codec       TEXT CHECK (char_length(codec) <= 32),
  has_audio   BOOLEAN,
  remote_ip   TEXT CHECK (char_length(remote_ip) <= 64),
  occurred_at TIMESTAMPTZ NOT NULL,
  FOREIGN KEY (camera_id, company_id) REFERENCES monitoring.cameras (id, company_id),
  CHECK (
    (kind = 'publish_started' AND reason IS NULL)
    OR (kind = 'publish_stopped' AND (reason IS NULL OR reason = 'media_server_unreachable'))
    OR (kind = 'publish_rejected' AND reason IS NOT NULL
        AND reason IN ('invalid_credential', 'camera_removed', 'codec_not_supported'))
  ),
  CHECK ((kind = 'publish_started') = (has_audio IS NOT NULL))
);

CREATE INDEX camera_stream_events_state_idx
  ON monitoring.camera_stream_events (camera_id, occurred_at DESC, id DESC)
  WHERE kind IN ('publish_started', 'publish_stopped');
CREATE INDEX camera_stream_events_rejection_idx
  ON monitoring.camera_stream_events (camera_id, reason, occurred_at DESC, id DESC)
  WHERE kind = 'publish_rejected';
CREATE INDEX camera_stream_events_company_idx
  ON monitoring.camera_stream_events (company_id, camera_id);

CREATE TABLE monitoring.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
