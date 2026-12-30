SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  DROP COLUMN removed_by_user_id,
  DROP COLUMN removal_reason;
