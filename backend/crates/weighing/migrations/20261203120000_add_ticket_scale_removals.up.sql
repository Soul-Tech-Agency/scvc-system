-- ADR 0008 (R1) and Delta 1 (R1', slice B1): the presence reports of the scale
-- app, the removal episodes with their review status and deletion reason, and
-- the scale's gates for the first load (ADR 0008 Revision 4: origin, outcome,
-- the episode's history). Additive only: two new tables, nullable
-- columns without default or backfill, nothing dropped or narrowed.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  ADD COLUMN last_presence_observed_at TIMESTAMPTZ;

ALTER TABLE weighing.scales
  ADD COLUMN auto_resolve_since TIMESTAMPTZ,
  ADD COLUMN auto_resolve_enabled_by_user_id UUID,
  ADD COLUMN presence_first_accepted_at TIMESTAMPTZ,
  ADD CONSTRAINT scales_auto_resolve_enabled_by_check
    CHECK ((auto_resolve_since IS NULL) = (auto_resolve_enabled_by_user_id IS NULL));

CREATE TABLE weighing.ticket_scale_removals (
  id                    UUID PRIMARY KEY,
  ticket_id             UUID NOT NULL REFERENCES weighing.tickets (id) ON DELETE CASCADE,
  status                TEXT NOT NULL,
  origin                TEXT NOT NULL DEFAULT 'app_report',
  outcome               TEXT NOT NULL DEFAULT 'pending',
  reasons               TEXT[] NOT NULL DEFAULT '{}',
  automatic             BOOLEAN NOT NULL DEFAULT false,
  detected_at           TIMESTAMPTZ NOT NULL,
  removed_at_scale_at   TIMESTAMPTZ,
  removed_by_scale_user TEXT,
  kept_at               TIMESTAMPTZ,
  kept_by_user_id       UUID,
  resolved_at           TIMESTAMPTZ,
  resolved_by_user_id   UUID,
  reversed_at           TIMESTAMPTZ,
  returned_at           TIMESTAMPTZ,
  reposted_at           TIMESTAMPTZ,
  reason                TEXT,
  reason_note           TEXT,
  reason_set_at         TIMESTAMPTZ,
  reason_set_by_user_id UUID,
  created_at            TIMESTAMPTZ NOT NULL,
  CONSTRAINT ticket_scale_removals_detected_key UNIQUE (ticket_id, detected_at),
  CONSTRAINT ticket_scale_removals_status_check
    CHECK (status IN ('open', 'reverting', 'in_review', 'excluded', 'kept', 'returned')),
  CONSTRAINT ticket_scale_removals_origin_check
    CHECK (origin IN ('app_report', 'reconciliation')),
  CONSTRAINT ticket_scale_removals_outcome_check
    CHECK (outcome IN ('pending', 'reversed_by_system', 'reversed_in_review', 'not_in_stock',
                       'already_reversed', 'kept', 'returned', 'returned_reposted')),
  CONSTRAINT ticket_scale_removals_outcome_status_check
    CHECK ((outcome = 'pending') = (status IN ('open', 'reverting', 'in_review'))
           AND (outcome IN ('reversed_by_system', 'reversed_in_review', 'not_in_stock',
                            'already_reversed')) = (status = 'excluded')
           AND (outcome = 'kept') = (status = 'kept')
           AND (outcome IN ('returned', 'returned_reposted')) = (status = 'returned')),
  CONSTRAINT ticket_scale_removals_resolved_check
    CHECK ((resolved_at IS NULL) = (resolved_by_user_id IS NULL)),
  CONSTRAINT ticket_scale_removals_removed_by_check
    CHECK (removed_by_scale_user IS NULL OR char_length(removed_by_scale_user) BETWEEN 1 AND 100),
  CONSTRAINT ticket_scale_removals_returned_status_check
    CHECK ((status = 'returned') = (returned_at IS NOT NULL)),
  CONSTRAINT ticket_scale_removals_kept_check
    CHECK ((kept_at IS NULL) = (kept_by_user_id IS NULL)),
  CONSTRAINT ticket_scale_removals_kept_status_check
    CHECK (status <> 'kept' OR kept_at IS NOT NULL),
  CONSTRAINT ticket_scale_removals_returned_check
    CHECK (returned_at IS NULL OR returned_at >= detected_at),
  CONSTRAINT ticket_scale_removals_kept_after_detected_check
    CHECK (kept_at IS NULL OR kept_at >= detected_at),
  CONSTRAINT ticket_scale_removals_reason_check
    CHECK (reason IN ('duplicate', 'wrong_producer', 'wrong_product', 'wrong_weight_redone',
                      'truck_cancelled', 'test', 'redone', 'other')),
  CONSTRAINT ticket_scale_removals_reason_note_check
    CHECK ((reason_note IS NOT NULL) = (reason IS NOT DISTINCT FROM 'other')
           AND (reason_note IS NULL OR char_length(reason_note) BETWEEN 1 AND 500)),
  CONSTRAINT ticket_scale_removals_reason_set_check
    CHECK ((reason IS NULL) = (reason_set_at IS NULL))
);

CREATE UNIQUE INDEX ticket_scale_removals_open_key
  ON weighing.ticket_scale_removals (ticket_id) WHERE returned_at IS NULL;

CREATE INDEX ticket_scale_removals_status_idx
  ON weighing.ticket_scale_removals (status)
  WHERE status IN ('open', 'reverting', 'in_review');

CREATE INDEX ticket_scale_removals_reason_pending_idx
  ON weighing.ticket_scale_removals (ticket_id)
  WHERE returned_at IS NULL AND reason IS NULL;

CREATE TABLE weighing.ticket_scale_removal_events (
  id          UUID PRIMARY KEY,
  episode_id  UUID NOT NULL REFERENCES weighing.ticket_scale_removals (id) ON DELETE CASCADE,
  at          TIMESTAMPTZ NOT NULL,
  kind        TEXT NOT NULL,
  actor_kind  TEXT NOT NULL,
  user_id     UUID,
  data        JSONB,
  CONSTRAINT ticket_scale_removal_events_kind_check
    CHECK (kind IN ('detected', 'to_review', 'reversal_requested', 'reversed', 'excluded', 'kept',
                    'returned', 'reposted', 'reason_set', 'reason_changed')),
  CONSTRAINT ticket_scale_removal_events_actor_check
    CHECK (actor_kind IN ('user', 'system', 'integration')
           AND (actor_kind = 'user') = (user_id IS NOT NULL))
);

CREATE INDEX ticket_scale_removal_events_episode_idx
  ON weighing.ticket_scale_removal_events (episode_id, at);
