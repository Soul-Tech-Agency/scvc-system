SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_discounts
  ADD COLUMN weight_grams BIGINT CHECK (weight_grams >= 0);

UPDATE weighing.ticket_discounts SET weight_grams = weight_kg::bigint * 1000;

ALTER TABLE weighing.tickets
  ADD COLUMN discount_weight_grams BIGINT NOT NULL DEFAULT 0 CHECK (discount_weight_grams >= 0);

UPDATE weighing.tickets SET discount_weight_grams = discount_weight_kg::bigint * 1000;

ALTER TABLE weighing.tickets
  ADD COLUMN final_weight_grams BIGINT GENERATED ALWAYS AS (
    (gross_weight_kg - tare_weight_kg)::bigint * 1000 - discount_weight_grams
  ) STORED;

ALTER TABLE weighing.ticket_stock
  ADD COLUMN stock_weight_grams BIGINT CHECK (stock_weight_grams > 0);

DO $$
DECLARE
  discount_rows bigint;
  discount_rows_filled bigint;
  discount_kg numeric;
  discount_grams numeric;
  ticket_rows bigint;
  ticket_rows_filled bigint;
  ticket_discount_kg numeric;
  ticket_discount_grams numeric;
  ticket_final_kg numeric;
  ticket_final_grams numeric;
BEGIN
  SELECT count(*), count(weight_grams), coalesce(sum(weight_kg::numeric), 0),
         coalesce(sum(weight_grams::numeric), 0)
    INTO discount_rows, discount_rows_filled, discount_kg, discount_grams
    FROM weighing.ticket_discounts;
  IF discount_rows <> discount_rows_filled OR discount_kg * 1000 <> discount_grams THEN
    RAISE EXCEPTION 'weighing.ticket_discounts: % rows, % in grams; % kg, % g',
      discount_rows, discount_rows_filled, discount_kg, discount_grams;
  END IF;

  SELECT count(*), count(discount_weight_grams), coalesce(sum(discount_weight_kg::numeric), 0),
         coalesce(sum(discount_weight_grams::numeric), 0),
         coalesce(sum(final_weight_kg::numeric), 0), coalesce(sum(final_weight_grams::numeric), 0)
    INTO ticket_rows, ticket_rows_filled, ticket_discount_kg, ticket_discount_grams,
         ticket_final_kg, ticket_final_grams
    FROM weighing.tickets;
  IF ticket_rows <> ticket_rows_filled
    OR ticket_discount_kg * 1000 <> ticket_discount_grams
    OR ticket_final_kg * 1000 <> ticket_final_grams THEN
    RAISE EXCEPTION 'weighing.tickets: % rows, % in grams; discounts % kg, % g; final % kg, % g',
      ticket_rows, ticket_rows_filled, ticket_discount_kg, ticket_discount_grams,
      ticket_final_kg, ticket_final_grams;
  END IF;
END
$$;

ALTER TABLE weighing.ticket_discounts
  ALTER COLUMN weight_grams SET NOT NULL,
  ALTER COLUMN weight_kg DROP NOT NULL;

ALTER TABLE weighing.tickets
  ALTER COLUMN discount_weight_kg DROP NOT NULL,
  ALTER COLUMN discount_weight_kg DROP DEFAULT,
  DROP CONSTRAINT tickets_discounts_check,
  ADD CONSTRAINT tickets_discount_weight_grams_net_check
    CHECK (discount_weight_grams <= (gross_weight_kg - tare_weight_kg)::bigint * 1000);
