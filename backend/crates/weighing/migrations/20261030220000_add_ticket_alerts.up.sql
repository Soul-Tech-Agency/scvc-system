SET LOCAL lock_timeout = '5s';

CREATE TABLE weighing.ticket_alerts (
  ticket_id   UUID PRIMARY KEY REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  company_id  UUID NOT NULL,
  scale_id    UUID NOT NULL,
  status      TEXT NOT NULL CHECK (status IN ('held', 'sent', 'dropped')),
  reason      TEXT NOT NULL CHECK (reason IN ('immediate', 'catch_up', 'night', 'ceiling')),
  catch_up_id TEXT,
  due_at      TIMESTAMPTZ,
  created_at  TIMESTAMPTZ NOT NULL,
  settled_at  TIMESTAMPTZ,
  CONSTRAINT ticket_alerts_catch_up_id_check
    CHECK ((reason = 'catch_up') = (catch_up_id IS NOT NULL)),
  CONSTRAINT ticket_alerts_due_at_check
    CHECK ((reason = 'immediate') = (due_at IS NULL)),
  CONSTRAINT ticket_alerts_settled_at_check
    CHECK ((status = 'held') = (settled_at IS NULL))
);

CREATE INDEX ticket_alerts_held_due_idx ON weighing.ticket_alerts (due_at)
  WHERE status = 'held';

CREATE INDEX ticket_alerts_immediate_idx ON weighing.ticket_alerts (scale_id, settled_at)
  WHERE reason = 'immediate';
