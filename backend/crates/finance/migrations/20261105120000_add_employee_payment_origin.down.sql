SET LOCAL lock_timeout = '5s';

-- Development only: this loses which payments the system launched.
DROP INDEX finance.employee_payments_origin_key;
ALTER TABLE finance.employee_payments
  DROP CONSTRAINT employee_payments_origin_check,
  DROP CONSTRAINT employee_payments_origin_kind_check,
  DROP COLUMN origin_id,
  DROP COLUMN origin;
