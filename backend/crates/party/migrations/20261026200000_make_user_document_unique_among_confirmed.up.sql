SET LOCAL lock_timeout = '5s';

CREATE UNIQUE INDEX users_confirmed_document_key ON party.users (document)
  WHERE deleted_at IS NULL AND confirmed_at IS NOT NULL;

DROP INDEX party.users_document_key;
