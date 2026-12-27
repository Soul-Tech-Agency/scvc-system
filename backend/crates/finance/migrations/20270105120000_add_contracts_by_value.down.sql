SET LOCAL lock_timeout = '5s';

LOCK TABLE finance.contracts IN ACCESS EXCLUSIVE MODE;

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM finance.contracts
    WHERE quantity IS NULL OR agreed_value IS NOT NULL OR pricing = 'board_price'
  ) THEN
    RAISE EXCEPTION 'finance has contracts without a quantity: this migration does not go back';
  END IF;
END $$;

ALTER TABLE finance.contracts
  DROP CONSTRAINT contracts_board_price_check,
  DROP CONSTRAINT contracts_quantity_or_value_check,
  DROP CONSTRAINT contracts_agreed_value_check,
  DROP CONSTRAINT contracts_premium_pricing_check,
  DROP CONSTRAINT contracts_pricing_check,
  ADD CONSTRAINT contracts_pricing_check CHECK (pricing IN ('fixed', 'to_be_fixed')),
  ADD CONSTRAINT contracts_premium_pricing_check
    CHECK ((premium IS NOT NULL) = (kind = 'purchase' AND pricing = 'to_be_fixed'));

ALTER TABLE finance.contracts
  ALTER COLUMN quantity SET NOT NULL,
  DROP COLUMN agreed_value;
