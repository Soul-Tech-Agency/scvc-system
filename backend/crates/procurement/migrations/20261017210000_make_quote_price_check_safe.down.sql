SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.quotes
  ADD CONSTRAINT quotes_check CHECK (product_unit_price + service_unit_price > 0);

ALTER TABLE procurement.quotes DROP CONSTRAINT quotes_price_check;
