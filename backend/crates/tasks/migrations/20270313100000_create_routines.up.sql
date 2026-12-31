SET LOCAL lock_timeout = '5s';

-- Every reference cascades, so deleting a company's areas, sectors and observations also deletes
-- its routines and runs. Nothing else deletes those rows: they are removed with deleted_at.
CREATE TABLE tasks.routines (
  id            UUID        PRIMARY KEY,
  company_id    UUID        NOT NULL,
  title         TEXT        NOT NULL,
  area_id       UUID        NOT NULL REFERENCES tasks.areas (id) ON DELETE CASCADE,
  sector_id     UUID        NULL REFERENCES tasks.sectors (id) ON DELETE CASCADE,
  recurrence    TEXT        NOT NULL,
  every_days    INTEGER     NULL,
  weekdays      SMALLINT[]  NULL,
  start_date    DATE        NOT NULL,
  applies_from  DATE        NOT NULL,
  version       BIGINT      NOT NULL DEFAULT 0,
  created_at    TIMESTAMPTZ NOT NULL,
  deleted_at    TIMESTAMPTZ NULL,
  CONSTRAINT routines_recurrence_check CHECK (recurrence IN ('daily', 'every_n_days', 'weekly')),
  CONSTRAINT routines_every_days_check CHECK (
    (recurrence = 'every_n_days') = (every_days IS NOT NULL)
    AND (every_days IS NULL OR every_days BETWEEN 2 AND 365)
  ),
  CONSTRAINT routines_weekdays_check CHECK (
    (recurrence = 'weekly') = (weekdays IS NOT NULL)
    AND (weekdays IS NULL
         OR (cardinality(weekdays) > 0 AND weekdays <@ ARRAY[1, 2, 3, 4, 5, 6, 7]::SMALLINT[]))
  )
);

CREATE INDEX routines_company_id_idx ON tasks.routines (company_id);

CREATE TABLE tasks.routine_responsibles (
  routine_id  UUID      NOT NULL REFERENCES tasks.routines (id) ON DELETE CASCADE,
  user_id     UUID      NULL,
  partner_id  UUID      NULL,
  position    SMALLINT  NOT NULL,
  CONSTRAINT routine_responsibles_one_person CHECK (num_nonnulls(user_id, partner_id) = 1)
);

CREATE UNIQUE INDEX routine_responsibles_routine_user_key
  ON tasks.routine_responsibles (routine_id, user_id);
CREATE UNIQUE INDEX routine_responsibles_routine_partner_key
  ON tasks.routine_responsibles (routine_id, partner_id) WHERE partner_id IS NOT NULL;
CREATE INDEX routine_responsibles_user_id_idx
  ON tasks.routine_responsibles (user_id) WHERE user_id IS NOT NULL;
CREATE INDEX routine_responsibles_partner_id_idx
  ON tasks.routine_responsibles (partner_id) WHERE partner_id IS NOT NULL;

CREATE TABLE tasks.routine_items (
  id          UUID      PRIMARY KEY,
  routine_id  UUID      NOT NULL REFERENCES tasks.routines (id) ON DELETE CASCADE,
  position    SMALLINT  NOT NULL,
  text        TEXT      NOT NULL
);

CREATE INDEX routine_items_routine_id_idx ON tasks.routine_items (routine_id);

CREATE TABLE tasks.routine_runs (
  id            UUID        PRIMARY KEY,
  company_id    UUID        NOT NULL,
  routine_id    UUID        NOT NULL REFERENCES tasks.routines (id) ON DELETE CASCADE,
  day           DATE        NOT NULL,
  title         TEXT        NOT NULL,
  area_id       UUID        NOT NULL REFERENCES tasks.areas (id) ON DELETE CASCADE,
  sector_id     UUID        NULL REFERENCES tasks.sectors (id) ON DELETE CASCADE,
  status        TEXT        NOT NULL,
  concluded_by  UUID        NULL,
  concluded_at  TIMESTAMPTZ NULL,
  version       BIGINT      NOT NULL DEFAULT 0,
  created_at    TIMESTAMPTZ NOT NULL,
  CONSTRAINT routine_runs_routine_day_key UNIQUE (routine_id, day),
  CONSTRAINT routine_runs_status_check CHECK (status IN ('pending', 'done')),
  CONSTRAINT routine_runs_concluded_check CHECK (
    (status = 'done') = (concluded_by IS NOT NULL)
    AND (status = 'done') = (concluded_at IS NOT NULL)
  )
);

CREATE INDEX routine_runs_company_id_day_idx ON tasks.routine_runs (company_id, day);

CREATE TABLE tasks.routine_run_responsibles (
  run_id      UUID      NOT NULL REFERENCES tasks.routine_runs (id) ON DELETE CASCADE,
  user_id     UUID      NULL,
  partner_id  UUID      NULL,
  position    SMALLINT  NOT NULL,
  CONSTRAINT routine_run_responsibles_one_person CHECK (num_nonnulls(user_id, partner_id) = 1)
);

CREATE UNIQUE INDEX routine_run_responsibles_run_user_key
  ON tasks.routine_run_responsibles (run_id, user_id);
CREATE UNIQUE INDEX routine_run_responsibles_run_partner_key
  ON tasks.routine_run_responsibles (run_id, partner_id) WHERE partner_id IS NOT NULL;
CREATE INDEX routine_run_responsibles_user_id_idx
  ON tasks.routine_run_responsibles (user_id) WHERE user_id IS NOT NULL;
CREATE INDEX routine_run_responsibles_partner_id_idx
  ON tasks.routine_run_responsibles (partner_id) WHERE partner_id IS NOT NULL;

CREATE TABLE tasks.routine_run_items (
  run_id    UUID      NOT NULL REFERENCES tasks.routine_runs (id) ON DELETE CASCADE,
  item_id   UUID      NOT NULL,
  position  SMALLINT  NOT NULL,
  text      TEXT      NOT NULL,
  checked   BOOLEAN   NOT NULL DEFAULT false,
  PRIMARY KEY (run_id, item_id)
);

-- The run an observation is about. The observation itself is stored as an inspection of its sector.
CREATE TABLE tasks.routine_run_observations (
  observation_id  UUID  PRIMARY KEY REFERENCES tasks.observations (id) ON DELETE CASCADE,
  run_id          UUID  NOT NULL REFERENCES tasks.routine_runs (id) ON DELETE CASCADE
);

CREATE INDEX routine_run_observations_run_id_idx ON tasks.routine_run_observations (run_id);
