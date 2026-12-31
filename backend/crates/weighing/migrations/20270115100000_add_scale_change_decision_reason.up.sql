-- Why a person applied a change made at the scale, or kept the system's version.
-- NULL: decided before the reason was asked, or not decided. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_scale_changes
  ADD COLUMN decision_reason TEXT;
