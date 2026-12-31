-- What one bag or big bag of a seed weighs, in grams, so a purchase can be typed by the package
-- (user, 2026-12-30). A new nullable column: no existing row changes.
SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.products ADD COLUMN package_grams BIGINT;
