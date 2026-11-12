SET LOCAL lock_timeout = '5s';

ALTER TABLE party.partners DROP CONSTRAINT partners_group_company_fkey;
ALTER TABLE party.partners DROP COLUMN group_id;
DROP TABLE party.partner_groups;
