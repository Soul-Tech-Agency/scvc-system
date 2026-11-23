SET LOCAL lock_timeout = '5s';

CREATE TABLE dashboard.member_layouts (
  company_id UUID        NOT NULL,
  user_id    UUID        NOT NULL,
  id         UUID        NOT NULL UNIQUE,
  layout     JSONB       NOT NULL,
  version    INTEGER     NOT NULL DEFAULT 1,
  created_at TIMESTAMPTZ NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (company_id, user_id)
);

CREATE INDEX member_layouts_user_idx ON dashboard.member_layouts (user_id);

CREATE TABLE dashboard.company_layouts (
  company_id UUID        PRIMARY KEY,
  id         UUID        NOT NULL UNIQUE,
  layout     JSONB       NOT NULL,
  version    INTEGER     NOT NULL DEFAULT 1,
  created_at TIMESTAMPTZ NOT NULL,
  updated_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE dashboard.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
