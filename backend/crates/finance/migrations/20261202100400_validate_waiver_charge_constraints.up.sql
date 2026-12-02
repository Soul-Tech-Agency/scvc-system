-- ADR 0034 D15.9 (#84), slice S3-F2: validates titles_origin_check, widened NOT VALID by
-- 20261202100300, in its own migration (DBA L3 on S3-F1).
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_origin_check;
