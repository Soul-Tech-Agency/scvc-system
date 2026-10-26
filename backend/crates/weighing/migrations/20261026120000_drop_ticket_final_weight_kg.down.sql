SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets
  ADD COLUMN final_weight_kg INTEGER GENERATED ALWAYS AS (gross_weight_kg - tare_weight_kg - discount_weight_kg) STORED;
