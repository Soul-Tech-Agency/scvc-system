SET LOCAL lock_timeout = '5s';

ALTER TABLE farming.harvest_records
  ADD COLUMN ticket_company_id UUID,
  ADD COLUMN ticket_id UUID,
  ADD COLUMN ticket_scale_code TEXT,
  ADD COLUMN ticket_weighed_on DATE,
  ADD COLUMN ticket_net_grams BIGINT,
  ADD COLUMN ticket_final_grams BIGINT,
  ADD CONSTRAINT harvest_records_ticket_check CHECK (
    num_nonnulls(ticket_company_id, ticket_id, ticket_scale_code, ticket_weighed_on,
                 ticket_net_grams, ticket_final_grams) IN (0, 6)
  );

CREATE INDEX harvest_records_company_ticket_idx ON farming.harvest_records (company_id, ticket_id)
  WHERE ticket_id IS NOT NULL;
