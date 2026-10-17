SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.categories DROP CONSTRAINT categories_system_key_check;
ALTER TABLE finance.categories ADD CONSTRAINT categories_system_key_check CHECK (
  system_key IN ('grain_purchase', 'grain_sale', 'freight', 'drying_cleaning_fee')
);

ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase')
);

DROP TABLE finance.monthly_withholdings;
DROP TABLE finance.purchase_withholdings;
DROP TABLE finance.producer_withholdings;
DROP TABLE finance.withholding_taxes;
