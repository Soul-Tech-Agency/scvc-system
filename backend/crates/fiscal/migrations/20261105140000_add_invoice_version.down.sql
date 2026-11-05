SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.invoices DROP COLUMN version;
