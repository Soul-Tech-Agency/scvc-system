-- A ticket typed by hand enters the stock only after a responsible person approves it. Additive
-- only: a column with a constant default and three empty ones on weighing.manual_tickets, and a
-- check every existing row meets. No row is rewritten: `approval_required = false` is a ticket
-- typed before the rule, which counts as approved.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.manual_tickets
  ADD COLUMN approval_required          BOOLEAN NOT NULL DEFAULT false,
  ADD COLUMN approval_decided_at        TIMESTAMPTZ,
  ADD COLUMN approval_decided_by_user_id UUID,
  ADD COLUMN approval_refusal_reason    TEXT,
  ADD CONSTRAINT manual_tickets_approval_check CHECK (
    (approval_decided_at IS NULL) = (approval_decided_by_user_id IS NULL)
    AND (approval_decided_at IS NULL OR approval_required)
    AND (approval_refusal_reason IS NULL OR approval_decided_at IS NOT NULL)
    AND char_length(approval_refusal_reason) BETWEEN 1 AND 10000);
