-- The warning of an inbound ticket with a single kind of discount, and who said it is right.
-- Tickets already registered stay false and are never warned about. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  ADD COLUMN warns_single_discount BOOLEAN NOT NULL DEFAULT false,
  ADD COLUMN single_discount_approved_at TIMESTAMPTZ,
  ADD COLUMN single_discount_approved_by_user_id UUID,
  ADD COLUMN single_discount_reason TEXT;
