SET LOCAL lock_timeout = '5s';
ALTER TABLE weighing.discount_aliases ADD COLUMN moisture BOOLEAN NOT NULL DEFAULT false;
