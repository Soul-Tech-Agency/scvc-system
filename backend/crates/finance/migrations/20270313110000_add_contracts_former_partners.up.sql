-- The additional buyers and brokers a contract no longer has and whose row is gone, so that forgetting
-- one of them still finds what was typed there about him. Nothing reads or writes it yet. Only adds; no
-- row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts ADD COLUMN former_partner_ids UUID[];
