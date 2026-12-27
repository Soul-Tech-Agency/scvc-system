SET LOCAL lock_timeout = '5s';

ALTER TABLE party.company_purge_requests
  ADD COLUMN owner_ids UUID[] NOT NULL DEFAULT '{}';
