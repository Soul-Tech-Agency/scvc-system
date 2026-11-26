-- ADR 0028 D1 (M-C): the note's issue date, filled by FiscalNoteChanged (the next startup replay
-- fills the existing rows).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.fiscal_notes ADD COLUMN issued_on DATE;
