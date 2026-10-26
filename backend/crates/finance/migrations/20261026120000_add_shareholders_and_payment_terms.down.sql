SET LOCAL lock_timeout = '5s';

DROP TABLE finance.settings_shareholders;

ALTER TABLE finance.settings
  DROP COLUMN buyer_payment_business_days,
  DROP COLUMN producer_payment_business_days;
