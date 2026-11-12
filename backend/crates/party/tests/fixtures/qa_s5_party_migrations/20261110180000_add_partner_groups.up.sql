SET LOCAL lock_timeout = '5s';

CREATE TABLE party.partner_groups (
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  name            TEXT NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 120),
  normalized_name TEXT NOT NULL,
  version         BIGINT NOT NULL DEFAULT 0,
  created_at      TIMESTAMPTZ NOT NULL,
  deleted_at      TIMESTAMPTZ,
  CONSTRAINT partner_groups_id_company_key UNIQUE (id, company_id)
);

CREATE UNIQUE INDEX partner_groups_name_key
  ON party.partner_groups (company_id, normalized_name) WHERE deleted_at IS NULL;

ALTER TABLE party.partners ADD COLUMN group_id UUID;

ALTER TABLE party.partners ADD CONSTRAINT partners_group_company_fkey
  FOREIGN KEY (group_id, company_id) REFERENCES party.partner_groups (id, company_id) NOT VALID;
