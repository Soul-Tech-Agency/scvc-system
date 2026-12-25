SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.input_purchases ADD COLUMN purchase_request_id UUID;

CREATE UNIQUE INDEX input_purchases_purchase_request_key
  ON finance.input_purchases (company_id, purchase_request_id)
  WHERE purchase_request_id IS NOT NULL AND status IN ('registered', 'reverted');

ALTER TABLE finance.titles ADD COLUMN purchase_request_id UUID;

CREATE UNIQUE INDEX titles_purchase_request_key ON finance.titles (company_id, purchase_request_id)
  WHERE purchase_request_id IS NOT NULL AND deleted_at IS NULL;
