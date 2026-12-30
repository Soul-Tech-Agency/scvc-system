SET LOCAL lock_timeout = '5s';

ALTER TABLE farming.harvest_records
  DROP COLUMN ticket_company_id,
  DROP COLUMN ticket_id,
  DROP COLUMN ticket_scale_code,
  DROP COLUMN ticket_weighed_on,
  DROP COLUMN ticket_net_grams,
  DROP COLUMN ticket_final_grams;
