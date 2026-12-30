SET LOCAL lock_timeout = '5s';

ALTER TABLE finance.documents VALIDATE CONSTRAINT documents_refund_check;
