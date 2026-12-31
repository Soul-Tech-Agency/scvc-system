SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.purchase_requests ADD COLUMN approval_refused BOOLEAN NOT NULL DEFAULT false;
