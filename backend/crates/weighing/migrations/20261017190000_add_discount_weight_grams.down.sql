SET LOCAL lock_timeout = '5s';

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM weighing.ticket_discounts WHERE weight_grams % 1000 <> 0)
    OR EXISTS (SELECT 1 FROM weighing.tickets WHERE discount_weight_grams % 1000 <> 0) THEN
    RAISE EXCEPTION 'weighing has discount weights with fractions of a kilogram';
  END IF;
END
$$;

UPDATE weighing.ticket_discounts SET weight_kg = weight_grams / 1000;

UPDATE weighing.tickets SET discount_weight_kg = discount_weight_grams / 1000;

ALTER TABLE weighing.ticket_stock DROP COLUMN stock_weight_grams;

ALTER TABLE weighing.tickets
  DROP CONSTRAINT tickets_discount_weight_grams_net_check,
  ADD CONSTRAINT tickets_discounts_check CHECK (discount_weight_kg <= gross_weight_kg - tare_weight_kg),
  ALTER COLUMN discount_weight_kg SET DEFAULT 0,
  ALTER COLUMN discount_weight_kg SET NOT NULL,
  DROP COLUMN final_weight_grams,
  DROP COLUMN discount_weight_grams;

ALTER TABLE weighing.ticket_discounts
  ALTER COLUMN weight_kg SET NOT NULL,
  DROP COLUMN weight_grams;
