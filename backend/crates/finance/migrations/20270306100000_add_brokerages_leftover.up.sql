-- COR-P5 and the late loads (user, 2026-12-30): what was decided about what a paid broker still had to
-- receive when he left, given up (dropped) or passed on to the next one (passed). NULL while he is on
-- the contract, and when he kept all of it. Only adds; no row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.brokerages
  ADD COLUMN leftover TEXT
    CONSTRAINT brokerages_leftover_check CHECK (leftover IN ('dropped', 'passed'));
