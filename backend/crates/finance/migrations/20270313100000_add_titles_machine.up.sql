-- The machine a bill typed by hand is for (27-16). Nothing reads or writes it yet. Only adds; no row
-- changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles ADD COLUMN machine_id UUID;
