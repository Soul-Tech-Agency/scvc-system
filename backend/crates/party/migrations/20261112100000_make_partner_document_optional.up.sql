-- #79: a partner may have no CPF/CNPJ. NULL means "no document"; never ''.
-- person_kind is stored only as the effective kind (ADR 0026 D2); NULL on existing rows.
SET LOCAL lock_timeout = '5s';

ALTER TABLE party.partners ALTER COLUMN document DROP NOT NULL;

ALTER TABLE party.partners ADD COLUMN person_kind TEXT;

ALTER TABLE party.partners
  ADD CONSTRAINT partners_person_kind_check
  CHECK (person_kind IN ('individual', 'company')) NOT VALID;

ALTER TABLE party.partners
  ADD CONSTRAINT partners_document_not_blank_check
  CHECK (btrim(document) <> '') NOT VALID;

ALTER TABLE party.partners
  ADD CONSTRAINT partners_document_or_person_kind_check
  CHECK (document IS NOT NULL OR person_kind IS NOT NULL) NOT VALID;

ALTER TABLE party.partners VALIDATE CONSTRAINT partners_person_kind_check;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_document_not_blank_check;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_document_or_person_kind_check;
