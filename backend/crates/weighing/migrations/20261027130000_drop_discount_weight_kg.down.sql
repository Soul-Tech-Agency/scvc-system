SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.ticket_discounts ADD COLUMN weight_kg INTEGER CHECK (weight_kg >= 0);

UPDATE weighing.ticket_discounts SET weight_kg = weight_grams / 1000 WHERE weight_grams % 1000 = 0;

ALTER TABLE weighing.tickets
  ADD COLUMN discount_weight_kg INTEGER CHECK (discount_weight_kg >= 0);

UPDATE weighing.tickets
   SET discount_weight_kg = discount_weight_grams / 1000
 WHERE discount_weight_grams % 1000 = 0;
