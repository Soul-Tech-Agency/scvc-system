SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.products DROP COLUMN package_grams;
