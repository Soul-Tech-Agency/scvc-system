SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.invoices
  ADD COLUMN recorded_month DATE NULL,
  ADD COLUMN late_remark TEXT NULL;
