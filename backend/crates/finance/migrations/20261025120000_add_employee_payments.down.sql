SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles DROP CONSTRAINT titles_origin_check;
ALTER TABLE finance.titles ADD CONSTRAINT titles_origin_check CHECK (
  origin IN ('manual', 'purchase', 'sale', 'fixation', 'withdrawal', 'freight', 'input_purchase',
             'brokerage', 'monthly_withholding')
);

DROP TABLE finance.employee_payments;
