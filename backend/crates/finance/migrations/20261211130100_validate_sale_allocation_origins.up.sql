-- ADR 0037 D3 R2 step 2 (#121 B3): validates the origin checks widened NOT VALID by
-- 20261211130000, in their own migration.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_origin_check;
ALTER TABLE finance.commissions VALIDATE CONSTRAINT commissions_origin_check;
