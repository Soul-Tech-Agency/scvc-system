SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.quotes ADD COLUMN registered_by UUID;
