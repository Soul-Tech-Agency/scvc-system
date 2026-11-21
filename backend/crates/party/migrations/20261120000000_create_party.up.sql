SET LOCAL lock_timeout = '5s';

CREATE TABLE party.users (
  id           UUID PRIMARY KEY,
  name         TEXT NOT NULL CHECK (btrim(name) <> ''),
  email        TEXT NOT NULL,
  phone        TEXT NOT NULL,
  document     VARCHAR(14) NOT NULL,
  confirmed_at TIMESTAMPTZ,
  created_at   TIMESTAMPTZ NOT NULL,
  deleted_at   TIMESTAMPTZ
);

CREATE UNIQUE INDEX users_email_key ON party.users (email) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX users_phone_key ON party.users (phone) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX users_document_key ON party.users (document) WHERE deleted_at IS NULL;
CREATE INDEX users_unconfirmed_idx ON party.users (created_at) WHERE confirmed_at IS NULL;

CREATE TABLE party.companies (
  id         UUID PRIMARY KEY,
  name       TEXT NOT NULL CHECK (btrim(name) <> ''),
  document   VARCHAR(14) NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('farm', 'grain_merchant')),
  version    BIGINT NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX companies_document_key ON party.companies (document) WHERE deleted_at IS NULL;

CREATE TABLE party.members (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL REFERENCES party.companies (id),
  user_id    UUID NOT NULL REFERENCES party.users (id),
  role       TEXT NOT NULL CHECK (role IN ('owner', 'restricted')),
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX members_company_user_key ON party.members (company_id, user_id) WHERE deleted_at IS NULL;
CREATE INDEX members_user_idx ON party.members (user_id);
CREATE INDEX members_company_idx ON party.members (company_id, created_at, id);

CREATE TABLE party.member_permissions (
  member_id  UUID NOT NULL REFERENCES party.members (id) ON DELETE CASCADE,
  permission TEXT NOT NULL,
  PRIMARY KEY (member_id, permission)
);

CREATE TABLE party.partners (
  id                 UUID PRIMARY KEY,
  company_id         UUID NOT NULL REFERENCES party.companies (id),
  name               TEXT NOT NULL CHECK (btrim(name) <> ''),
  normalized_name    TEXT NOT NULL,
  phone              TEXT NOT NULL,
  document           VARCHAR(14) NOT NULL,
  types              TEXT[] NOT NULL CHECK (
                       cardinality(types) > 0
                       AND types <@ ARRAY['customer', 'producer', 'carrier', 'grain_merchant', 'driver']::TEXT[]
                     ),
  state_registration TEXT,
  created_at         TIMESTAMPTZ NOT NULL,
  deleted_at         TIMESTAMPTZ
);

CREATE UNIQUE INDEX partners_company_document_key ON party.partners (company_id, document) WHERE deleted_at IS NULL;
CREATE INDEX partners_company_created_idx ON party.partners (company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL;

CREATE TABLE party.partner_addresses (
  partner_id UUID PRIMARY KEY REFERENCES party.partners (id) ON DELETE CASCADE,
  street     TEXT NOT NULL,
  number     TEXT NOT NULL,
  complement TEXT,
  district   TEXT NOT NULL,
  city       TEXT NOT NULL,
  city_code  CHAR(7) NOT NULL,
  state      CHAR(2) NOT NULL,
  zip        CHAR(8) NOT NULL
);

CREATE TABLE party.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
