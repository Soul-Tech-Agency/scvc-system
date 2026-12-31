-- The reasons of "Não lançar", of a deletion ("Outro") and of a manual ticket ("Outro") take up to
-- 10.000 characters. Each check is only widened: every row that passed still passes, none changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  DROP CONSTRAINT ticket_stock_not_posted_reason_check,
  ADD CONSTRAINT ticket_stock_not_posted_reason_check
    CHECK (char_length(not_posted_reason) BETWEEN 3 AND 10000);

ALTER TABLE weighing.ticket_scale_removals
  DROP CONSTRAINT ticket_scale_removals_reason_note_check,
  ADD CONSTRAINT ticket_scale_removals_reason_note_check
    CHECK ((reason_note IS NOT NULL) = (reason IS NOT DISTINCT FROM 'other')
           AND (reason_note IS NULL OR char_length(reason_note) BETWEEN 1 AND 10000));

ALTER TABLE weighing.manual_tickets
  DROP CONSTRAINT manual_tickets_reason_text_length_check,
  ADD CONSTRAINT manual_tickets_reason_text_length_check
    CHECK (char_length(reason_text) <= 10000);
