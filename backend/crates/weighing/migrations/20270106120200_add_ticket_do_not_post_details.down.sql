-- One-way once a ticket is marked: this drops the differences and the answers
-- of who posted a possible duplicate.
SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_stock
  DROP COLUMN posted_anyway_for,
  DROP COLUMN covered_quantity_grams;
