-- Loses who approved or refused each manual ticket. A ticket still waiting stays out of the stock,
-- refused with `awaiting_approval` or `approval_refused`.
ALTER TABLE weighing.manual_tickets
  DROP CONSTRAINT manual_tickets_approval_check,
  DROP COLUMN approval_refusal_reason,
  DROP COLUMN approval_decided_by_user_id,
  DROP COLUMN approval_decided_at,
  DROP COLUMN approval_required;
