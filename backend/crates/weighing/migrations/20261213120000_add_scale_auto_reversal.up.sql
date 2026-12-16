-- ADR 0008 Delta 1, Revisions 1 to 4 (slice B2): the automatic path of a
-- ticket deleted at the scale. The links found when an episode went to review
-- (a snapshot), when they were last checked, when the scale's responsible was
-- told, when the owners were told of the daily cap, and the daily summaries
-- sent. Additive only: nullable columns or a column with a constant default,
-- one new table; no row is changed.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_scale_removals
  ADD COLUMN links JSONB NOT NULL DEFAULT '[]',
  ADD COLUMN links_checked_at TIMESTAMPTZ,
  ADD COLUMN notified_at TIMESTAMPTZ;

ALTER TABLE weighing.scales
  ADD COLUMN auto_cap_notified_at TIMESTAMPTZ;

CREATE TABLE weighing.scale_auto_reversal_summaries (
  scale_id UUID NOT NULL REFERENCES weighing.scales (id) ON DELETE CASCADE,
  day      DATE NOT NULL,
  sent_at  TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (scale_id, day)
);
