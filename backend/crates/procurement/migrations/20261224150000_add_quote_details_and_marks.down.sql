SET LOCAL lock_timeout = '5s';

DROP TABLE procurement.request_marks;

DROP INDEX procurement.purchase_requests_task_idx;

ALTER TABLE procurement.purchase_requests DROP COLUMN task_id;

ALTER TABLE procurement.quotes
  DROP COLUMN notes,
  DROP COLUMN freight,
  DROP COLUMN quantity,
  DROP COLUMN model,
  DROP COLUMN link;
