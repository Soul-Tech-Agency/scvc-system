-- no-transaction
-- The entries whose discounts wait for a check: the summary every open tab reads, and the list.
-- CONCURRENTLY must be the only statement of the file.
CREATE INDEX CONCURRENTLY IF NOT EXISTS tickets_single_discount_waiting_idx
  ON weighing.tickets (company_id, second_weighing_at DESC, id DESC)
  WHERE deleted_at IS NULL AND direction = 'inbound' AND single_discount_approved_at IS NULL
    AND (warns_single_discount OR warns_no_discount);
