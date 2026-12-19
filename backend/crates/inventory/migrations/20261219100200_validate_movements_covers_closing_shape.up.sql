SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements VALIDATE CONSTRAINT movements_covers_closing_shape;
