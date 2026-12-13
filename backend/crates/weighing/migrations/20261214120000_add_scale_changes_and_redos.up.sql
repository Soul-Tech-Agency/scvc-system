-- ADR 0008 Delta 1 §4, Revisions 1 to 4 (slice B3): tickets changed at the
-- scale (the change episodes), each correction's history field by field, the
-- harvest a posting landed on, and the pairs of a ticket deleted and redone
-- at the scale. Additive only: two new tables and nullable columns, or a
-- column with a constant default; no row is changed. The two checks on the
-- existing tables are NOT VALID: their new columns are null or false on every
-- existing row, so no row can break them, and the tables are not scanned.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_corrections
  ADD COLUMN source TEXT,
  ADD COLUMN changes JSONB,
  ADD COLUMN scale_change_id UUID,
  ADD CONSTRAINT ticket_corrections_source_check
    CHECK (source IS NULL OR source IN ('user', 'scale', 'scale_transport', 'scale_redo'))
    NOT VALID;

ALTER TABLE weighing.ticket_stock
  ADD COLUMN posted_harvest_id UUID,
  ADD COLUMN posted_harvest_known BOOLEAN NOT NULL DEFAULT false,
  ADD CONSTRAINT ticket_stock_posted_harvest_check
    CHECK (posted_harvest_known OR posted_harvest_id IS NULL)
    NOT VALID;

CREATE TABLE weighing.ticket_scale_changes (
  id                    UUID PRIMARY KEY,
  ticket_id             UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  event_id              TEXT,
  fingerprint           TEXT NOT NULL,
  changes               JSONB NOT NULL,
  detected_at           TIMESTAMPTZ NOT NULL,
  changed_at_scale_at   TIMESTAMPTZ,
  status                TEXT NOT NULL,
  reasons               TEXT[] NOT NULL DEFAULT '{}',
  automatic             BOOLEAN NOT NULL DEFAULT false,
  links                 JSONB NOT NULL DEFAULT '[]',
  date_harvest_id       UUID,
  date_harvest_known    BOOLEAN NOT NULL DEFAULT false,
  reversal_requested_at TIMESTAMPTZ,
  reversed_at           TIMESTAMPTZ,
  applied_at            TIMESTAMPTZ,
  resolved_at           TIMESTAMPTZ,
  resolved_by_user_id   UUID,
  created_at            TIMESTAMPTZ NOT NULL,
  CONSTRAINT ticket_scale_changes_status_check
    CHECK (status IN ('open', 'in_review', 'reverting', 'applied', 'declined', 'superseded')),
  CONSTRAINT ticket_scale_changes_changes_check
    CHECK (jsonb_typeof(changes) = 'array' AND jsonb_array_length(changes) > 0),
  CONSTRAINT ticket_scale_changes_resolved_check
    CHECK ((resolved_at IS NULL) = (resolved_by_user_id IS NULL)),
  CONSTRAINT ticket_scale_changes_applied_check
    CHECK ((status = 'applied') = (applied_at IS NOT NULL)),
  CONSTRAINT ticket_scale_changes_date_harvest_check
    CHECK (date_harvest_known OR date_harvest_id IS NULL)
);

CREATE UNIQUE INDEX ticket_scale_changes_pending_key
  ON weighing.ticket_scale_changes (ticket_id)
  WHERE status IN ('open', 'in_review', 'reverting');

CREATE INDEX ticket_scale_changes_status_idx
  ON weighing.ticket_scale_changes (status)
  WHERE status IN ('open', 'in_review', 'reverting');

CREATE INDEX ticket_scale_changes_ticket_idx
  ON weighing.ticket_scale_changes (ticket_id, detected_at);

CREATE INDEX ticket_scale_changes_reversal_idx
  ON weighing.ticket_scale_changes (reversal_requested_at)
  WHERE automatic;

CREATE TABLE weighing.ticket_scale_redos (
  id                  UUID PRIMARY KEY,
  old_ticket_id       UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  new_ticket_id       UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  status              TEXT NOT NULL,
  matched_on          TEXT[] NOT NULL DEFAULT '{}',
  suggested_at        TIMESTAMPTZ NOT NULL,
  resolved_at         TIMESTAMPTZ,
  resolved_by_user_id UUID,
  CONSTRAINT ticket_scale_redos_status_check
    CHECK (status IN ('suggested', 'confirmed', 'rejected')),
  CONSTRAINT ticket_scale_redos_other_check
    CHECK (old_ticket_id <> new_ticket_id),
  CONSTRAINT ticket_scale_redos_resolved_check
    CHECK ((status = 'suggested') = (resolved_at IS NULL)
           AND (resolved_by_user_id IS NULL OR resolved_at IS NOT NULL)),
  CONSTRAINT ticket_scale_redos_matched_on_check
    CHECK (matched_on <@ ARRAY['scale_code', 'tractor_plate', 'first_weighing_at', 'manual']::TEXT[])
);

CREATE UNIQUE INDEX ticket_scale_redos_old_key
  ON weighing.ticket_scale_redos (old_ticket_id) WHERE status <> 'rejected';

CREATE UNIQUE INDEX ticket_scale_redos_new_key
  ON weighing.ticket_scale_redos (new_ticket_id) WHERE status <> 'rejected';

CREATE INDEX ticket_scale_redos_old_idx ON weighing.ticket_scale_redos (old_ticket_id);

CREATE INDEX ticket_scale_redos_new_idx ON weighing.ticket_scale_redos (new_ticket_id);
