-- Refuses while any partner without a document exists, removed ones included.
SET LOCAL lock_timeout = '5s';

LOCK TABLE party.partners IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM party.partners WHERE document IS NULL) THEN
    RAISE EXCEPTION 'party.partners has partners without a document: the optional document migration cannot be reverted';
  END IF;
END $$;

ALTER TABLE party.partners DROP CONSTRAINT partners_document_or_person_kind_check;
ALTER TABLE party.partners DROP CONSTRAINT partners_document_not_blank_check;
ALTER TABLE party.partners DROP CONSTRAINT partners_person_kind_check;
ALTER TABLE party.partners DROP COLUMN person_kind;

ALTER TABLE party.partners ALTER COLUMN document SET NOT NULL;
