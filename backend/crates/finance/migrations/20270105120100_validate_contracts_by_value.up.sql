-- Checks the rows that exist against what 20270105120000 added, while writes go on.
SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.contracts
  VALIDATE CONSTRAINT contracts_pricing_check,
  VALIDATE CONSTRAINT contracts_premium_pricing_check,
  VALIDATE CONSTRAINT contracts_agreed_value_check,
  VALIDATE CONSTRAINT contracts_quantity_or_value_check,
  VALIDATE CONSTRAINT contracts_board_price_check;
