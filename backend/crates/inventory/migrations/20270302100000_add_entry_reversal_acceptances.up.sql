-- Who accepted undoing a ticket's entry whose grain was already used, and the balance that person
-- saw (EST-12, user, 2026-12-29). A new table: no existing row changes. A row goes with its
-- movement, so the company purge of a version that doesn't know the table takes it too.
SET LOCAL lock_timeout = '5s';

CREATE TABLE inventory.entry_reversal_acceptances (
  movement_id   UUID NOT NULL REFERENCES inventory.movements (id) ON DELETE CASCADE,
  accepted_by   UUID NOT NULL,
  company_id    UUID NOT NULL,
  harvest_id    UUID,
  balance_after BIGINT NOT NULL,
  accepted_at   TIMESTAMPTZ NOT NULL,
  PRIMARY KEY (movement_id, accepted_by)
);
