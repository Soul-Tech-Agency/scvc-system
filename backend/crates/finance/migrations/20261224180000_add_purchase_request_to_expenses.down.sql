SET LOCAL lock_timeout = '5s';

DROP INDEX finance.input_purchases_purchase_request_key;

ALTER TABLE finance.input_purchases DROP COLUMN purchase_request_id;

DROP INDEX finance.titles_purchase_request_key;

ALTER TABLE finance.titles DROP COLUMN purchase_request_id;
