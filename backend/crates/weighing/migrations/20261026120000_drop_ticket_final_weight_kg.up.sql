SET LOCAL lock_timeout = '5s';

ALTER TABLE weighing.tickets DROP COLUMN final_weight_kg;
