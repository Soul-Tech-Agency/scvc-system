-- Longer texts already saved stay: the narrower checks hold only the rows written from here on.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.manual_tickets
  DROP CONSTRAINT manual_tickets_reason_text_length_check,
  ADD CONSTRAINT manual_tickets_reason_text_length_check
    CHECK (char_length(reason_text) <= 200) NOT VALID;

ALTER TABLE weighing.ticket_scale_removals
  DROP CONSTRAINT ticket_scale_removals_reason_note_check,
  ADD CONSTRAINT ticket_scale_removals_reason_note_check
    CHECK ((reason_note IS NOT NULL) = (reason IS NOT DISTINCT FROM 'other')
           AND (reason_note IS NULL OR char_length(reason_note) BETWEEN 1 AND 500)) NOT VALID;

ALTER TABLE weighing.ticket_stock
  DROP CONSTRAINT ticket_stock_not_posted_reason_check,
  ADD CONSTRAINT ticket_stock_not_posted_reason_check
    CHECK (char_length(not_posted_reason) BETWEEN 3 AND 500) NOT VALID;
