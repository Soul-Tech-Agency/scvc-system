SET LOCAL lock_timeout = '5s';

CREATE INDEX partners_company_document_removed_idx ON party.partners (company_id, document) WHERE deleted_at IS NOT NULL;
