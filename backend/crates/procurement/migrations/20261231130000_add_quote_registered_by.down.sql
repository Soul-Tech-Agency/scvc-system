SET LOCAL lock_timeout = '5s';

ALTER TABLE procurement.quotes DROP COLUMN registered_by;
