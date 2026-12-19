SET LOCAL lock_timeout = '5s';

ALTER TABLE inventory.movements
  ADD COLUMN covers_closing_id UUID,
  ADD CONSTRAINT movements_covers_closing_shape
    CHECK (covers_closing_id IS NULL OR (origin = 'manual' AND kind = 'adjustment')) NOT VALID;
