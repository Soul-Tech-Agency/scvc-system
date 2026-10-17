SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM party.partners WHERE types && ARRAY['employee', 'supplier']::TEXT[]) THEN
    RAISE EXCEPTION 'party.partners has partners of type employee or supplier';
  END IF;
END
$$;

ALTER TABLE party.partners
  DROP CONSTRAINT partners_types_check,
  ADD CONSTRAINT partners_types_check CHECK (
    cardinality(types) > 0
    AND types <@ ARRAY['customer', 'producer', 'carrier', 'grain_merchant', 'driver', 'broker']::TEXT[]
  );
