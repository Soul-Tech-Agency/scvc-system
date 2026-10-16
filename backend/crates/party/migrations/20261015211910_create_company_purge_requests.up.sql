SET LOCAL lock_timeout = '5s';

CREATE TABLE party.company_purge_requests (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL REFERENCES party.companies (id),
  requested_by UUID NOT NULL,
  channel      TEXT NOT NULL CHECK (channel IN ('email', 'whatsapp')),
  status       TEXT NOT NULL CHECK (status IN ('awaiting_code', 'scheduled', 'canceled', 'exporting')),
  purge_at     TIMESTAMPTZ,
  canceled_by  UUID,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT company_purge_requests_purge_at_check CHECK (
    (status = 'awaiting_code' AND purge_at IS NULL)
    OR (status IN ('scheduled', 'exporting') AND purge_at IS NOT NULL)
    OR status = 'canceled'
  ),
  CONSTRAINT company_purge_requests_canceled_by_check CHECK (canceled_by IS NULL OR status = 'canceled')
);

CREATE UNIQUE INDEX company_purge_requests_active_key ON party.company_purge_requests (company_id)
  WHERE status IN ('awaiting_code', 'scheduled', 'exporting');
CREATE INDEX company_purge_requests_company_idx ON party.company_purge_requests (company_id);
CREATE INDEX company_purge_requests_due_idx ON party.company_purge_requests (purge_at)
  WHERE status = 'scheduled';
