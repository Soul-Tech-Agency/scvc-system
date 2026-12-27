SET LOCAL lock_timeout = '5s';

ALTER TABLE party.company_purge_requests DROP COLUMN owner_ids;
