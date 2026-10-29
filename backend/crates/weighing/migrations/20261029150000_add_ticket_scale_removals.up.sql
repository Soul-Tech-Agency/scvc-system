SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  ADD COLUMN last_presence_observed_at TIMESTAMPTZ,
  ADD COLUMN scale_removal_notified_at TIMESTAMPTZ;

CREATE TABLE weighing.ticket_scale_removals (
  id                  UUID PRIMARY KEY,
  ticket_id           UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  detected_at         TIMESTAMPTZ NOT NULL,
  removed_at_scale_at TIMESTAMPTZ,
  kept_at             TIMESTAMPTZ,
  kept_by_user_id     UUID,
  returned_at         TIMESTAMPTZ,
  created_at          TIMESTAMPTZ NOT NULL,
  CONSTRAINT ticket_scale_removals_detected_key UNIQUE (ticket_id, detected_at),
  CONSTRAINT ticket_scale_removals_kept_check CHECK ((kept_at IS NULL) = (kept_by_user_id IS NULL)),
  CONSTRAINT ticket_scale_removals_returned_check CHECK (returned_at IS NULL OR returned_at >= detected_at),
  CONSTRAINT ticket_scale_removals_kept_after_detected_check CHECK (kept_at IS NULL OR kept_at >= detected_at)
);

CREATE UNIQUE INDEX ticket_scale_removals_open_key ON weighing.ticket_scale_removals (ticket_id) WHERE returned_at IS NULL;
CREATE INDEX ticket_scale_removals_unkept_idx ON weighing.ticket_scale_removals (ticket_id) WHERE returned_at IS NULL AND kept_at IS NULL;
