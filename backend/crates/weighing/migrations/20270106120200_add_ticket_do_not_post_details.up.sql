-- Backlog #150, for the release that marks: how much the exit still had when it
-- was chosen (the difference from the ticket's weight is shown), and the
-- plate, direction and day a person compared before posting a possible
-- duplicate. No row is written here.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  ADD COLUMN covered_quantity_grams BIGINT,
  ADD COLUMN posted_anyway_for TEXT,
  ADD CONSTRAINT ticket_stock_covered_quantity_check CHECK (
    covered_quantity_grams IS NULL
    OR (covered_quantity_grams > 0 AND not_posted_at IS NOT NULL)),
  ADD CONSTRAINT ticket_stock_posted_anyway_for_check
    CHECK (char_length(posted_anyway_for) BETWEEN 1 AND 100);
