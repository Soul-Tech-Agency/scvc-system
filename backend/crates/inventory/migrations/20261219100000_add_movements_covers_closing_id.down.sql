SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements
  DROP CONSTRAINT movements_covers_closing_shape,
  DROP COLUMN covers_closing_id;
