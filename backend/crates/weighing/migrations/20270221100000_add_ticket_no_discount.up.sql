-- The warning of an inbound ticket with no discount at all, on corn and soybean. Tickets already
-- registered stay false and are never warned about. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets ADD COLUMN warns_no_discount BOOLEAN NOT NULL DEFAULT false;
