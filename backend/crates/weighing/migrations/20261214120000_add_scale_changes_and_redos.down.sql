-- One-way once tickets hold the data: this drops for good the change
-- episodes held from the scale, the pairs of tickets deleted and redone, each
-- correction's origin and before/after history, and the harvest each posting
-- landed on; running the up file again restores none of them. Roll forward.
SET LOCAL lock_timeout = '5s';

DROP TABLE weighing.ticket_scale_redos;

DROP TABLE weighing.ticket_scale_changes;

ALTER TABLE weighing.ticket_stock
  DROP CONSTRAINT ticket_stock_posted_harvest_check,
  DROP COLUMN posted_harvest_known,
  DROP COLUMN posted_harvest_id;

ALTER TABLE weighing.ticket_corrections
  DROP CONSTRAINT ticket_corrections_source_check,
  DROP COLUMN scale_change_id,
  DROP COLUMN changes,
  DROP COLUMN source;
