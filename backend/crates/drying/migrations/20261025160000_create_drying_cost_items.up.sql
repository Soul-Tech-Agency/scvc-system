SET LOCAL lock_timeout = '5s';

CREATE TABLE drying.cost_items (
  company_id  UUID NOT NULL,
  category_id UUID NOT NULL,
  share       SMALLINT NOT NULL CHECK (share BETWEEN 1 AND 100),
  position    SMALLINT NOT NULL CHECK (position >= 0),
  PRIMARY KEY (company_id, category_id)
);

CREATE TABLE drying.inbox (
  event_id     UUID NOT NULL,
  subscriber   TEXT NOT NULL,
  processed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (event_id, subscriber)
);
