-- ADR 0034 D15.9 migration 3 (#84, Delta 11), slice S3-F1: titles_origin_check is validated by
-- S3-F2's migration 2, which widens it.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.withdrawals VALIDATE CONSTRAINT withdrawals_waived_quantity_check;
ALTER TABLE finance.service_ticket_links VALIDATE CONSTRAINT service_ticket_links_measured_grams_check;
ALTER TABLE finance.service_ticket_links ALTER COLUMN measured_grams SET NOT NULL;
