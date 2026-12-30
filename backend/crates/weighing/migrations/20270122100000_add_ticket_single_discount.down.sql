SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  DROP COLUMN single_discount_reason,
  DROP COLUMN single_discount_approved_by_user_id,
  DROP COLUMN single_discount_approved_at,
  DROP COLUMN warns_single_discount;
