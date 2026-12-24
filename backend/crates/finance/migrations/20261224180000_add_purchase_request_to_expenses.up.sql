SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.titles ADD COLUMN purchase_request_id UUID;

CREATE INDEX titles_purchase_request_idx ON finance.titles (company_id, purchase_request_id)
  WHERE purchase_request_id IS NOT NULL;

ALTER TABLE finance.input_purchases ADD COLUMN purchase_request_id UUID;

CREATE INDEX input_purchases_purchase_request_idx
  ON finance.input_purchases (company_id, purchase_request_id)
  WHERE purchase_request_id IS NOT NULL;
