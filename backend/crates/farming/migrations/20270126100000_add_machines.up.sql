SET LOCAL lock_timeout = '5s';

CREATE TABLE farming.machines (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  name            TEXT NOT NULL,
  kind            TEXT NOT NULL CONSTRAINT machines_kind_check
                  CHECK (kind IN ('tractor', 'harvester', 'sprayer', 'planter', 'truck', 'other')),
  identification  TEXT,
  active          BOOLEAN NOT NULL DEFAULT true,
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX machines_name_key ON farming.machines (company_id, lower(name));
