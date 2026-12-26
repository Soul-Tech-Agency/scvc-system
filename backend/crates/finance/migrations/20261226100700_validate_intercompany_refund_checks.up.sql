SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles
  VALIDATE CONSTRAINT titles_origin_check,
  VALIDATE CONSTRAINT titles_partner_check;
ALTER TABLE finance.offsets VALIDATE CONSTRAINT offsets_purpose_check;
