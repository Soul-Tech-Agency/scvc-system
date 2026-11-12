SET LOCAL lock_timeout = '5s';

CREATE INDEX partners_group_idx ON party.partners (company_id, group_id) WHERE group_id IS NOT NULL;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_group_company_fkey;
