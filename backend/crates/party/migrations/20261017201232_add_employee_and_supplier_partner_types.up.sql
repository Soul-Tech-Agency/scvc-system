SET LOCAL lock_timeout = '5s';

ALTER TABLE party.partners
  DROP CONSTRAINT partners_types_check,
  ADD CONSTRAINT partners_types_check CHECK (
    cardinality(types) > 0
    AND types <@ ARRAY['customer', 'producer', 'carrier', 'grain_merchant', 'driver', 'broker', 'employee', 'supplier']::TEXT[]
  );
