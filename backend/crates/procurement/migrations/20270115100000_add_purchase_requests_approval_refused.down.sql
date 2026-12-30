SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.purchase_requests DROP COLUMN approval_refused;
