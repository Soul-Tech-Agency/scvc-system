SET LOCAL lock_timeout = '5s';

CREATE TABLE weighing.scale_events (
  scale_id    UUID NOT NULL,
  event_id    TEXT NOT NULL,
  ticket_id   UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  fingerprint TEXT NOT NULL,
  received_at TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (scale_id, event_id)
);

CREATE INDEX scale_events_ticket_id_idx ON weighing.scale_events (ticket_id);
