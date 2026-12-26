SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.transactions VALIDATE CONSTRAINT transactions_origin_check;
ALTER TABLE finance.account_period_closes
  VALIDATE CONSTRAINT account_period_closes_compared_source_check;
ALTER TABLE finance.document_links
  VALIDATE CONSTRAINT document_links_target_check,
  VALIDATE CONSTRAINT document_links_target_shape_check,
  VALIDATE CONSTRAINT document_links_type_target_check,
  VALIDATE CONSTRAINT document_links_card_bill_payment_fkey;
