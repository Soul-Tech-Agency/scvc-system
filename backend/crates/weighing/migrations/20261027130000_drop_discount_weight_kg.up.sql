SET LOCAL lock_timeout = '5s';

DO $$
DECLARE
  discount_mismatches bigint;
  ticket_mismatches bigint;
BEGIN
  SELECT count(*) INTO discount_mismatches
    FROM weighing.ticket_discounts
   WHERE weight_kg IS NOT NULL AND weight_kg::bigint * 1000 <> weight_grams;
  SELECT count(*) INTO ticket_mismatches
    FROM weighing.tickets
   WHERE discount_weight_kg IS NOT NULL
     AND discount_weight_kg::bigint * 1000 <> discount_weight_grams;
  IF discount_mismatches > 0 OR ticket_mismatches > 0 THEN
    RAISE EXCEPTION 'weighing: % discounts and % tickets have a weight in kg that is not their grams / 1000; nothing was dropped',
      discount_mismatches, ticket_mismatches;
  END IF;
END
$$;

ALTER TABLE weighing.ticket_discounts DROP COLUMN weight_kg;

ALTER TABLE weighing.tickets DROP COLUMN discount_weight_kg;
