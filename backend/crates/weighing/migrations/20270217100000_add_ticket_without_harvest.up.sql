-- A person's choice that a ticket belongs to no harvest, apart from "the stock picks it"
-- (`harvest_id` null). Every ticket already here stays false. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock ADD COLUMN without_harvest BOOLEAN NOT NULL DEFAULT false;
