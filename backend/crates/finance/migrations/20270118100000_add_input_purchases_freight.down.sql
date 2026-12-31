SET LOCAL lock_timeout = '5s';

DROP INDEX finance.input_purchases_freight_key;

ALTER TABLE finance.input_purchases
  DROP CONSTRAINT input_purchases_freight_has_value,
  DROP COLUMN freight_id,
  DROP COLUMN freight_value;
