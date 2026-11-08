SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles ALTER COLUMN partner_id DROP NOT NULL;

ALTER TABLE finance.titles
  ADD CONSTRAINT titles_partner_check
  CHECK (partner_id IS NOT NULL OR (kind = 'payable' AND origin = 'manual'));
