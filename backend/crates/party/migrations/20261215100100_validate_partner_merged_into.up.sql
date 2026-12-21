SET LOCAL lock_timeout = '5s';

ALTER TABLE party.partners VALIDATE CONSTRAINT partners_merged_into_fkey;
ALTER TABLE party.partners VALIDATE CONSTRAINT partners_merged_into_check;
