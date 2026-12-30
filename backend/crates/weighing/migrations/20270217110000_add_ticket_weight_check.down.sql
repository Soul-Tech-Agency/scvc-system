SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  DROP COLUMN weight_checked_kg,
  DROP COLUMN weight_checked_by_user_id,
  DROP COLUMN weight_checked_at,
  DROP COLUMN warns_heavy_weight;
