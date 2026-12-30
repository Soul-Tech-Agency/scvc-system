SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_created_by_kind_check;
ALTER TABLE finance.titles VALIDATE CONSTRAINT titles_created_by_shape;
