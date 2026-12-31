-- Why a person removed the ticket and who did it. The ticket itself is never deleted.
-- NULL: not removed, or removed before the reason was asked. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  ADD COLUMN removal_reason TEXT,
  ADD COLUMN removed_by_user_id UUID;
