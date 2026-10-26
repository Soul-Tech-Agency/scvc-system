SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM party.users WHERE deleted_at IS NULL GROUP BY document HAVING count(*) > 1
  ) THEN
    RAISE EXCEPTION 'party.users has several users not removed with the same document';
  END IF;
END $$;

CREATE UNIQUE INDEX users_document_key ON party.users (document) WHERE deleted_at IS NULL;

DROP INDEX party.users_confirmed_document_key;
