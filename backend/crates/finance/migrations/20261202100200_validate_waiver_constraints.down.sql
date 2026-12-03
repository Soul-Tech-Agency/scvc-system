SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.service_ticket_links ALTER COLUMN measured_grams DROP NOT NULL;
