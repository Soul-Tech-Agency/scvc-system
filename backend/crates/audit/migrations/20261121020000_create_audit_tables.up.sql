SET LOCAL lock_timeout = '5s';

CREATE TABLE audit.request_records (
  id            UUID NOT NULL,
  request_id    UUID NOT NULL,
  company_id    UUID,
  actor_kind    TEXT NOT NULL CHECK (actor_kind IN ('user', 'integration', 'anonymous')),
  actor_id      UUID,
  method        TEXT NOT NULL,
  route         TEXT NOT NULL,
  params        JSONB NOT NULL,
  status        SMALLINT NOT NULL CHECK (status BETWEEN 100 AND 599),
  duration_ms   INTEGER NOT NULL CHECK (duration_ms >= 0),
  ip            TEXT,
  user_agent    TEXT,
  occurred_at   TIMESTAMPTZ NOT NULL,
  anonymized_at TIMESTAMPTZ,
  PRIMARY KEY (id, occurred_at),
  CONSTRAINT request_records_actor_check CHECK ((actor_kind = 'anonymous') = (actor_id IS NULL))
) PARTITION BY RANGE (occurred_at);

CREATE INDEX request_records_company_idx ON audit.request_records (company_id, occurred_at, id);
CREATE INDEX request_records_actor_idx ON audit.request_records (actor_id);

CREATE TABLE audit.change_records (
  id              UUID NOT NULL,
  request_id      UUID,
  company_id      UUID,
  actor_kind      TEXT NOT NULL CHECK (actor_kind IN ('user', 'integration', 'system', 'anonymous')),
  actor_id        UUID,
  action          TEXT NOT NULL,
  entity          TEXT NOT NULL,
  entity_id       UUID NOT NULL,
  before          JSONB,
  after           JSONB,
  personal_fields TEXT[] NOT NULL,
  subject_ids     UUID[] NOT NULL,
  occurred_at     TIMESTAMPTZ NOT NULL,
  anonymized_at   TIMESTAMPTZ,
  PRIMARY KEY (id, occurred_at),
  CONSTRAINT change_records_actor_check
    CHECK ((actor_kind IN ('user', 'integration')) = (actor_id IS NOT NULL))
) PARTITION BY RANGE (occurred_at);

CREATE INDEX change_records_company_idx ON audit.change_records (company_id, occurred_at, id);
CREATE INDEX change_records_entity_idx ON audit.change_records (entity, entity_id);
CREATE INDEX change_records_actor_idx ON audit.change_records (actor_id);
CREATE INDEX change_records_subjects_idx ON audit.change_records USING GIN (subject_ids);

CREATE TABLE audit.purged_subjects (
  subject_hash   TEXT PRIMARY KEY,
  kind           TEXT NOT NULL CHECK (kind IN ('user', 'partner', 'company')),
  replacement_id UUID,
  purged_at      TIMESTAMPTZ NOT NULL,
  CONSTRAINT purged_subjects_replacement_check
    CHECK ((kind = 'company') = (replacement_id IS NULL))
);

CREATE TABLE audit.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
