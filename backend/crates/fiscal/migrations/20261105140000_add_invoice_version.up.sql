SET LOCAL lock_timeout = '5s';

ALTER TABLE fiscal.invoices ADD COLUMN version BIGINT NOT NULL DEFAULT 0;
