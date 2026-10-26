SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.settings
  ADD COLUMN buyer_payment_business_days INTEGER
    CHECK (buyer_payment_business_days BETWEEN 0 AND 365),
  ADD COLUMN producer_payment_business_days INTEGER
    CHECK (producer_payment_business_days BETWEEN 0 AND 365);

CREATE TABLE finance.settings_shareholders (
  company_id UUID NOT NULL,
  partner_id UUID NOT NULL,
  PRIMARY KEY (company_id, partner_id)
);
