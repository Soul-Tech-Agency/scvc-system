SET LOCAL lock_timeout = '5s';

CREATE TABLE tasks.areas (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  name        TEXT NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ
);

CREATE UNIQUE INDEX areas_name_key ON tasks.areas (company_id, lower(name)) WHERE deleted_at IS NULL;
CREATE INDEX areas_company_id_idx ON tasks.areas (company_id);

CREATE TABLE tasks.sectors (
  id               UUID PRIMARY KEY,
  company_id       UUID NOT NULL,
  area_id          UUID NOT NULL REFERENCES tasks.areas (id),
  name             TEXT NOT NULL,
  what_to_look_at  TEXT,
  frequency_days   INTEGER NOT NULL CHECK (frequency_days BETWEEN 1 AND 365),
  created_at       TIMESTAMPTZ NOT NULL,
  deleted_at       TIMESTAMPTZ
);

CREATE UNIQUE INDEX sectors_name_key ON tasks.sectors (company_id, lower(name)) WHERE deleted_at IS NULL;
CREATE INDEX sectors_area_id_idx ON tasks.sectors (area_id);
CREATE INDEX sectors_company_id_idx ON tasks.sectors (company_id);

CREATE TABLE tasks.sector_caretakers (
  sector_id  UUID NOT NULL REFERENCES tasks.sectors (id) ON DELETE CASCADE,
  user_id    UUID NOT NULL,
  position   SMALLINT NOT NULL CHECK (position >= 0),
  PRIMARY KEY (sector_id, user_id)
);

CREATE TABLE tasks.task_sequences (
  company_id   UUID PRIMARY KEY,
  last_number  BIGINT NOT NULL CHECK (last_number > 0)
);

CREATE TABLE tasks.tasks (
  id             UUID PRIMARY KEY,
  company_id     UUID NOT NULL,
  number         BIGINT NOT NULL CHECK (number > 0),
  title          TEXT NOT NULL,
  description    TEXT,
  notes          TEXT,
  area_id        UUID NOT NULL REFERENCES tasks.areas (id),
  sector_id      UUID REFERENCES tasks.sectors (id),
  requester_id   UUID NOT NULL,
  priority       TEXT NOT NULL CHECK (priority IN ('high', 'medium', 'low')),
  deadline       DATE,
  status         TEXT NOT NULL CHECK (status IN ('to_do', 'in_progress', 'done', 'canceled')),
  concluded_on   DATE,
  cancel_reason  TEXT,
  origin         TEXT NOT NULL CHECK (origin IN ('manual', 'observation')),
  origin_id      UUID,
  version        BIGINT NOT NULL DEFAULT 0,
  created_at     TIMESTAMPTZ NOT NULL,
  CONSTRAINT tasks_number_key UNIQUE (company_id, number),
  CONSTRAINT tasks_origin_id_check CHECK ((origin = 'manual') = (origin_id IS NULL)),
  CONSTRAINT tasks_concluded_on_check CHECK ((status = 'done') = (concluded_on IS NOT NULL)),
  CONSTRAINT tasks_cancel_reason_check CHECK ((status = 'canceled') = (cancel_reason IS NOT NULL))
);

CREATE UNIQUE INDEX tasks_origin_id_key ON tasks.tasks (origin_id) WHERE origin = 'observation';
CREATE INDEX tasks_company_id_status_idx ON tasks.tasks (company_id, status);
CREATE INDEX tasks_deadline_idx ON tasks.tasks (deadline);

CREATE TABLE tasks.task_responsibles (
  task_id   UUID NOT NULL REFERENCES tasks.tasks (id) ON DELETE CASCADE,
  user_id   UUID NOT NULL,
  position  SMALLINT NOT NULL CHECK (position >= 0),
  PRIMARY KEY (task_id, user_id)
);

CREATE INDEX task_responsibles_user_id_idx ON tasks.task_responsibles (user_id);

CREATE TABLE tasks.observations (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  date          DATE NOT NULL,
  record_of     TEXT NOT NULL CHECK (record_of IN ('inspection', 'task')),
  record_of_id  UUID,
  sector_id     UUID REFERENCES tasks.sectors (id),
  point         TEXT,
  text          TEXT NOT NULL,
  situation     TEXT NOT NULL CHECK (situation IN ('ok', 'done', 'minor', 'moderate', 'severe')),
  author_id     UUID NOT NULL,
  version       BIGINT NOT NULL DEFAULT 0,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT observations_record_of_id_check CHECK ((record_of = 'inspection') = (record_of_id IS NULL)),
  CONSTRAINT observations_sector_id_check CHECK (record_of <> 'inspection' OR sector_id IS NOT NULL)
);

CREATE INDEX observations_company_id_date_idx ON tasks.observations (company_id, date);
CREATE INDEX observations_sector_id_date_idx ON tasks.observations (sector_id, date);
CREATE INDEX observations_record_of_id_idx ON tasks.observations (record_of_id);

CREATE TABLE tasks.inbox (
  event_id      UUID NOT NULL,
  subscriber    TEXT NOT NULL,
  processed_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
