-- The ticket's entry whose grain a harvest correction moved, so undoing the entry takes the grain
-- from where it is (user, 2026-12-30). A new nullable column: no existing row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements ADD COLUMN moved_entry_id UUID;
